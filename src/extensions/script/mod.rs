/// The command registry: every command a script can call, by group.
pub mod commands;
/// Reading STscript, SillyTavern's slash command language, into a syntax tree.
pub mod parse;
/// The quick replies of the data folder: the sets a chat has in play,
/// running one, and the eight automatic runs.
pub mod quick_replies;
/// Running a script: the scope chain, the pipe, and what a run tells its
/// reader.
pub mod run;
/// One script run in a character's chat: the chat it sees, its macros, and
/// its two variable stores saved back.
pub mod session;
/// The tools a script registered, which the model may call.
pub mod tools;
