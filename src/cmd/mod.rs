pub mod locate;
pub mod outline;
pub mod read;

use std::collections::{HashMap, HashSet};

use crate::parallel::par_map;

/// Deduplicate file paths (preserving order) and load each unique file in parallel.
pub fn par_load_unique<'a, T, F>(
    files: impl IntoIterator<Item = &'a str>,
    loader: F,
) -> HashMap<String, T>
where
    T: Send,
    F: Fn(&str) -> T + Sync,
{
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for f in files {
        if seen.insert(f) {
            unique.push(f.to_string());
        }
    }
    par_map(&unique, |f| (f.clone(), loader(f)))
        .into_iter()
        .collect()
}

pub fn range_col_width(lengths: impl IntoIterator<Item = usize>) -> usize {
    lengths.into_iter().max().unwrap_or(0).max(6)
}
