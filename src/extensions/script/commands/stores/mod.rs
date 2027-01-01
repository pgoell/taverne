//! The commands that read and write the stores.
//!
//! Of SillyTavern 1.19.0's 293 commands these 39 work on the characters, the
//! tags, a group's members, the personas and the world info. Each one goes
//! through the store that owns the file, so a write lands on the change feed
//! and SillyTavern reads it back as its own.
//!
//! Two things a browser does that a server cannot. SillyTavern picks a
//! character, a persona or a tag out of what the user has selected; a run here
//! has only its own chat, so a command takes the chat's character by default
//! and a named argument otherwise, and a command that needs a group takes
//! `group=`. And SillyTavern's warning toast for a target it did not find is
//! an answer of its own here: a command answers what its SillyTavern
//! counterpart returns in that case, an empty string or `false`, while a
//! missing or unreadable argument, which SillyTavern's parser refuses before
//! the command runs, refuses the run.

macro_rules! writable_fields {
    (
        update: $target:literal,
        create: [$($option:expr),*],
        "name" => $name:expr,
        $($arg:literal $(| $key:literal)? => $access:expr),+ $(,)?
    ) => {
        pub(super) const FIELDS: &[Field] = &[
            Field { arg: "name", key: "name", access: $name },
            $(Field { arg: $arg, key: writable_fields!(@key $arg $( $key )?), access: $access }),+
        ];

        pub(super) const CREATE: &[Arg] = &[
            Arg::text("name").needed(), $($option,)*
            $(Arg::text($arg).of($access.kind()), $(Arg::text($key).of($access.kind()),)? )+
        ];
        pub(super) const UPDATE: &[Arg] = &[
            Arg::text($target), Arg::text("name"),
            $(Arg::text($arg).of($access.kind()), $(Arg::text($key).of($access.kind()),)? )+
        ];
    };
    (@key $arg:literal $key:literal) => { $key };
    (@key $arg:literal) => { $arg };
}

mod characters;
mod members;
mod personas;
mod site;
mod tags;
mod worlds;

use super::Command;

/// Every group of the store commands, which [`super::registry`] adds in one
/// call.
pub const GROUPS: &[&[Command]] = &[
    characters::COMMANDS,
    tags::COMMANDS,
    members::COMMANDS,
    personas::COMMANDS,
    worlds::BOOKS,
    worlds::ENTRIES,
    worlds::TIMERS,
];
