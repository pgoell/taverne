/// The command registry: every command a script can call, by group.
pub mod commands;
/// Reading STscript, SillyTavern's slash command language, into a syntax tree.
pub mod parse;
/// Running a script: the scope chain, the pipe, and what a run tells its
/// reader.
pub mod run;
