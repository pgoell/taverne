//! The checks the pass makes around an entry's keys: the probability roll,
//! the inclusion groups, the timers the chat keeps, the character and
//! generation filters, the recursion passes and the texts outside the chat.

mod filters;
mod groups;
mod probability;
mod recursion;
mod sources;
mod timers;

use serde_json::Value;
use taverne::prompt::macros::context::Context;
use taverne::prompt::world_info::activation::{Activated, Scan, Settings};
use taverne::prompt::world_info::book::Book;

use crate::{header, scanned};

/// Runs a scan the caller fits out first, against a chat header no assertion
/// looks at.
pub fn with(
    books: &[Book],
    chat: &Context,
    settings: &Settings,
    fit: impl FnOnce(&mut Scan<'_>),
) -> Activated {
    let mut held = header();
    turn(books, chat, settings, &mut held, fit)
}

/// Runs one turn of a chat whose header `held` is, so that a later turn sees
/// the timers this one left.
pub fn turn(
    books: &[Book],
    chat: &Context,
    settings: &Settings,
    held: &mut Value,
    fit: impl FnOnce(&mut Scan<'_>),
) -> Activated {
    let mut scan = Scan::new(held);
    fit(&mut scan);
    scanned(books, chat, settings, &mut scan)
}

/// Runs a scan whose rolls start from `seed`.
pub fn rolled(books: &[Book], chat: &Context, settings: &Settings, seed: u64) -> Activated {
    with(books, chat, settings, |scan| scan.seed = seed)
}
