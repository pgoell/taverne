//! Replies under the settings that change how a reply is asked for and kept:
//! post-processing and caching, reasoning, tools, and a text completion
//! server.

pub(super) mod caching;
mod reasoning;
mod text;
mod tools;
