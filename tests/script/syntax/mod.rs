//! How the parser reads a script: its commands, closures, comments and
//! escapes, and what it refuses. These work on the shapes and helpers of
//! [`crate`], which stand in for the command registry.

mod closures;
mod commands;
mod comments;
mod errors;
mod escapes;
