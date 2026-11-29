//! One turn's prompt, read from the data folder: the card, the persona, the
//! selected preset, the lorebooks and the author's note, run through world
//! info activation, the injection pass and the chat completion builder, in the
//! order SillyTavern's `Generate` in `public/script.js` runs them.

use std::sync::LazyLock;

use serde_json::{Map, Value};

use super::Kind;
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::format::chat::{Chat, Header, NewMessage};
use crate::prompt::build::chat_completion::message::{Message, Role, Source};
use crate::prompt::build::chat_completion::{self, Names, Request as Build, build};
use crate::prompt::build::context::Inputs;
use crate::prompt::build::group::party::{Member, Party};
use crate::prompt::injection::note::{CharaNote, Note};
use crate::prompt::injection::sources::Sources;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::regex::script::Placement;
use crate::prompt::regex::scripts::{self, At, Scripts, Stage};
use crate::prompt::tokens::TokenCounter;
use crate::prompt::world_info::activation::{self, Activated, Scan, activate};
use crate::provider::backend::{self, Caching, Effort, Lifetime, Request, Sampling};
use crate::store::characters::Characters;
use crate::store::chats::{Folder as ChatFolder, Group};
use crate::store::data_dir::Kind as Folder;
use crate::store::presets::chat_completion::Preset;
use crate::store::presets::folder::Folder as Presets;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona, Position};
use crate::store::worlds::{self, Worlds};

/// `continue_nudge_prompt` of SillyTavern 1.19.0's shipped preset.
const CONTINUE_NUDGE: &str = "[Continue your last message without repeating its original content.]";

/// `OR_Website`, the model SillyTavern names for "the one the OpenRouter
/// account picks", which the API itself does not take.
const ACCOUNT_MODEL: &str = "OR_Website";

/// `chat_metadata.world_info`, the lorebook the chat draws on.
const CHAT_BOOK: &str = "world_info";

/// `chat_metadata.timedWorldInfo`, where the sticky and cooldown timers live.
const TIMERS: &str = "timedWorldInfo";

/// Where a request marks the prompt for a provider that caches only what it
/// is told to: the end of the system prompts it opens with, and two changes of
/// role into the history, which moves with the turns so that each request
/// reads the prefix the one before it wrote.
const CACHING: Caching = Caching {
    at_depth: Some(2),
    system_prompt: true,
    lifetime: Lifetime::FiveMinutes,
};

static COUNTER: LazyLock<TokenCounter> = LazyLock::new(TokenCounter::new);

/// Who answers a turn, and the group they answer in, if any.
pub(super) struct Cast {
    /// The card file, without `.png`, of the character who answers.
    pub speaker: String,
    pub ensemble: Option<Ensemble>,
}

/// A group and the cards of its members that were found, in the group's
/// order, each with its card file.
#[derive(Clone)]
pub(super) struct Ensemble {
    pub group: Group,
    pub cards: Vec<(String, Card)>,
}

impl Ensemble {
    /// The group's members, with the cards the store holds for them.
    pub fn read(shared: &Shared, group: Group) -> Self {
        let characters = Characters::new(shared.data().clone());
        let cards = group
            .members()
            .into_iter()
            .filter_map(|avatar| {
                let stem = avatar.strip_suffix(".png")?;
                let card = characters.read(stem).ok()?.card;
                Some((avatar.to_owned(), card))
            })
            .collect();
        Self { group, cards }
    }

    fn members(&self) -> Vec<Member<'_>> {
        self.cards
            .iter()
            .map(|(avatar, card)| Member { avatar, card })
            .collect()
    }
}

/// Where a chat lies: with a card's chats, or with the group chats.
#[derive(Clone, Debug)]
pub(super) enum Home {
    Card(String),
    Group,
}

impl Home {
    pub fn folder(&self) -> ChatFolder<'_> {
        match self {
            Self::Card(card) => ChatFolder::Card(card),
            Self::Group => ChatFolder::Group,
        }
    }
}

impl Cast {
    /// Where the chat lies.
    pub fn home(&self) -> Home {
        match self.ensemble {
            Some(_) => Home::Group,
            None => Home::Card(self.speaker.clone()),
        }
    }

    fn avatar(&self) -> String {
        format!("{}.png", self.speaker)
    }

    /// The speaker's card: from the group's cards in a group, else from the
    /// store.
    fn card(&self, shared: &Shared) -> Result<Card, Error> {
        let avatar = self.avatar();
        let found = self.ensemble.as_ref().and_then(|ensemble| {
            ensemble
                .cards
                .iter()
                .find(|(file, _)| *file == avatar)
                .map(|(_, card)| card.clone())
        });
        match found {
            Some(card) => Ok(card),
            None if self.ensemble.is_some() => Err(Error::new(
                Code::NotFound,
                "the speaker is no member of the group",
            )),
            None => Ok(Characters::new(shared.data().clone())
                .read(&self.speaker)?
                .card),
        }
    }
}

/// What a reply does to the chat once it has arrived.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Plan {
    /// A new message at the end.
    Append,
    /// The character's last message, at that index, makes way for a new one.
    Replace(usize),
    /// A new swipe of the character's last message, at that index, shown.
    Swipe(usize),
    /// More text at the end of the last message, at that index.
    Continue(usize),
}

impl Plan {
    /// What `kind` does to `chat`, which already holds the user's new message
    /// when there is one.
    fn of(kind: Kind, chat: &Chat) -> Result<Self, Error> {
        let last = chat.len().checked_sub(1);
        let character = last.filter(|&index| {
            chat.message(index)
                .is_some_and(|message| !message.speaker().is_user())
        });
        match kind {
            Kind::Send => Ok(Self::Append),
            Kind::Regenerate => Ok(character.map_or(Self::Append, Self::Replace)),
            Kind::Swipe => character.map(Self::Swipe).ok_or_else(|| {
                Error::new(
                    Code::BadRequest,
                    "the chat ends on no message of the character's",
                )
            }),
            Kind::Continue => last
                .map(Self::Continue)
                .ok_or_else(|| Error::new(Code::BadRequest, "the chat has no message to continue")),
        }
    }

    /// The chat the prompt is built from: without the message a reply
    /// replaces.
    fn prompted(&self, chat: &Chat) -> Chat {
        let mut prompted = chat.clone();
        if let Self::Replace(index) | Self::Swipe(index) = *self {
            let _dropped = prompted.delete(index);
        }
        prompted
    }
}

/// A turn ready to send: the prompt, the request that carries it, and what
/// the build changed that the chat and the settings keep.
pub(super) struct Turn {
    pub plan: Plan,
    /// The character's name, which a new message is sent under.
    pub character: String,
    /// The speaker's card file, which a group chat's message carries.
    pub avatar: Option<String>,
    /// The round a group's reply belongs to, `extra.gen_id`, which a
    /// regenerated round takes off the chat whole.
    pub gen_id: Option<i64>,
    /// The prompt as the builder made it, each message with its source.
    pub prompt: Vec<Message>,
    /// The prompt the budget ran out on, when it did.
    pub exceeded: Option<String>,
    pub request: Request,
    /// The variables as the build left them.
    pub variables: Variables,
    /// The world info timers the scan left, when a lorebook was in play.
    pub timers: Option<Value>,
    /// The user's new message, through the regex scripts, to save before the
    /// model is asked.
    pub user: Option<NewMessage>,
    scripts: Scripts,
    context: Context,
}

impl Turn {
    /// `text` the model sent, through the regex scripts that rewrite a
    /// received message before it is stored.
    pub fn received(&mut self, text: &str) -> String {
        stored(
            &self.scripts,
            text,
            Placement::AiOutput,
            &self.context,
            &mut self.variables,
        )
    }

    /// The breakpoints the request carries.
    pub fn breakpoints(&self) -> std::collections::BTreeSet<usize> {
        crate::provider::openrouter::cache::breakpoints(&self.request.messages, &CACHING)
    }
}

/// The name the user writes under in `chat`: the chat's persona's, else the
/// settings' `username`, else SillyTavern's own default.
pub(super) fn user_name(settings: &Settings, chat: &Chat) -> String {
    persona_of(settings, chat)
        .map(|persona| persona.name)
        .or_else(|| {
            settings
                .at(&["username"])
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "User".to_owned())
}

fn persona_of(settings: &Settings, chat: &Chat) -> Option<Persona> {
    personas::for_chat(settings, &header_of(chat))
}

fn header_of(chat: &Chat) -> Value {
    Value::Object(
        chat.header()
            .map(Header::fields)
            .cloned()
            .unwrap_or_default(),
    )
}

/// Builds the prompt for `kind` over `chat`, which `cast` answers, as the
/// files now hold everything but the chat. `model` overrides the preset's.
pub(super) fn prepare(
    shared: &Shared,
    cast: &Cast,
    chat_id: &str,
    mut chat: Chat,
    user: Option<NewMessage>,
    kind: Kind,
    model: Option<String>,
) -> Result<Turn, Error> {
    let settings = shared.settings()?;
    let card = cast.speaker.as_str();
    let character = cast.card(shared)?;
    let fields = preset_fields(shared, &settings)?;
    let preset = Preset::from_fields(&fields);
    let avatar = cast.avatar();
    let members = cast.ensemble.as_ref().map(Ensemble::members);
    let party = cast
        .ensemble
        .as_ref()
        .zip(members.as_deref())
        .map(|(ensemble, members)| Party {
            group: &ensemble.group,
            members,
            speaker: &avatar,
        });
    let names = party.as_ref().map(Party::names);
    let scripts = Scripts::gather(&scripts::Sources {
        settings: &settings,
        character: Some(scripts::Character {
            avatar: &avatar,
            card: &character,
        }),
        preset: Some(scripts::Preset {
            api: "openai",
            name: settings.preset().unwrap_or_default(),
            extensions: fields.get("extensions"),
        }),
    });
    let model = model
        .or_else(|| text_of(&fields, "openrouter_model"))
        .filter(|model| !model.is_empty() && model != ACCOUNT_MODEL)
        .ok_or_else(|| {
            Error::new(
                Code::BadRequest,
                "no model is chosen: pick one from the model list",
            )
        })?;
    let clock = clock();
    let random_seed = random();
    let context_of = |chat: &Chat, variables: &mut Variables| {
        let persona = persona_of(&settings, chat);
        let inputs = Inputs {
            card: Some(&character),
            persona: persona.as_ref(),
            chat: Some(chat),
            chat_id,
            clock,
            random_seed,
            model: &model,
            input: "",
        };
        let context = Context {
            user: user_name(&settings, chat),
            rules: settings.macro_rules(),
            max_context: usize::try_from(preset.openai_max_context).unwrap_or_default(),
            max_response: usize::try_from(preset.openai_max_tokens).unwrap_or_default(),
            last_generation_type: kind.trigger().to_owned(),
            ..inputs.context()
        };
        match &party {
            Some(party) => {
                party.context(context, chat.header().and_then(Header::metadata), variables)
            }
            None => context,
        }
    };
    let mut variables = Variables::new(
        chat.header().and_then(Header::variables),
        settings.variables(),
    );
    let user = user.map(|mut message| {
        let context = context_of(&chat, &mut variables);
        message.text = stored(
            &scripts,
            &message.text,
            Placement::UserInput,
            &context,
            &mut variables,
        );
        let _index = chat.append(message.clone());
        message
    });
    let plan = Plan::of(kind, &chat)?;
    let prompted = plan.prompted(&chat);
    let persona = persona_of(&settings, &prompted);
    let context = context_of(&prompted, &mut variables);
    let mut header = header_of(&prompted);
    let lore = Lore {
        shared,
        settings: &settings,
        card,
        character: &character,
        chat: &prompted,
        kind,
        preset: &preset,
    };
    let scanned = lore.activate(&context, &mut variables, &mut header)?;
    let timers = scanned
        .as_ref()
        .map(|_| header["chat_metadata"][TIMERS].clone())
        .filter(|timers| !timers.is_null());
    let activated =
        scanned.map(|found| scripts.prompt_world_info(&found, &context, &mut variables));
    let continuing = matches!(plan, Plan::Continue(_));
    let rewritten = scripts.prompt_chat(&prompted, continuing, &context, &mut variables);
    let note = Note::read(prompted.header().and_then(Header::metadata), &settings);
    let chara_note = CharaNote::read(&settings, card);
    let depth_prompt = &character.extensions.depth_prompt;
    let member_depth_prompts = party
        .as_ref()
        .map(|party| party.depth_prompts(&context, &mut variables))
        .unwrap_or_default();
    let injections = Sources {
        note: &note,
        chara_note: chara_note.as_ref(),
        depth_prompt: (!depth_prompt.prompt.trim().is_empty()).then_some(depth_prompt),
        member_depth_prompts: &member_depth_prompts,
        persona: persona.as_ref(),
        world_info: activated.as_ref(),
        user_messages: prompted
            .messages()
            .filter(|message| message.speaker().is_user())
            .count(),
    }
    .gather();
    let built = build(Build {
        preset: &preset,
        chat: &rewritten,
        persona_at: persona
            .as_ref()
            .map_or(Position::Nowhere, |found| found.position),
        world_info: activated.as_ref(),
        injections: &injections,
        settings: &builder_settings(&fields, &settings),
        context: &context,
        variables,
        counter: &COUNTER,
        group: names.as_deref(),
    });
    let mut prompt = built.messages;
    if let Plan::Continue(_) = plan {
        let nudge =
            text_of(&fields, "continue_nudge_prompt").unwrap_or_else(|| CONTINUE_NUDGE.to_owned());
        prompt.push(Message::new(
            Role::System,
            nudge,
            Source::ContinueNudge,
            &COUNTER,
            &model,
        ));
    }
    let request = Request {
        sampling: sampling(&preset),
        reasoning: effort(&fields),
        caching: CACHING,
        ..Request::new(model, sent(&prompt))
    };
    Ok(Turn {
        plan,
        avatar: cast.ensemble.as_ref().map(|_| avatar.clone()),
        gen_id: None,
        character: character.name,
        prompt,
        exceeded: built.exceeded,
        request,
        variables: built.variables,
        timers,
        user,
        scripts,
        context,
    })
}

/// `text` through the scripts that rewrite a message as it is stored.
fn stored(
    scripts: &Scripts,
    text: &str,
    placement: Placement,
    context: &Context,
    variables: &mut Variables,
) -> String {
    let at = At {
        placement,
        stage: Stage::Stored,
        depth: None,
        edit: false,
        character: None,
    };
    scripts.apply(text, &at, context, variables)
}

/// The fields of the preset the settings select.
fn preset_fields(shared: &Shared, settings: &Settings) -> Result<Map<String, Value>, Error> {
    let name = settings.preset().ok_or_else(|| {
        Error::new(
            Code::BadRequest,
            "no chat completion preset is selected: pick one",
        )
    })?;
    Ok(Presets::new(shared.data(), Folder::OpenAiSettings).read(name)?)
}

fn text_of(fields: &Map<String, Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// The builder's settings: the preset's own formats, and the `power_user`
/// switches the settings hold.
fn builder_settings(fields: &Map<String, Value>, settings: &Settings) -> chat_completion::Settings {
    let defaults = chat_completion::Settings::default();
    let text = |key: &str, default: String| text_of(fields, key).unwrap_or(default);
    let switch = |key: &str, default: bool| {
        settings
            .at(&["power_user", key])
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    chat_completion::Settings {
        wi_format: text("wi_format", defaults.wi_format),
        scenario_format: text("scenario_format", defaults.scenario_format),
        personality_format: text("personality_format", defaults.personality_format),
        new_chat_prompt: text("new_chat_prompt", defaults.new_chat_prompt),
        new_group_chat_prompt: text("new_group_chat_prompt", defaults.new_group_chat_prompt),
        new_example_chat_prompt: text("new_example_chat_prompt", defaults.new_example_chat_prompt),
        group_nudge_prompt: text("group_nudge_prompt", defaults.group_nudge_prompt),
        names: fields
            .get("names_behavior")
            .and_then(Value::as_i64)
            .map_or(defaults.names, Names::of_number),
        send_if_empty: text("send_if_empty", defaults.send_if_empty),
        prefer_character_prompt: switch(
            "prefer_character_prompt",
            defaults.prefer_character_prompt,
        ),
        prefer_character_jailbreak: switch(
            "prefer_character_jailbreak",
            defaults.prefer_character_jailbreak,
        ),
        collapse_newlines: switch("collapse_newlines", defaults.collapse_newlines),
        pin_examples: switch("pin_examples", defaults.pin_examples),
        history_step: defaults.history_step,
    }
}

/// The lorebooks a turn draws on, and the scan over them.
struct Lore<'a> {
    shared: &'a Shared,
    settings: &'a Settings,
    card: &'a str,
    character: &'a Card,
    chat: &'a Chat,
    kind: Kind,
    preset: &'a Preset,
}

impl Lore<'_> {
    /// The entries the chat activates, or `None` when no lorebook is in play.
    /// The scan writes its timers into `header`.
    fn activate(
        &self,
        context: &Context,
        variables: &mut Variables,
        header: &mut Value,
    ) -> Result<Option<Activated>, Error> {
        let chat_book = self
            .chat
            .header()
            .and_then(Header::metadata)
            .and_then(|metadata| metadata.get(CHAT_BOOK))
            .and_then(Value::as_str);
        let books = Worlds::new(self.shared.data()).selected(
            Some(self.character),
            chat_book,
            &worlds::global(self.settings),
        )?;
        if books.is_empty() {
            return Ok(None);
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
            ..Scan::new(header)
        };
        Ok(Some(activate(
            &books, context, variables, &settings, &COUNTER, &mut scan,
        )))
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

/// The preset's samplers, as SillyTavern sends them to OpenRouter.
fn sampling(preset: &Preset) -> Sampling {
    Sampling {
        temperature: Some(preset.temperature),
        top_p: Some(preset.top_p),
        top_k: u32::try_from(preset.top_k).ok(),
        min_p: Some(preset.min_p),
        top_a: Some(preset.top_a),
        repetition_penalty: Some(preset.repetition_penalty),
        frequency_penalty: Some(preset.frequency_penalty),
        presence_penalty: Some(preset.presence_penalty),
        max_tokens: u32::try_from(preset.openai_max_tokens).ok(),
        ..Sampling::default()
    }
}

/// `reasoning_effort` of the preset, when it names an effort to ask for.
fn effort(fields: &Map<String, Value>) -> Option<Effort> {
    match fields.get("reasoning_effort").and_then(Value::as_str)? {
        "low" | "min" => Some(Effort::Low),
        "medium" => Some(Effort::Medium),
        "high" | "max" => Some(Effort::High),
        _ => None,
    }
}

/// The prompt as the provider takes it. A dialogue example's `name` has no
/// place in the provider's message and is left out.
fn sent(prompt: &[Message]) -> Vec<backend::Message> {
    prompt
        .iter()
        .map(|message| backend::Message {
            role: match message.role {
                Role::System => backend::Role::System,
                Role::User => backend::Role::User,
                Role::Assistant => backend::Role::Assistant,
            },
            content: message.text.clone(),
        })
        .collect()
}

/// This moment, in the zone the server runs in.
fn clock() -> Clock {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    Clock {
        now: now.timestamp().as_millisecond(),
        offset: now.offset().seconds() / 60,
    }
}

/// A fresh seed for each turn, so every `{{random}}` and every roll of the
/// scan draws afresh.
pub(super) fn random() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    u64::from_le_bytes(bytes)
}
