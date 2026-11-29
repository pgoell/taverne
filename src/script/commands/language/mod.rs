//! The commands the runtime answers by itself.
//!
//! Of the 293 commands SillyTavern 1.19.0 registers, these 43 need no store,
//! no provider and no browser: grammar, flow, the scope variables, and the
//! arithmetic, string and list operations that touch nothing outside the run.
//! Three of them are grammar the parser handles rather than commands it calls,
//! so they have no entry here: `//` and `/#` start a comment it drops,
//! `/parser-flag` changes how it reads the rest of the text, and `/break`
//! leaves the closure the executor is running.

mod compare;
mod data;
mod flow;
mod math;
mod text;
mod vars;

use super::Command;

/// Every group of the language commands, which [`super::registry`] adds in one
/// call.
pub const GROUPS: &[&[Command]] = &[
    flow::COMMANDS,
    math::COMMANDS,
    text::COMMANDS,
    data::COMMANDS,
    vars::COMMANDS,
];
