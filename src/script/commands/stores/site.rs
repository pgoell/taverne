//! Where a script runs: which chat and character it belongs to, how it names
//! another one, and what its chat remembers.
//!
//! A command of this group reaches a store through here rather than opening
//! one itself, so that naming a character works as SillyTavern's `findChar`,
//! `getTag`, `findPersona` and `searchCharByName` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/utils.js#L2707>),
//! and so that every write goes through a store and lands on the change feed.

use serde_json::Value;

use crate::format::card::Card;
use crate::format::chat::{Chat, Header, Timestamp};
use crate::script::commands::Call;
use crate::script::run::error::Error;
use crate::store::characters::{Character, Characters};
use crate::store::chats::{Chats, Folder, Group, Groups};

use crate::store::settings::file::{Settings, SettingsError};
use crate::store::settings::personas::{self, Persona};
use crate::store::settings::tags::{self, Tag};

/// `chat_metadata.persona`, the avatar of the persona a chat is written with.
pub(super) const PERSONA: &str = "persona";
/// `chat_metadata.world`, the lorebook bound to a chat, `METADATA_KEY` of
/// SillyTavern's `public/scripts/world-info.js`.
pub(super) const WORLD: &str = "world_info";
/// `chat_metadata.timedWorldInfo`, where the sticky and cooldown timers live.
pub(super) const TIMED: &str = "timedWorldInfo";

/// What a store said, as a command refuses it: the store names the file and
/// the problem, which is all a script can act on.
pub(super) fn refused(problem: impl std::fmt::Display) -> Error {
    Error::refused(problem.to_string())
}

/// Whether two names are the same name, SillyTavern's
/// `equalsIgnoreCaseAndAccents`, minus its NFD step: a combining mark is
/// dropped where the text already carries one, so `Ame\u{301}lie` matches
/// `Amelie` while the precomposed `Amélie` does not.
pub(super) fn same_name(left: &str, right: &str) -> bool {
    folded(left) == folded(right)
}

fn folded(name: &str) -> String {
    name.chars()
        .filter(|char| !matches!(*char as u32, 0x0300..=0x036F))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The characters folder of the run.
pub(super) fn characters(call: &Call<'_, '_>) -> Characters {
    Characters::new(call.run.state().data().clone())
}

/// The groups folder of the run.
pub(super) fn groups(call: &Call<'_, '_>) -> Groups {
    Groups::new(call.run.state().data().clone())
}

/// The settings as the file holds them.
pub(super) fn settings(call: &Call<'_, '_>) -> Result<Settings, Error> {
    Settings::read_or_new(call.run.state().data()).map_err(refused)
}

/// Changes the settings under the file's lock and writes them back when they
/// came out different, which is what publishes them on the change feed.
pub(super) fn change_settings<T>(
    call: &mut Call<'_, '_>,
    change: impl FnOnce(&mut Settings) -> T,
) -> Result<T, Error> {
    let data = call.run.state().data().clone();
    Settings::change(&data, |settings| Ok::<T, SettingsError>(change(settings))).map_err(refused)
}

/// The avatar key of the card `<stem>.png`, which is what the tag map, a
/// group's member list and every command that answers a character are keyed
/// by.
pub(super) fn avatar(stem: &str) -> String {
    format!("{stem}.png")
}

/// The card a character argument names, `findChar`.
///
/// `name` is an avatar key (`Ada.png`, or `Ada` where that file is there) or a
/// character's name without regard to case; the chat's own character comes
/// first when it matches, as `preferCurrentChar` puts it, and with no `name`
/// it is the only candidate. Every name of `tags` has to be on the character,
/// `filteredByTags`. `None` is SillyTavern's "no character found", which each
/// command answers in its own way.
pub(super) fn character(
    call: &Call<'_, '_>,
    name: Option<&str>,
    tags: &[String],
) -> Result<Option<Character>, Error> {
    let store = characters(call);
    let current = call.run.site().card.clone();
    let wanted = name.map(str::trim).filter(|name| !name.is_empty());
    let Some(wanted) = wanted else {
        let Some(current) = current else {
            return Ok(None);
        };
        return match store.read(&current) {
            Ok(found) => Ok(tagged(call, &found, tags)?.then_some(found)),
            Err(_) => Ok(None),
        };
    };
    if let Some(current) = current
        .filter(|stem| stem == wanted || avatar(stem) == wanted)
        .and_then(|stem| store.read(&stem).ok())
        && tagged(call, &current, tags)?
    {
        return Ok(Some(current));
    }
    let mut listed = store.list().map_err(refused)?;
    listed.retain(|found| matches!(tagged(call, found, tags), Ok(true)));
    let keyed = listed
        .iter()
        .position(|found| avatar(&found.stem) == wanted || found.stem == wanted);
    let found = keyed.or_else(|| {
        listed
            .iter()
            .position(|found| same_name(&found.card.name, wanted))
    });
    Ok(found.map(|at| listed.swap_remove(at)))
}

/// Whether the character carries every one of `tags`, by name.
fn tagged(call: &Call<'_, '_>, found: &Character, tags: &[String]) -> Result<bool, Error> {
    if tags.is_empty() {
        return Ok(true);
    }
    let on = tag_names(&settings(call)?, &tags::character_key(&found.stem));
    Ok(tags
        .iter()
        .all(|wanted| on.iter().any(|held| same_name(held, wanted))))
}

/// The names of the tags the tag map gives `key`, in the order the map holds
/// them, `getTagsList`.
pub(super) fn tag_names(settings: &Settings, key: &str) -> Vec<String> {
    let all = tags::all(settings);
    tags::of(&tags::map(settings), key)
        .iter()
        .filter_map(|id| all.iter().find(|tag| &tag.id == id))
        .map(|tag| tag.name.clone())
        .collect()
}

/// The tag called `name`, without regard to case, `getTag`.
pub(super) fn tag(settings: &Settings, name: &str) -> Option<Tag> {
    tags::all(settings)
        .into_iter()
        .find(|tag| same_name(&tag.name, name))
}

/// The persona a persona argument names, `findPersona`: its avatar key, else
/// its name without regard to case. With no name it is the chat's own persona,
/// `preferCurrentPersona`.
pub(super) fn persona(
    call: &Call<'_, '_>,
    settings: &Settings,
    name: Option<&str>,
) -> Result<Option<Persona>, Error> {
    let wanted = name.map(str::trim).filter(|name| !name.is_empty());
    let Some(wanted) = wanted else {
        return Ok(chat_persona(call, settings)?.or_else(|| personas::active(settings)));
    };
    let listed = personas::all(settings);
    Ok(listed
        .iter()
        .find(|persona| persona.avatar == wanted)
        .or_else(|| {
            listed
                .iter()
                .find(|persona| same_name(&persona.name, wanted))
        })
        .cloned())
}

/// The persona the chat is written with, `chat_metadata.persona`.
pub(super) fn chat_persona(
    call: &Call<'_, '_>,
    settings: &Settings,
) -> Result<Option<Persona>, Error> {
    let Some(avatar) = metadata(call, PERSONA)? else {
        return Ok(None);
    };
    let Some(avatar) = avatar.as_str() else {
        return Ok(None);
    };
    Ok(personas::by_avatar(settings, avatar))
}

/// The group a `group=` argument names: its id, else its name without regard
/// to case.
pub(super) fn group(call: &Call<'_, '_>, named: &str) -> Result<Option<Group>, Error> {
    let wanted = named.trim();
    if wanted.is_empty() {
        return Ok(None);
    }
    let listed = groups(call).list().map_err(refused)?;
    Ok(listed
        .iter()
        .find(|group| group.id() == wanted)
        .or_else(|| listed.iter().find(|group| same_name(group.name(), wanted)))
        .cloned())
}

/// The card a group member's avatar key names, for the commands that answer a
/// member's name.
pub(super) fn member_card(store: &Characters, avatar: &str) -> Option<Card> {
    let stem = avatar.strip_suffix(".png").unwrap_or(avatar);
    store.read(stem).ok().map(|found| found.card)
}

/// The chats folder, and which folder of it the run's chat lies in.
fn folder<'a, 'c, 'r>(call: &'a Call<'c, 'r>) -> (&'a Chats, Folder<'a>) {
    let folder = match call.run.site().card.as_deref() {
        Some(card) => Folder::Card(card),
        None => Folder::Group,
    };
    (call.run.state().chats(), folder)
}

/// The run's chat as the file holds it.
pub(super) fn chat(call: &Call<'_, '_>) -> Result<Chat, Error> {
    let (store, folder) = folder(call);
    store.read(folder, &call.run.site().chat).map_err(refused)
}

/// One key of the run's chat's `chat_metadata`, or `None` when the chat holds
/// no such key.
pub(super) fn metadata(call: &Call<'_, '_>, key: &str) -> Result<Option<Value>, Error> {
    Ok(chat(call)?
        .header()
        .and_then(Header::metadata)
        .and_then(|held| held.get(key))
        .filter(|value| !value.is_null())
        .cloned())
}

/// Writes one key of the run's chat's `chat_metadata`, through the store, so
/// that the change feed carries it. `None` takes the key out.
pub(super) fn set_metadata(
    call: &mut Call<'_, '_>,
    key: &str,
    value: Option<Value>,
) -> Result<(), Error> {
    let chat = call.run.site().chat.clone();
    let (store, folder) = folder(call);
    store
        .set_metadata(folder, &chat, key, value)
        .map_err(refused)
}

/// Changes the run's chat through the store, which backs it up, gives it a
/// fresh integrity and puts it on the change feed. The chat is read and
/// written under the store's own lock, so nothing else writes in between.
pub(super) fn change_chat(
    call: &mut Call<'_, '_>,
    edit: impl FnOnce(&mut Chat),
) -> Result<(), Error> {
    let name = call.run.site().chat.clone();
    let now = Timestamp::from_unix_millis(jiff::Timestamp::now().as_millisecond());
    let (store, folder) = folder(call);
    let opened = store.open(folder, &name).map_err(refused)?;
    store
        .change(folder, &name, &opened.revision, now, |held| {
            edit(held);
            Ok(())
        })
        .map_err(refused)?;
    Ok(())
}
