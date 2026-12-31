"""Extract isbn,title,author rows from Open Library TSV gzip dumps.

Usage:
    python scripts/extract_openlibrary.py \
        --authors D:/Users/USER/book_data/ol_dump_authors_latest.txt.gz \
        --editions D:/Users/USER/book_data/ol_dump_editions_2026-11-30_prefix.txt.gz \
        --out D:/Users/USER/book_data/books.csv \
        --limit 100000

The editions input may be a truncated gzip prefix (an HTTP Range download):
complete lines before the truncation point are still valid and are used.
"""

import argparse
import csv
import gzip
import json
import re
import sys
import zlib


def records(path, record_type):
    """Yield (key, json) for rows of the given /type/... from an Open Library dump.

    Tolerates truncated gzip prefixes (HTTP Range downloads): complete lines
    before the truncation point are still valid.
    """
    try:
        with gzip.open(path, "rt", encoding="utf-8", errors="replace") as stream:
            for line in stream:
                parts = line.rstrip("\r\n").split("\t", 4)
                if len(parts) != 5 or parts[0] != record_type:
                    continue
                try:
                    yield parts[1], json.loads(parts[4])
                except json.JSONDecodeError:
                    continue
    except (EOFError, OSError, zlib.error) as exc:
        print(f"stopped reading {path}: {exc}", file=sys.stderr)


def normalise_isbn(value):
    return re.sub(r"[^0-9A-Za-z]", "", value).upper()


def publish_year(rec):
    match = re.search(r"(\d{4})", str(rec.get("publish_date") or ""))
    if not match:
        return ""
    year = int(match.group(1))
    return str(year) if 1000 <= year <= 2100 else ""


def first_language(rec):
    for lang in rec.get("languages") or []:
        if isinstance(lang, dict) and isinstance(lang.get("key"), str):
            code = lang["key"].rstrip("/").rsplit("/", 1)[-1].strip()
            if code:
                return code[:12]
    return ""


def first_publisher(rec):
    for name in rec.get("publishers") or []:
        if isinstance(name, str) and name.strip():
            return name.strip()[:160]
    return ""


def cover_id(rec):
    covers = rec.get("covers") or []
    if isinstance(covers, list) and covers and isinstance(covers[0], int) and covers[0] > 0:
        return str(covers[0])
    return ""


def subjects(rec, limit=10):
    out = []
    seen = set()
    for subject in rec.get("subjects") or []:
        if not isinstance(subject, str):
            continue
        cleaned = subject.strip()[:100]
        key = cleaned.lower()
        if cleaned and key not in seen:
            seen.add(key)
            out.append(cleaned)
        if len(out) >= limit:
            break
    return "|".join(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--authors", required=True, help="ol_dump_authors_*.txt.gz")
    parser.add_argument("--editions", required=True, help="ol_dump_editions_*.txt.gz")
    parser.add_argument("--out", required=True, help="output CSV path")
    parser.add_argument("--limit", type=int, default=100_000, help="max unique books")
    args = parser.parse_args()

    authors = {
        key: rec["name"].strip()
        for key, rec in records(args.authors, "/type/author")
        if isinstance(rec.get("name"), str) and rec["name"].strip()
    }
    print(f"loaded {len(authors)} author names", file=sys.stderr)

    seen = set()
    rows = []
    for _, rec in records(args.editions, "/type/edition"):
        title = rec.get("title")
        if not isinstance(title, str) or not title.strip():
            continue
        isbns = rec.get("isbn_13") or rec.get("isbn_10") or []
        if not isinstance(isbns, list) or not isbns:
            continue
        isbn = normalise_isbn(str(isbns[0]))
        if not isbn or isbn in seen:
            continue

        author_keys = [
            a.get("key")
            for a in rec.get("authors", [])
            if isinstance(a, dict) and isinstance(a.get("key"), str)
        ]
        names = [authors[k] for k in author_keys if k in authors]
        author = ", ".join(dict.fromkeys(names)) or "Unknown"

        seen.add(isbn)
        rows.append(
            (
                isbn,
                title.strip(),
                author,
                publish_year(rec),
                first_language(rec),
                first_publisher(rec),
                cover_id(rec),
                subjects(rec),
            )
        )
        if len(rows) >= args.limit:
            break

    with open(args.out, "w", newline="", encoding="utf-8") as out:
        writer = csv.writer(out)
        writer.writerow(
            [
                "isbn",
                "title",
                "author",
                "publish_year",
                "language",
                "publisher",
                "cover_id",
                "subjects",
            ]
        )
        writer.writerows(rows)

    with_meta = sum(1 for row in rows if row[3] or row[4] or row[6] or row[7])
    print(f"wrote {len(rows)} books ({with_meta} with metadata) to {args.out}")


if __name__ == "__main__":
    main()
