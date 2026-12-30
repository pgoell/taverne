use crate::format::chat::{Link, Timestamp};
use crate::store::chats::{ChatError, Chats, Folder, Revision};
use crate::store::settings::secrets;

/// How many numbered names SillyTavern's `getUniqueName` tries before it
/// gives up.
const TRIES: u32 = 1000;

/// What kind of copy [`Chats::fork`] makes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fork<'a> {
    /// A branch, `<chat> - Branch #<n>`, whose last message shows `swipe`
    /// when one is named.
    Branch { swipe: Option<usize> },
    /// A checkpoint, named `name`, or `<chat> - Checkpoint #<n>` when no name
    /// is given.
    Checkpoint { name: Option<&'a str> },
}

/// The message a fork is made at.
#[derive(Clone, Copy, Debug)]
pub struct At<'a> {
    /// The chat's name.
    pub chat: &'a str,
    /// The revision the chat was last read at.
    pub seen: &'a Revision,
    /// The message's index, which the copy ends on.
    pub message: usize,
}

/// A chat [`Chats::fork`] made.
#[derive(Debug)]
pub struct Forked {
    /// The new chat's name.
    pub name: String,
    /// The new chat's revision.
    pub revision: Revision,
    /// The revision of the chat it was forked from, which now links to it.
    pub parent: Revision,
}

impl Chats {
    /// Copies the chat up to and including the message `at` names into a new
    /// chat, and links the two as SillyTavern's `createBranch` and
    /// `createNewBookmark` do
    /// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/bookmarks.js#L200>):
    /// the copy's `chat_metadata.main_chat` names this chat, and that message
    /// names the copy in `extra.branches` or `extra.bookmark_link`. A numbered name strips a `- Branch #<n>` or
    /// `- Checkpoint #<n>` the chat's own name ends in, so a branch of a
    /// branch counts on from the same name.
    ///
    /// Fails with [`ChatError::Stale`] when the chat is no longer at revision
    /// `at.seen`, [`ChatError::NoMessage`] or [`ChatError::NoSwipe`] when it has
    /// no such message or swipe, and [`ChatError::Taken`] when a checkpoint's
    /// name is taken, where SillyTavern overwrites that chat.
    pub fn fork<'a>(
        &self,
        folder: impl Into<Folder<'a>>,
        at: At<'_>,
        fork: Fork<'_>,
        now: Timestamp,
    ) -> Result<Forked, ChatError> {
        let At {
            chat,
            seen,
            message: at,
        } = at;
        let mut writing = self.writing();
        let folder = folder.into();
        let path = self.path(folder, chat)?;
        let mut parent = self.checked(&path, chat, seen)?;
        if at >= parent.len() {
            return Err(ChatError::NoMessage(at));
        }
        let taken = self.names(folder)?;
        let (wanted, swipe) = match fork {
            Fork::Branch { swipe } => (numbered(chat, "Branch #", &taken), swipe),
            Fork::Checkpoint { name: Some(name) } => (Some(name.to_owned()), None),
            Fork::Checkpoint { name: None } => (numbered(chat, "Checkpoint #", &taken), None),
        };
        let wanted = wanted.ok_or_else(|| ChatError::Taken(format!("{chat} - #{TRIES}")))?;
        let copy = parent
            .fork(at, swipe, chat, &secrets::id())
            .ok_or(ChatError::NoSwipe(at))?;
        let body = copy.render();
        let (name, revision) = self.put_new(folder, &wanted, &body)?;
        self.back_up(&mut writing, folder.backup_name(&name), &body, now);
        let link = match fork {
            Fork::Branch { .. } => Link::Branch(&name),
            Fork::Checkpoint { .. } => Link::Checkpoint(&name),
        };
        let _linked = parent.link(at, link);
        let _has_header = parent.set_metadata("integrity", Some(secrets::id().into()));
        let body = parent.render();
        self.data.write(&path, &mut body.as_bytes())?;
        self.back_up(&mut writing, folder.backup_name(chat), &body, now);
        Ok(Forked {
            name,
            revision,
            parent: Revision::of(body.as_bytes()),
        })
    }
}

/// `getUniqueName` with the name builders of `createBranch` and
/// `getBookmarkName`: `<chat> - <token><n>` from 1 on, with an older
/// `- <token><n>` suffix, or a legacy `<token><n> - ` prefix, taken off the
/// chat's name first.
fn numbered(chat: &str, token: &str, taken: &[String]) -> Option<String> {
    let clean = without_prefix(without_suffix(chat, &format!(" - {token}")), token);
    (1..=TRIES)
        .map(|turn| format!("{clean} - {token}{turn}"))
        .find(|name| !taken.contains(name))
}

fn without_suffix<'a>(name: &'a str, marker: &str) -> &'a str {
    let head = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if head.len() == name.len() {
        return name;
    }
    head.strip_suffix(marker).unwrap_or(name)
}

fn without_prefix<'a>(name: &'a str, marker: &str) -> &'a str {
    name.strip_prefix(marker)
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .map(|rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()))
        .and_then(|tail| tail.strip_prefix(" - "))
        .unwrap_or(name)
}
