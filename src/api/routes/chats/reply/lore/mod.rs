//! The lorebooks a turn draws on: which ones are in play, the entries a
//! vector search recalls, the scan over them, and the timers the scan leaves
//! in the chat's header.

pub mod recall;

use serde_json::Value;

use crate::api::error::Error;
use crate::api::routes::chats::reply::Kind;
use crate::api::routes::chats::reply::turn::{COUNTER, random};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::format::chat::{Chat, Header};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::world_info::activation::{self, Activated, Scan, activate};
use crate::prompt::world_info::book::Book;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;
use crate::store::worlds::{self, Worlds};

/// `chat_metadata.world_info`, the lorebook the chat draws on.
const CHAT_BOOK: &str = "world_info";

/// `chat_metadata.timedWorldInfo`, where the sticky and cooldown timers live.
const TIMERS: &str = "timedWorldInfo";

/// The lorebooks the turn over `chat` draws on: the chat's, the character's
/// and the global ones.
pub(in crate::api::routes::chats::reply) fn books(
    shared: &Shared,
    settings: &Settings,
    character: &Card,
    chat: &Chat,
) -> Result<Vec<Book>, Error> {
    let chat_book = chat
        .header()
        .and_then(Header::metadata)
        .and_then(|metadata| metadata.get(CHAT_BOOK))
        .and_then(Value::as_str);
    Ok(Worlds::new(shared.data()).selected(
        Some(character),
        chat_book,
        &worlds::global(settings),
    )?)
}

/// The lorebooks a turn draws on, and the scan over them.
pub(in crate::api::routes::chats::reply) struct Lore<'a> {
    pub(in crate::api::routes::chats::reply) books: &'a [Book],
    /// The entries a vector search activated.
    pub(in crate::api::routes::chats::reply) forced: &'a [(String, i64)],
    pub(in crate::api::routes::chats::reply) settings: &'a Settings,
    pub(in crate::api::routes::chats::reply) card: &'a str,
    pub(in crate::api::routes::chats::reply) character: &'a Card,
    pub(in crate::api::routes::chats::reply) kind: Kind,
    pub(in crate::api::routes::chats::reply) preset: &'a Preset,
}

impl Lore<'_> {
    /// The entries the chat activates, or `None` when no lorebook is in play.
    /// The scan writes its timers into `header`.
    pub(in crate::api::routes::chats::reply) fn activate(
        &self,
        context: &Context,
        variables: &mut Variables,
        header: &mut Value,
    ) -> Option<Activated> {
        if self.books.is_empty() {
            return None;
        }
        let settings = activation::Settings {
            max_context: usize::try_from(self.preset.openai_max_context).unwrap_or_default(),
            model: context.model.clone(),
            ..self.world_info_settings()
        };
        let mut scan = Scan {
            trigger: self.kind.trigger().to_owned(),
            character: self.card.to_owned(),
            creator_notes: self.character.creator_notes.clone(),
            depth_prompt: self.character.extensions.depth_prompt.prompt.clone(),
            seed: random(),
            forced: self.forced.to_vec(),
            ..Scan::new(header)
        };
        Some(activate(
            self.books, context, variables, &settings, &COUNTER, &mut scan,
        ))
    }

    /// The scan settings `settings.json` holds under `world_info`, with
    /// SillyTavern's defaults for any it leaves out.
    fn world_info_settings(&self) -> activation::Settings {
        let defaults = activation::Settings::default();
        let number = |key: &str, default: usize| {
            self.settings
                .at(&["world_info", key])
                .and_then(Value::as_u64)
                .and_then(|found| usize::try_from(found).ok())
                .unwrap_or(default)
        };
        let switch = |key: &str, default: bool| {
            self.settings
                .at(&["world_info", key])
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        activation::Settings {
            scan_depth: number("depth", defaults.scan_depth),
            budget_percent: number("budget", defaults.budget_percent),
            budget_cap: number("budget_cap", defaults.budget_cap),
            recursive: switch("recursive", defaults.recursive),
            case_sensitive: switch("case_sensitive", defaults.case_sensitive),
            match_whole_words: switch("match_whole_words", defaults.match_whole_words),
            ..defaults
        }
    }
}

/// The sticky and cooldown timers a scan wrote into `header`, if any.
pub(in crate::api::routes::chats::reply) fn timers(header: &Value) -> Option<Value> {
    Some(header["chat_metadata"][TIMERS].clone()).filter(|timers| !timers.is_null())
}

/// The automation ids of the entries the scan activated, each once and in the
/// order they went into the prompt.
///
/// SillyTavern emits `WORLD_INFO_ACTIVATED` with the activated entries and
/// `AutoExecuteHandler.handleWIActivation` runs the quick replies whose
/// `automationId` is among theirs
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/quick-reply/src/AutoExecuteHandler.js#L85>).
pub(in crate::api::routes::chats::reply) fn automations(
    books: &[Book],
    found: &Activated,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for (book, uid) in places(found) {
        let Some(id) = books
            .iter()
            .filter(|held| held.name == book)
            .flat_map(|held| &held.entries)
            .find(|entry| entry.uid == uid)
            .map(|entry| entry.automation_id.clone())
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Which book and entry each activated entry is, wherever in the prompt it
/// went.
fn places(found: &Activated) -> Vec<(String, i64)> {
    let grouped = found
        .at_depth
        .iter()
        .flat_map(|group| &group.entries)
        .chain(found.outlets.iter().flat_map(|outlet| &outlet.entries));
    [
        &found.before,
        &found.after,
        &found.an_top,
        &found.an_bottom,
        &found.em_top,
        &found.em_bottom,
    ]
    .into_iter()
    .flatten()
    .chain(grouped)
    .map(|active| (active.book.clone(), active.uid))
    .collect()
}
