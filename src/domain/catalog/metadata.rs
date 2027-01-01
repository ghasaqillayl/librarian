//! Derives coarse, predictable genre buckets from raw Open Library subjects.

use std::collections::HashMap;

/// Keyword sets mapped to broad genre labels. Matching is case-insensitive
/// substring matching on normalised subject strings.
const GENRE_KEYWORDS: &[(&str, &[&str])] = &[
    ("Fiction", &["fiction", "novel", "short story", "romance", "thriller", "mystery", "fantasy", "science fiction", "horror"]),
    ("History", &["history", "historical", "century", "war", "ancient", "medieval", "biography"]),
    ("Biography", &["biography", "autobiography", "memoir", "diary", "letters", "portrait"]),
    ("Science", &["science", "physics", "chemistry", "biology", "astronomy", "mathematics", "geology", "nature"]),
    ("Technology", &["technology", "engineering", "computer", "electric", "mechanic", "manufactur", "architecture"]),
    ("Medicine", &["medicine", "medical", "health", "surgery", "anatomy", "nursing", "pharmacy"]),
    ("Law", &["law", "legal", "statute", "act", "legislation", "court", "jurisprudence", "parliament"]),
    ("Politics", &["politics", "political", "government", "economics", "society", "social", "public administration"]),
    ("Philosophy", &["philosophy", "ethics", "logic", "metaphysics", "religion", "theology", "bible", "church"]),
    ("Art", &["art", "painting", "sculpture", "design", "photography", "music", "theatre", "cinema"]),
    ("Language", &["language", "grammar", "linguistics", "dictionary", "translator", "vocabulary"]),
    ("Literature", &["literature", "poetry", "drama", "plays", "essays", "criticism", "authors"]),
    ("Education", &["education", "school", "teaching", "textbook", "student", "university", "learning"]),
    ("Travel", &["travel", "geography", "voyage", "guidebook", "atlas", "maps"]),
    ("Sports", &["sport", "football", "tennis", "chess", "athletic", "games"]),
    ("Children", &["children", "juvenile", "picture books", " fairy", "young adult"]),
    ("Business", &["business", "commerce", "finance", "management", "accounting", "marketing", "trade"]),
    ("Reference", &["reference", "encyclopedia", "index", "catalog", "bibliography", "yearbook"]),
];

/// Split a `|`-joined subjects string into trimmed, deduplicated subjects.
pub fn parse_subjects(raw: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 120)
        .filter(|s| seen.insert(s.to_lowercase()))
        .map(str::to_string)
        .collect()
}

/// Map raw subjects to broad genre buckets. Returns `["Unclassified"]` when
/// nothing matches so every book has at least one filterable genre.
pub fn derive_genres(subjects: &[String]) -> Vec<String> {
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for subject in subjects {
        let lower = subject.to_lowercase();
        for &(genre, keywords) in GENRE_KEYWORDS {
            if keywords.iter().any(|kw| lower.contains(kw)) {
                *counts.entry(genre).or_insert(0) += 1;
            }
        }
    }
    let mut genres: Vec<(&'static str, usize)> = counts.into_iter().collect();
    genres.sort_by_key(|&(genre, count)| (std::cmp::Reverse(count), genre));
    let mut out: Vec<String> = genres.into_iter().take(3).map(|(g, _)| g.to_string()).collect();
    if out.is_empty() {
        out.push("Unclassified".to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_multiple_genres_deterministically() {
        let subjects = parse_subjects("Science fiction|English fiction|History|Space flight");
        let genres = derive_genres(&subjects);
        assert!(genres.contains(&"Fiction".to_string()));
        assert!(genres.contains(&"Science".to_string()) || genres.contains(&"History".to_string()));
    }

    #[test]
    fn unclassified_when_no_subjects() {
        assert_eq!(derive_genres(&[]), vec!["Unclassified"]);
    }
}
