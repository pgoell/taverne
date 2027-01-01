//! The lorebooks a turn draws on: which ones are in play, the entries a
//! vector search recalls, the scan over them, and the timers the scan leaves
//! in the chat's header.

pub mod recall;

use serde_json::{Map, Value};

use crate::api::error::Error;
use crate::api::routes::chats::messages::filling::header_of;
use crate::api::routes::chats::reply::Kind;
use crate::api::routes::chats::reply::turn::cast::{Cast, Home};
use crate::api::routes::chats::reply::turn::shown::LoreHit;
use crate::api::routes::chats::reply::turn::{COUNTER, random};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::format::chat::{Chat, Header};
use crate::prompt::build::context::Inputs;
use crate::prompt::injection::note::Note;
use crate::prompt::injection::vectors::recall::Recalled;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::regex::scripts::Scripts;
use crate::prompt::world_info::activation::{Activated, Active, DepthGroup, Scan, activate};
use crate::prompt::world_info::book::{Book, Entry, Role};
use crate::store::settings::file::Settings;
use crate::store::settings::personas::Persona;
use crate::store::settings::tags;
use crate::store::worlds::{self, Selection, WorldInfoSettings, Worlds};

/// `chat_metadata.world_info`, the lorebook the chat draws on.
const CHAT_BOOK: &str = "world_info";

/// `chat_metadata.timedWorldInfo`, where the sticky and cooldown timers live.
const TIMERS: &str = "timedWorldInfo";

/// The lorebooks the turn over `chat` draws on: the chat's, every active
/// character's primary, extra and embedded books, the persona's book and the
/// global ones.
pub(in crate::api::routes::chats::reply) fn books(
    shared: &Shared,
    settings: &Settings,
    cast: &Cast,
    character: &Card,
    persona: Option<&Persona>,
    chat: &Chat,
) -> Result<Vec<Book>, Error> {
    let characters: Vec<(&str, &Card)> = match &cast.ensemble {
        Some(ensemble) => ensemble
            .cards
            .iter()
            .map(|(file, card)| (file.strip_suffix(".png").unwrap_or(file.as_str()), card))
            .collect(),
        None => vec![(cast.speaker.as_str(), character)],
    };
    let chat_book = chat
        .header()
        .and_then(Header::metadata)
        .and_then(|metadata| metadata.get(CHAT_BOOK))
        .and_then(Value::as_str);
    let cards: Vec<&Card> = characters.iter().map(|(_, card)| *card).collect();
    let extra: Vec<String> = characters
        .iter()
        .flat_map(|(stem, _)| worlds::extra_books(settings, stem))
        .collect();
    let persona_book = persona
        .map(|found| found.lorebook.as_str())
        .filter(|name| !name.is_empty());
    let global = worlds::global(settings);
    Ok(Worlds::new(shared.data()).selected_for(&Selection {
        cards: &cards,
        extra: &extra,
        chat_book,
        persona_book,
        global: &global,
    })?)
}

/// Fills `context.outlets` from the outlets that activated in `found`.
pub(in crate::api::routes::chats::reply) fn apply_outlets(
    found: Option<&Activated>,
    context: &mut Context,
) {
    let Some(found) = found else {
        return;
    };
    for outlet in &found.outlets {
        let text = outlet
            .entries
            .iter()
            .map(|entry| entry.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        context.outlets.insert(outlet.name.clone(), text);
    }
}

/// Everything lorebook & vector preparation produces for one turn.
pub(in crate::api::routes::chats::reply) struct Prepared {
    pub recalled: Recalled,
    pub activated: Option<Activated>,
    pub timers_before: Option<Value>,
    pub timers: Option<Value>,
    pub automations: Vec<String>,
    pub hits: Vec<LoreHit>,
    pub over_budget: bool,
}

/// Inputs for preparing lorebooks and vector recall for one turn.
pub(in crate::api::routes::chats::reply) struct TurnLore<'a> {
    pub shared: &'a Shared,
    pub settings: &'a Settings,
    pub cast: &'a Cast,
    pub home: &'a Home,
    pub chat_id: &'a str,
    pub card: &'a str,
    pub character: &'a Card,
    pub persona: Option<&'a Persona>,
    pub scripts: &'a Scripts,
    pub kind: Kind,
    pub skip_wian: bool,
    pub stabilize: bool,
    pub prefix_seed: Option<(Clock, u64)>,
}

/// Loads active lorebooks, runs vector recall, activates World Info before
/// hiding recalled chat messages, populates outlets, and collects diagnostics.
pub(in crate::api::routes::chats::reply) async fn prepare(
    input: &TurnLore<'_>,
    prompted: &mut Chat,
    context: &mut Context,
    variables: &mut Variables,
) -> Result<Prepared, Error> {
    let books = if input.skip_wian {
        Vec::new()
    } else {
        books(
            input.shared,
            input.settings,
            input.cast,
            input.character,
            input.persona,
            prompted,
        )?
    };
    let recalled = recall::recall(
        input.shared,
        input.settings,
        input.home,
        input.chat_id,
        prompted,
        &books,
    )
    .await;
    let mut header = header_of(prompted);
    let timers_before = timers(&header);
    let lore = Lore {
        books: &books,
        forced: &recalled.entries,
        settings: input.settings,
        card: input.card,
        character: input.character,
        kind: input.kind,
        prioritize_static: input.stabilize,
        prefix_seed: input.prefix_seed,
    };
    let scanned = lore.activate(context, variables, &mut header);
    if !input.stabilize {
        recalled.hide(prompted);
    }
    context.messages = Inputs {
        card: None,
        persona: None,
        chat: Some(prompted),
        chat_id: input.chat_id,
        clock: context.clock,
        random_seed: context.random_seed,
        model: &context.model,
        input: "",
    }
    .context()
    .messages;
    let timers = scanned.as_ref().and_then(|_| timers(&header));
    let mut activated =
        scanned.map(|found| input.scripts.prompt_world_info(&found, context, variables));
    if input.stabilize
        && let Some(found) = activated.as_mut()
    {
        let note = Note::read(prompted.header().and_then(Header::metadata), input.settings);
        defer_dynamic(&books, found, note.fires(user_messages(prompted)));
    }
    apply_outlets(activated.as_ref(), context);
    let automations = activated
        .as_ref()
        .map(|found| automations(&books, found))
        .unwrap_or_default();
    let (hits, over_budget) = shown_hits(&books, activated.as_ref());
    Ok(Prepared {
        recalled,
        activated,
        timers_before,
        timers,
        automations,
        hits,
        over_budget,
    })
}

/// How many of the chat's messages the persona sent, which the author's
/// note's interval counts.
pub(in crate::api::routes::chats::reply) fn user_messages(chat: &Chat) -> usize {
    chat.messages()
        .filter(|message| message.speaker().is_user())
        .count()
}

/// Moves non-static entries out of `before`, `after`, `an_top`, `an_bottom`,
/// `em_top`, `em_bottom` and the outlets into `AtDepth(0, System)`, and clamps
/// any `at_depth` groups with `depth > 0` to depth 0 so activations and depth
/// shifts leave the cached prefix intact.
///
/// The entries around the author's note stay with it on a turn the note does
/// not fire, which is what keeps them out of that turn's prompt.
fn defer_dynamic(books: &[Book], found: &mut Activated, note_fires: bool) {
    let is_static = |active: &Active| {
        books
            .iter()
            .filter(|held| held.name == active.book)
            .flat_map(|held| &held.entries)
            .find(|entry| entry.uid == active.uid)
            .is_some_and(Entry::is_static)
    };
    let mut deferred = Vec::new();
    let around_note = [&mut found.an_top, &mut found.an_bottom];
    let outlets = found.outlets.iter_mut().map(|outlet| &mut outlet.entries);
    for bucket in [&mut found.before, &mut found.after]
        .into_iter()
        .chain(around_note.into_iter().filter(|_| note_fires))
        .chain([&mut found.em_top, &mut found.em_bottom])
        .chain(outlets)
    {
        let mut kept = Vec::with_capacity(bucket.len());
        for active in std::mem::take(bucket) {
            if is_static(&active) {
                kept.push(active);
            } else {
                deferred.push(active);
            }
        }
        *bucket = kept;
    }
    found.outlets.retain(|outlet| !outlet.entries.is_empty());
    let mut merged: Vec<DepthGroup> = Vec::new();
    if !deferred.is_empty() {
        merged.push(DepthGroup {
            depth: 0,
            role: Role::System,
            entries: deferred,
        });
    }
    for mut group in std::mem::take(&mut found.at_depth) {
        group.depth = 0;
        match merged
            .iter_mut()
            .find(|existing| existing.depth == 0 && existing.role == group.role)
        {
            Some(existing) => existing.entries.extend(group.entries),
            None => merged.push(group),
        }
    }
    found.at_depth = merged;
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
    pub(in crate::api::routes::chats::reply) prioritize_static: bool,
    pub(in crate::api::routes::chats::reply) prefix_seed: Option<(Clock, u64)>,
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
        let mut settings = WorldInfoSettings::read(self.settings)
            .into_activation(context.max_context, context.model.clone());
        settings.prioritize_static = self.prioritize_static;
        settings.prefix_seed = self.prefix_seed;
        let mut scan = Scan {
            trigger: self.kind.trigger().to_owned(),
            character: self.card.to_owned(),
            tags: tags::of(&tags::map(self.settings), &tags::character_key(self.card)),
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
}

/// Three-way merge of `chat_metadata.timedWorldInfo` (`sticky` and `cooldown`),
/// keeping keys modified concurrently by tools or quick replies while applying
/// keys this turn started, updated, or expired.
pub(in crate::api::routes::chats::reply) fn merge_timers(
    before: Option<&Value>,
    after: &Value,
    current: Option<&Value>,
) -> Value {
    let mut merged = Map::new();
    for bucket in ["sticky", "cooldown"] {
        let mut map = current
            .and_then(|value| value.get(bucket))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let before_map = before
            .and_then(|value| value.get(bucket))
            .and_then(Value::as_object);
        let after_map = after.get(bucket).and_then(Value::as_object);
        if let Some(before_map) = before_map {
            for (key, old) in before_map {
                let next = after_map.and_then(|items| items.get(key));
                if next != Some(old) {
                    match next {
                        Some(updated) => {
                            map.insert(key.clone(), updated.clone());
                        }
                        None => {
                            map.shift_remove(key);
                        }
                    }
                }
            }
        }
        if let Some(after_map) = after_map {
            for (key, next) in after_map {
                let old = before_map.and_then(|items| items.get(key));
                if old != Some(next) {
                    map.insert(key.clone(), next.clone());
                }
            }
        }
        merged.insert(bucket.to_owned(), Value::Object(map));
    }
    Value::Object(merged)
}

/// Structured summary of every activated lorebook entry for the Prompt Inspector.
pub(in crate::api::routes::chats::reply) fn shown_hits(
    books: &[Book],
    found: Option<&Activated>,
) -> (Vec<LoreHit>, bool) {
    let Some(found) = found else {
        return (Vec::new(), false);
    };
    let mut hits = Vec::new();
    let mut push = |place: String, entries: &[Active]| {
        for active in entries {
            let title = books
                .iter()
                .filter(|held| held.name == active.book)
                .flat_map(|held| &held.entries)
                .find(|entry| entry.uid == active.uid)
                .map(|entry| entry.title.clone())
                .unwrap_or_default();
            hits.push(LoreHit {
                book: active.book.clone(),
                uid: active.uid,
                title,
                place: place.clone(),
                content: active.content.clone(),
            });
        }
    };
    push("Before character".to_owned(), &found.before);
    push("After character".to_owned(), &found.after);
    push("Before author's note".to_owned(), &found.an_top);
    push("After author's note".to_owned(), &found.an_bottom);
    push("Before examples".to_owned(), &found.em_top);
    push("After examples".to_owned(), &found.em_bottom);
    for group in &found.at_depth {
        let role = match group.role {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        push(format!("At depth {} ({role})", group.depth), &group.entries);
    }
    for outlet in &found.outlets {
        push(format!("Outlet: {}", outlet.name), &outlet.entries);
    }
    (hits, found.over_budget)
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
