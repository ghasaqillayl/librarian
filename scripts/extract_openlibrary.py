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
        rows.append((isbn, title.strip(), author))
        if len(rows) >= args.limit:
            break

    with open(args.out, "w", newline="", encoding="utf-8") as out:
        writer = csv.writer(out)
        writer.writerow(["isbn", "title", "author"])
        writer.writerows(rows)

    print(f"wrote {len(rows)} books to {args.out}")


if __name__ == "__main__":
    main()
