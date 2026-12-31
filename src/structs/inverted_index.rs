//! Hand-written inverted index for full-text catalogue search.
//!
//! Maps normalised word tokens to posting lists `Vec<(book_id, field_weight)>`.
//! Title and ISBN words weigh 3, author words 2, subject words 1. Multi-word
//! queries intersect the shortest posting list first and sum field weights;
//! ranking is deterministic (weight sum, then popularity, then title) with no
//! IDF or opaque scoring.

use std::collections::HashMap;

use crate::normalise;

pub const FIELD_TITLE: u8 = 3;
pub const FIELD_AUTHOR: u8 = 2;
pub const FIELD_SUBJECT: u8 = 1;

#[derive(Default)]
pub struct InvertedIndex {
    postings: HashMap<String, Vec<(i32, u8)>>,
    by_book: HashMap<i32, Vec<String>>,
}

impl InvertedIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.by_book.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_book.is_empty()
    }

    /// Insert or replace the weighted tokens for `book_id`.
    /// `terms` is a list of `(text, field_weight)` pairs.
    pub fn insert(&mut self, book_id: i32, terms: &[(String, u8)]) {
        self.remove(book_id);
        let mut best: HashMap<String, u8> = HashMap::new();
        for (text, weight) in terms {
            for token in crate::tokenise(text) {
                let entry = best.entry(token).or_insert(0);
                *entry = (*entry).max(*weight);
            }
        }
        let mut tokens: Vec<String> = Vec::with_capacity(best.len());
        for (token, weight) in best {
            let list = self.postings.entry(token.clone()).or_default();
            match list.binary_search_by_key(&book_id, |(id, _)| *id) {
                Ok(pos) => list[pos].1 = weight,
                Err(pos) => list.insert(pos, (book_id, weight)),
            }
            tokens.push(token);
        }
        tokens.sort_unstable();
        self.by_book.insert(book_id, tokens);
    }

    /// Remove every posting for `book_id`.
    pub fn remove(&mut self, book_id: i32) -> bool {
        let Some(tokens) = self.by_book.remove(&book_id) else {
            return false;
        };
        for token in tokens {
            if let Some(list) = self.postings.get_mut(&token) {
                if let Ok(pos) = list.binary_search_by_key(&book_id, |(id, _)| *id) {
                    list.remove(pos);
                }
                if list.is_empty() {
                    self.postings.remove(&token);
                }
            }
        }
        true
    }

    /// Return `(book_id, field_weight_sum)` for books matching **all** query
    /// tokens, intersecting from the shortest posting list first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<(i32, u32)> {
        if limit == 0 {
            return Vec::new();
        }
        let mut tokens: Vec<String> = crate::tokenise(query);
        tokens.sort_unstable();
        tokens.dedup();
        if tokens.is_empty() {
            return Vec::new();
        }

        let mut lists: Vec<&[(i32, u8)]> = Vec::with_capacity(tokens.len());
        for token in &tokens {
            match self.postings.get(&normalise(token)) {
                Some(list) => lists.push(list),
                None => return Vec::new(),
            }
        }
        lists.sort_by_key(|list| list.len());

        // Intersect candidate ids starting from the shortest posting list.
        let mut candidates: Vec<i32> = lists[0].iter().map(|(id, _)| *id).collect();
        for list in &lists[1..] {
            let mut next = Vec::new();
            let mut i = 0;
            let mut j = 0;
            while i < candidates.len() && j < list.len() {
                match candidates[i].cmp(&list[j].0) {
                    std::cmp::Ordering::Less => i += 1,
                    std::cmp::Ordering::Greater => j += 1,
                    std::cmp::Ordering::Equal => {
                        next.push(candidates[i]);
                        i += 1;
                        j += 1;
                    }
                }
            }
            candidates = next;
            if candidates.is_empty() {
                return Vec::new();
            }
        }

        // Sum field weights across all query tokens for each candidate.
        let mut scored: Vec<(i32, u32)> = candidates
            .into_iter()
            .map(|id| {
                let score = lists
                    .iter()
                    .map(|list| {
                        list.binary_search_by_key(&id, |(book_id, _)| *book_id)
                            .map(|pos| u32::from(list[pos].1))
                            .unwrap_or(0)
                    })
                    .sum();
                (id, score)
            })
            .collect();
        scored.sort_by_key(|&(id, score)| (std::cmp::Reverse(score), id));
        scored.truncate(limit);
        scored
    }

    #[cfg(test)]
    pub fn posting_count(&self, token: &str) -> usize {
        self.postings.get(&normalise(token)).map_or(0, Vec::len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_search_and_intersection() {
        let mut idx = InvertedIndex::new();
        idx.insert(
            1,
            &[
                ("Dune".into(), FIELD_TITLE),
                ("Frank Herbert".into(), FIELD_AUTHOR),
                ("Science Fiction".into(), FIELD_SUBJECT),
            ],
        );
        idx.insert(2, &[("Dune Messiah".into(), FIELD_TITLE)]);
        idx.insert(3, &[("Frank Herbert".into(), FIELD_AUTHOR)]);

        assert_eq!(idx.search("dune", 10), vec![(1, 3), (2, 3)]);
        assert_eq!(idx.search("dune herbert", 10), vec![(1, 5)]);
        assert_eq!(idx.search("science", 10), vec![(1, 1)]);
        assert!(idx.search("missing", 10).is_empty());
    }

    #[test]
    fn remove_clears_all_postings() {
        let mut idx = InvertedIndex::new();
        idx.insert(1, &[("Dune".into(), FIELD_TITLE)]);
        assert!(idx.remove(1));
        assert!(!idx.remove(1));
        assert!(idx.search("dune", 10).is_empty());
    }

    #[test]
    fn accent_insensitive_tokens() {
        let mut idx = InvertedIndex::new();
        idx.insert(1, &[("Élusione fiscale".into(), FIELD_TITLE)]);
        assert_eq!(idx.search("elusione", 10), vec![(1, 3)]);
    }
}
