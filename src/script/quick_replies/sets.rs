//! The quick reply sets a chat has in play, and finding one quick reply in
//! them.
//!
//! A set is a file of the `QuickReplies` folder, and which sets a chat has in
//! play is three lists: the global one in `settings.json`, the chat's own in
//! its `chat_metadata`, and the character's in `settings.json`. Every reader
//! here takes them in that order, which is the order
//! `AutoExecuteHandler.getCommands` collects them in
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js#L35>).

use crate::api::state::Shared;
use crate::format::chat::Header;
use crate::format::quick_reply::{QuickReply, Set};
use crate::script::run::Site;
use crate::script::run::error::Error;
use crate::store::chats::Folder as Chats;
use crate::store::data_dir::Kind;
use crate::store::presets::folder::Folder;
use crate::store::settings::file::{Settings, SettingsError};
use crate::store::settings::quick_replies::{self as picked, CHAT_METADATA, Config};
use crate::store::settings::tags;

/// One of the seven automatic runs a flag on a quick reply asks for. The
/// eighth, a world info entry's automation id, matches a name rather than a
/// flag and goes through [`automated`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trigger {
    /// `executeOnStartup`.
    Startup,
    /// `executeOnUser`.
    User,
    /// `executeOnAi`.
    Ai,
    /// `executeOnChatChange`.
    ChatChange,
    /// `executeOnGroupMemberDraft`.
    GroupMemberDraft,
    /// `executeOnNewChat`.
    NewChat,
    /// `executeBeforeGeneration`.
    BeforeGeneration,
}

impl Trigger {
    /// Whether the reply asks for this run.
    fn wanted(self, reply: &QuickReply) -> bool {
        match self {
            Self::Startup => reply.execute_on_startup,
            Self::User => reply.execute_on_user,
            Self::Ai => reply.execute_on_ai,
            Self::ChatChange => reply.execute_on_chat_change,
            Self::GroupMemberDraft => reply.execute_on_group_member_draft,
            Self::NewChat => reply.execute_on_new_chat,
            Self::BeforeGeneration => reply.execute_before_generation,
        }
    }

    /// The field the flag lives under, which a log line names the run by.
    #[must_use]
    pub fn field(self) -> &'static str {
        match self {
            Self::Startup => "executeOnStartup",
            Self::User => "executeOnUser",
            Self::Ai => "executeOnAi",
            Self::ChatChange => "executeOnChatChange",
            Self::GroupMemberDraft => "executeOnGroupMemberDraft",
            Self::NewChat => "executeOnNewChat",
            Self::BeforeGeneration => "executeBeforeGeneration",
        }
    }
}

/// One quick reply, and the set it was found in.
#[derive(Clone, Debug)]
pub struct Found {
    /// The name of the set that holds it.
    pub set: String,
    /// Whether that set only fills the client's input rather than running
    /// what its replies hold, `disableSend`.
    pub disable_send: bool,
    pub reply: QuickReply,
}

impl Found {
    /// How SillyTavern names the run a quick reply makes, `Set.Label`.
    #[must_use]
    pub fn source(&self) -> String {
        format!("{}.{}", self.set, self.reply.label)
    }

    fn of(set: &Set, reply: &QuickReply) -> Self {
        Self {
            set: set.name.clone(),
            disable_send: set.disable_send,
            reply: reply.clone(),
        }
    }
}

/// The `QuickReplies` folder of the data folder.
pub(crate) fn files(state: &Shared) -> Folder<'_> {
    Folder::new(state.data(), Kind::QuickReplies)
}

/// The name of every set, sorted.
pub(crate) fn names(state: &Shared) -> Result<Vec<String>, Error> {
    files(state).names().map_err(refused)
}

/// The set `name`, or `None` when no file carries that name. A set whose
/// `name` key says otherwise keeps the name of its file, which is the name
/// every list and every command uses.
pub(crate) fn read(state: &Shared, name: &str) -> Result<Option<Set>, Error> {
    let Ok(fields) = files(state).read(name) else {
        return Ok(None);
    };
    let mut set = Set::from_fields(&fields);
    set.name = name.to_owned();
    Ok(Some(set))
}

/// Writes `set` under its own name, through the store, so the change feed
/// carries it.
pub(crate) fn save(state: &Shared, set: &Set) -> Result<(), Error> {
    files(state)
        .save(&set.name, &set.to_fields())
        .map_err(refused)
}

/// Deletes the set `name`, and answers whether there was one.
pub(crate) fn delete(state: &Shared, name: &str) -> Result<bool, Error> {
    Ok(files(state).delete(name).is_ok())
}

/// The set list every chat shows.
pub(crate) fn global(settings: &Settings) -> Config {
    picked::config(settings)
}

/// The set list of the chat's character, empty for a group chat, which has no
/// character of its own.
pub(crate) fn of_character(settings: &Settings, site: &Site) -> Config {
    let Some(card) = site.card.as_deref() else {
        return Config::default();
    };
    picked::character_config(settings, &tags::character_key(card))
}

/// The set list the chat's own `chat_metadata.quickReply` holds.
pub(crate) fn of_chat(state: &Shared, site: &Site) -> Result<Config, Error> {
    let held = state
        .chats()
        .read(folder(site), &site.chat)
        .map_err(refused)?;
    let found = held
        .header()
        .and_then(Header::metadata)
        .and_then(|metadata| metadata.get(CHAT_METADATA))
        .cloned();
    Ok(Config::from_value(found.as_ref()))
}

/// Changes the set list every chat shows, under the settings file's lock, so
/// the change feed carries it.
pub(crate) fn change_global(state: &Shared, change: impl FnOnce(&mut Config)) -> Result<(), Error> {
    Settings::change(state.data(), |settings| {
        let mut config = picked::config(settings);
        change(&mut config);
        picked::set_config(settings, &config);
        Ok::<(), SettingsError>(())
    })
    .map_err(refused)
}

/// Changes the set list the chat's own `chat_metadata.quickReply` holds,
/// through the chats store, so the change feed carries it.
pub(crate) fn change_chat(
    state: &Shared,
    site: &Site,
    change: impl FnOnce(&mut Config),
) -> Result<(), Error> {
    let mut config = of_chat(state, site)?;
    change(&mut config);
    state
        .chats()
        .set_metadata(
            folder(site),
            &site.chat,
            CHAT_METADATA,
            Some(config.to_value()),
        )
        .map_err(refused)
}

/// Every set the chat has in play, in the order the three lists are read: the
/// global list, the chat's own, then the character's. A name no file carries
/// is left out, as SillyTavern leaves out a link whose set it cannot find.
pub(crate) fn active(state: &Shared, site: &Site) -> Result<Vec<Set>, Error> {
    let settings = read_settings(state)?;
    let lists = [
        global(&settings),
        of_chat(state, site)?,
        of_character(&settings, site),
    ];
    let mut found = Vec::new();
    for list in &lists {
        for link in &list.set_list {
            if let Some(set) = read(state, &link.set)? {
                found.push(set);
            }
        }
    }
    Ok(found)
}

/// The sets a quick reply's index counts over: the global list and the chat's
/// own, which is what `QuickReplyApi.executeQuickReplyByIndex` flattens
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/api/QuickReplyApi.js#L60>).
pub(crate) fn pressed(state: &Shared, site: &Site) -> Result<Vec<Set>, Error> {
    let settings = read_settings(state)?;
    let mut found = Vec::new();
    for list in [global(&settings), of_chat(state, site)?] {
        for link in &list.set_list {
            if let Some(set) = read(state, &link.set)? {
                found.push(set);
            }
        }
    }
    Ok(found)
}

/// The quick replies `trigger` runs, in the order the sets are read.
pub(crate) fn triggered(
    state: &Shared,
    site: &Site,
    trigger: Trigger,
) -> Result<Vec<Found>, Error> {
    Ok(active(state, site)?
        .iter()
        .flat_map(|set| {
            set.replies
                .iter()
                .filter(|reply| trigger.wanted(reply))
                .map(|reply| Found::of(set, reply))
                .collect::<Vec<_>>()
        })
        .collect())
}

/// The quick replies the automation ids of the world info entries that just
/// activated run: those carrying an id that is not empty and is among them
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js#L85>).
pub(crate) fn automated(state: &Shared, site: &Site, ids: &[String]) -> Result<Vec<Found>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(active(state, site)?
        .iter()
        .flat_map(|set| {
            set.replies
                .iter()
                .filter(|reply| {
                    !reply.automation_id.is_empty() && ids.contains(&reply.automation_id)
                })
                .map(|reply| Found::of(set, reply))
                .collect::<Vec<_>>()
        })
        .collect())
}

/// The quick reply `name` names, as `executeQuickReplyByName` finds it: the
/// first reply of the sets in play whose label it is, else the reply of
/// `Set.Label`, where the set is any file of the folder and the label is the
/// rest of the name, dots and all
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/index.js#L183>).
pub(crate) fn named(state: &Shared, site: &Site, name: &str) -> Result<Option<Found>, Error> {
    let wanted = name.trim();
    for set in active(state, site)? {
        if let Some(reply) = set.replies.iter().find(|reply| reply.label == wanted) {
            return Ok(Some(Found::of(&set, reply)));
        }
    }
    let Some((set_name, label)) = wanted.split_once('.') else {
        return Ok(None);
    };
    let Some(set) = read(state, set_name)? else {
        return Ok(None);
    };
    Ok(set
        .replies
        .iter()
        .find(|reply| reply.label == label)
        .map(|reply| Found::of(&set, reply)))
}

/// The quick reply at `index` of the sets in play, counted from zero over
/// their replies in order.
pub(crate) fn at(state: &Shared, site: &Site, index: usize) -> Result<Option<Found>, Error> {
    let mut left = index;
    for set in pressed(state, site)? {
        match set.replies.get(left) {
            Some(reply) => return Ok(Some(Found::of(&set, reply))),
            None => left -= set.replies.len(),
        }
    }
    Ok(None)
}

/// The place in `set` of the reply a command names: the reply whose `id` it
/// is when `id` is given, else the first reply carrying `label`, which is how
/// `getQrByLabel` reads the two arguments
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/api/QuickReplyApi.js#L43>).
pub(crate) fn place(set: &Set, label: Option<&str>, id: Option<i64>) -> Option<usize> {
    if let Some(id) = id {
        return set.replies.iter().position(|reply| reply.id == Some(id));
    }
    let label = label?;
    set.replies.iter().position(|reply| reply.label == label)
}

/// The settings as the file holds them.
pub(crate) fn read_settings(state: &Shared) -> Result<Settings, Error> {
    Settings::read_or_new(state.data()).map_err(refused)
}

/// Whether quick replies run at all, `quickReplyV2.isEnabled`. The switch
/// holds for the buttons and for every automatic run alike.
pub(crate) fn enabled(settings: &Settings) -> bool {
    picked::switches(settings).is_enabled
}

/// The folder the chat lies in: the card's, or the one every group chat
/// shares.
fn folder(site: &Site) -> Chats<'_> {
    match site.card.as_deref() {
        Some(card) => Chats::Card(card),
        None => Chats::Group,
    }
}

/// What a store said, as a command refuses it.
fn refused(problem: impl std::fmt::Display) -> Error {
    Error::refused(problem.to_string())
}
