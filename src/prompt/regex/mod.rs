/// One regex script as SillyTavern stores it.
pub mod script;
/// The scripts a turn runs and what they make of a text.
pub mod scripts;

/// A find pattern as SillyTavern's `regexFromString` reads one, which the
/// regex scripts and STscript's `/test`, `/match` and `/replace` share.
pub mod pattern;
mod replace;
mod translate;
