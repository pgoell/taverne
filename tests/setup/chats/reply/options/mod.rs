//! Replies under the settings that change how a reply is asked for and kept:
//! post-processing and caching, reasoning, tools, a text completion server,
//! and a folder that has no settings yet.

pub(super) mod caching;
mod missing;
mod reasoning;
mod text;
mod tools;
