//! Hand-written stable merge sort.
//!
//! `merge_sort_by` splits a slice recursively, sorts each half and merges them
//! with the caller's comparator. Comparisons are O(n log n); extra space is
//! O(n) for the merge buffers. Keeping left elements first on equality makes
//! the sort stable.

use std::cmp::Ordering;

pub fn merge_sort_by<T, F>(items: &mut [T], compare: &mut F)
where
    T: Clone,
    F: FnMut(&T, &T) -> Ordering,
{
    let len = items.len();
    if len <= 1 {
        return;
    }
    let mid = len / 2;
    let mut left = items[..mid].to_vec();
    let mut right = items[mid..].to_vec();
    merge_sort_by(&mut left, compare);
    merge_sort_by(&mut right, compare);

    let (mut i, mut j, mut k) = (0, 0, 0);
    while i < left.len() && j < right.len() {
        if compare(&left[i], &right[j]) != Ordering::Greater {
            items[k] = left[i].clone();
            i += 1;
        } else {
            items[k] = right[j].clone();
            j += 1;
        }
        k += 1;
    }
    while i < left.len() {
        items[k] = left[i].clone();
        i += 1;
        k += 1;
    }
    while j < right.len() {
        items[k] = right[j].clone();
        j += 1;
        k += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_integers_empty_and_singleton() {
        let mut empty: Vec<i32> = Vec::new();
        merge_sort_by(&mut empty, &mut |a, b| a.cmp(b));
        assert!(empty.is_empty());

        let mut one = vec![7];
        merge_sort_by(&mut one, &mut |a, b| a.cmp(b));
        assert_eq!(one, vec![7]);

        let mut values = vec![5, 2, 9, 1, 5, 3, -4, 8, 0];
        merge_sort_by(&mut values, &mut |a, b| a.cmp(b));
        assert_eq!(values, vec![-4, 0, 1, 2, 3, 5, 5, 8, 9]);
    }

    #[test]
    fn sort_is_stable_and_matches_std_for_random_data() {
        let mut pairs: Vec<(i32, &str)> = vec![
            (2, "a"), (1, "b"), (2, "c"), (1, "d"), (3, "e"), (2, "f"),
        ];
        merge_sort_by(&mut pairs, &mut |a, b| a.0.cmp(&b.0));
        assert_eq!(
            pairs,
            vec![(1, "b"), (1, "d"), (2, "a"), (2, "c"), (2, "f"), (3, "e")]
        );

        let mut state = 42_u64;
        let mut data: Vec<u32> = (0..257)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (state >> 32) as u32
            })
            .collect();
        let mut expected = data.clone();
        merge_sort_by(&mut data, &mut |a, b| a.cmp(b));
        expected.sort_unstable();
        assert_eq!(data, expected);
    }
}
