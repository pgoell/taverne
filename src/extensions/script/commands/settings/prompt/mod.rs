//! The commands over the prompt settings: the three templates a text
//! completion prompt is built from, the switches and texts around them, and
//! the chat completion preset's entries.

mod preset;
mod switches;
mod templates;

pub(super) use preset::COMMANDS as ENTRIES;
pub(super) use switches::COMMANDS as SWITCHES;
pub(super) use templates::COMMANDS as TEMPLATES;
