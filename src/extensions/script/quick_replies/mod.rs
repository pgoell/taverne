//! Quick replies: the sets a chat has in play, running one, and the eight
//! automatic runs.
//!
//! A quick reply is a button that runs a script, and eight triggers run one
//! with no button press at all. Six of the eight are server events already, a
//! message landing or a chat being created among them, so the runs they start
//! belong here beside the runtime rather than in whichever browser tab
//! happens to be open
//! ([the design](../../../docs/stscript/quick-replies.md)).

/// The 20 commands over the quick reply sets and the replies in them.
pub mod commands;
/// Running one quick reply, on its own or from inside a run.
pub(crate) mod run;
/// The sets a chat has in play, and finding one quick reply in them.
pub(crate) mod sets;
/// The eight automatic runs, each fired where the server does what
/// SillyTavern's event stood for.
pub mod triggers;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::extensions::script::run::Site;

/// What one server keeps for the automatic quick reply runs: which chats hold
/// them off while a quick reply runs in them, and whether the startup run has
/// happened.
#[derive(Debug, Default)]
pub struct Automatic {
    held: Mutex<HashMap<String, Vec<bool>>>,
    started: AtomicBool,
}

impl Automatic {
    /// Whether an automatic run in `site` is held off, which it is while a
    /// quick reply carrying `preventAutoExecute` runs in that chat.
    ///
    /// SillyTavern keeps one stack for the whole browser and reads its top
    /// (`AutoExecuteHandler.checkExecute`); a server runs one chat's scripts
    /// apart from another's, so it keeps a stack per chat
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js#L16>).
    pub(crate) fn prevented(&self, site: &Site) -> bool {
        self.stacks()
            .get(&key(site))
            .and_then(|stack| stack.last().copied())
            .unwrap_or(false)
    }

    /// Marks a quick reply as running in `site`, with the
    /// `preventAutoExecute` it carries. The hold is given back when the
    /// answer is dropped, however the run ended.
    pub(crate) fn hold(&self, site: &Site, prevent: bool) -> Held<'_> {
        let key = key(site);
        self.stacks().entry(key.clone()).or_default().push(prevent);
        Held {
            automatic: self,
            key,
        }
    }

    /// Whether the startup run is still to happen, and takes it: it answers
    /// `true` once per server.
    pub(crate) fn starting(&self) -> bool {
        !self.started.swap(true, Ordering::SeqCst)
    }

    fn stacks(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<bool>>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One quick reply's place on its chat's prevention stack, taken off it when
/// dropped.
pub(crate) struct Held<'a> {
    automatic: &'a Automatic,
    key: String,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut stacks = self.automatic.stacks();
        let Some(stack) = stacks.get_mut(&self.key) else {
            return;
        };
        stack.pop();
        if stack.is_empty() {
            stacks.remove(&self.key);
        }
    }
}

/// Which chat a stack belongs to: the card's chats and the group chats are
/// two folders, so a name alone would name two chats.
fn key(site: &Site) -> String {
    format!("{}/{}", site.card.as_deref().unwrap_or_default(), site.chat)
}
