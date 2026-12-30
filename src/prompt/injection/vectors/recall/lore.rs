//! The lorebook entries a vector search weighs, and the ones a query
//! activates, as the second half of `activateWorldInfo` in SillyTavern's
//! `public/scripts/extensions/vectors/index.js` finds them
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/extensions/vectors/index.js>).

use super::hash;
use crate::prompt::world_info::book::{Book, Entry};
use crate::store::index::vectors::Found;

pub(super) fn book_collection(name: &str) -> String {
    format!("world:{name}")
}

/// The entries of `book` a vector search weighs: switched on, non-constant,
/// with content, and marked `vectorized` unless `every` entry is.
pub(super) fn searched(book: &Book, every: bool) -> impl Iterator<Item = &Entry> {
    book.entries
        .iter()
        .filter(|entry| !entry.disabled && !entry.constant && !entry.content.is_empty())
        .filter(move |entry| entry.vectorized || every)
}

pub(super) fn activated(books: &[Book], every: bool, found: &[Found]) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = Vec::new();
    if found.is_empty() {
        return out;
    }
    let hashed: Vec<(String, Vec<(i64, i64)>)> = books
        .iter()
        .map(|book| {
            let entries = searched(book, every)
                .map(|entry| (hash(&entry.content), entry.uid))
                .collect();
            (book_collection(&book.name), entries)
        })
        .collect();
    for hit in found {
        let Some((book, (_, entries))) = books
            .iter()
            .zip(&hashed)
            .find(|(_, (collection, _))| *collection == hit.collection)
        else {
            continue;
        };
        for (_, uid) in entries.iter().filter(|(hash, _)| *hash == hit.item.hash) {
            let named = (book.name.clone(), *uid);
            if !out.contains(&named) {
                out.push(named);
            }
        }
    }
    out
}
