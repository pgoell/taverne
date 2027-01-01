//! The Data Bank: the files a chat draws on besides its messages, and the
//! vector storage that finds what in them matches a query.
//!
//! SillyTavern keeps the files on three shelves, which its commands call
//! `source`: `global` for every chat, `character` for every chat with one
//! card, and `chat` for one chat alone. Each command here says which shelf it
//! works on and leaves the reading and writing of one to [`Shelf`].

mod attachments;
mod gallery;
mod vectors;

use serde_json::Value as Json;

pub(super) use attachments::COMMANDS as ATTACHMENTS;
pub(super) use gallery::COMMANDS as GALLERY;
pub(super) use vectors::COMMANDS as VECTORS;

use super::{change, refused, settings};
use crate::api::routes::chats::now;
use crate::extensions::script::commands::chat::{change as changed, folder};
use crate::extensions::script::commands::{Arg, Call};
use crate::extensions::script::run::error::Error;
use crate::format::chat::Header;
use crate::prompt::injection::vectors::bank::{self, CHAT_KEY, Shelf as Settled};
use crate::store::data_dir::attachments::Attachments;

const SOURCE: Arg = Arg::text("source").among(&["global", "character", "chat"]);

/// Which shelf of the Data Bank a command works on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shelf {
    Global,
    Character,
    Chat,
}

/// The three shelves in the order SillyTavern's `getDataBankAttachments`
/// gathers them, which is the order `/db-list` answers without a `source=`.
const EVERY: [Shelf; 3] = [Shelf::Global, Shelf::Character, Shelf::Chat];

impl Shelf {
    /// The shelf `source=` names, `None` when it names none and every shelf
    /// is meant, as SillyTavern reads a `source` that is no shelf as none.
    pub(super) fn asked(call: &Call<'_, '_>) -> Option<Self> {
        match call.named.text("source")?.trim() {
            "global" => Some(Self::Global),
            "character" => Some(Self::Character),
            "chat" => Some(Self::Chat),
            _ => None,
        }
    }

    /// The shelf `source=` names, else the chat's, which is where
    /// SillyTavern's `/db-add`, `/db-update` and `/db-delete` work when they
    /// are told nothing.
    pub(super) fn written(call: &Call<'_, '_>) -> Self {
        Self::asked(call).unwrap_or(Self::Chat)
    }

    /// The entries of this shelf, each `{url, name, size, created}` as
    /// SillyTavern writes one. A switched-off file is among them, as it is in
    /// `getDataBankAttachments(true)`.
    pub(super) fn entries(self, call: &Call<'_, '_>) -> Result<Vec<Json>, Error> {
        match self {
            Self::Global => Ok(Settled::Global.entries(&settings(call)?)),
            Self::Character => Ok(Settled::Character(&avatar(call)?).entries(&settings(call)?)),
            Self::Chat => Ok(bank::listed(chat_list(call)?.as_ref())),
        }
    }

    /// Puts `entry` on this shelf, in place of one of its URL.
    pub(super) fn add(self, call: &Call<'_, '_>, entry: Json) -> Result<(), Error> {
        match self {
            Self::Global => change(call, |settings| {
                Settled::Global.add(settings, entry);
                Ok(())
            }),
            Self::Character => {
                let avatar = avatar(call)?;
                change(call, |settings| {
                    Settled::Character(&avatar).add(settings, entry);
                    Ok(())
                })
            }
            Self::Chat => {
                let list = bank::added(chat_list(call)?.as_ref(), entry);
                write_chat(call, list)
            }
        }
    }

    /// Takes the entry of `url` off this shelf, and answers whether it held
    /// one. The file itself and its chunks stay, as SillyTavern's
    /// `deleteAttachment` leaves them when it is told not to delete.
    pub(super) fn remove(self, call: &Call<'_, '_>, url: &str) -> Result<bool, Error> {
        match self {
            Self::Global => change(call, |settings| Ok(Settled::Global.remove(settings, url))),
            Self::Character => {
                let avatar = avatar(call)?;
                change(call, |settings| {
                    Ok(Settled::Character(&avatar).remove(settings, url))
                })
            }
            Self::Chat => {
                let (list, found) = bank::removed(chat_list(call)?.as_ref(), url);
                if found {
                    write_chat(call, list)?;
                    change(call, |settings| {
                        bank::set_disabled(settings, url, false);
                        Ok(())
                    })?;
                }
                Ok(found)
            }
        }
    }
}

/// Every file of the Data Bank the run can see, over all three shelves.
pub(super) fn every(call: &Call<'_, '_>) -> Result<Vec<Json>, Error> {
    let mut found = Vec::new();
    for shelf in EVERY {
        found.extend(shelf.entries(call)?);
    }
    Ok(found)
}

/// The file of `wanted` on the shelves given: the one of that URL, else the
/// one of that name, each matched without case, which is SillyTavern's
/// `getAttachmentByField`.
pub(super) fn found(entries: &[Json], wanted: &str) -> Option<Json> {
    let same = |held: &Json| {
        held.as_str()
            .is_some_and(|held| held.trim().eq_ignore_ascii_case(wanted.trim()))
    };
    entries
        .iter()
        .find(|entry| same(&entry["url"]))
        .or_else(|| entries.iter().find(|entry| same(&entry["name"])))
        .cloned()
}

/// The URL of an entry, which every entry the Data Bank holds carries.
pub(super) fn url_of(entry: &Json) -> String {
    entry["url"].as_str().unwrap_or_default().to_owned()
}

/// The avatar of the card the run's chat belongs to, `<card>.png`, which is
/// how `extension_settings.character_attachments` keys a character's shelf.
///
/// A group chat belongs to no one card and so has no such shelf, which is
/// where SillyTavern finds no `this_chid` either.
fn avatar(call: &Call<'_, '_>) -> Result<String, Error> {
    let card = call
        .run
        .site()
        .card
        .as_deref()
        .ok_or_else(|| Error::refused("this run belongs to no character's chat"))?;
    Ok(format!("{card}.png"))
}

/// The chat's own `chat_metadata.attachments`, as the chat file holds it.
fn chat_list(call: &Call<'_, '_>) -> Result<Option<Json>, Error> {
    let held = call
        .run
        .state()
        .chats()
        .read(folder(call.run), &call.run.site().chat)
        .map_err(refused)?;
    Ok(held
        .header()
        .and_then(Header::metadata)
        .and_then(|metadata| metadata.get(CHAT_KEY))
        .cloned())
}

/// Writes the chat's own list back through the store, which reads the chat
/// again when another writer changed it in between.
fn write_chat(call: &Call<'_, '_>, list: Json) -> Result<(), Error> {
    changed(call.run, |chat| {
        if chat.set_metadata(CHAT_KEY, Some(list.clone())) {
            Ok(())
        } else {
            Err(crate::store::chats::ChatError::NoHeader(
                call.run.site().chat.clone(),
            ))
        }
    })
}

/// Keeps `text` as a file of the Data Bank named `name` and answers the entry
/// that names it, as `uploadFileAttachmentToServer` does.
pub(super) fn store(call: &Call<'_, '_>, name: &str, text: &str) -> Result<Json, Error> {
    let stored = Attachments::new(call.run.state().data().clone())
        .add_file(name, text.as_bytes(), now().unix_millis())
        .map_err(refused)?;
    Ok(serde_json::json!({
        "url": stored.url,
        "name": stored.name,
        "size": stored.size,
        "created": stored.created,
    }))
}
