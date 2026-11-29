//! One turn's prompt, read from the data folder: the card, the persona, the
//! selected preset, the lorebooks and the author's note, run through world
//! info activation, the injection pass and the chat completion builder, in the
//! order SillyTavern's `Generate` in `public/script.js` runs them.

use std::sync::LazyLock;

use serde_json::Value;

use super::Kind;
use super::lore::recall::recall;
use super::lore::{self, Lore, books};
use super::media::{self, LeftOut, Pending};
use super::preset::{Inlining, builder_settings, preset_fields, text_of};
use crate::api::error::{Code, Error};
use crate::api::state::Shared;
use crate::format::card::Card;
use crate::format::chat::{Chat, Header, NewMessage};
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::chat_completion::request::processing::{Processed, PromptNames, process};
use crate::prompt::build::chat_completion::request::{Outgoing, request};
use crate::prompt::build::chat_completion::settings::Processing;
use crate::prompt::build::chat_completion::{Request as Build, build};
use crate::prompt::build::context::Inputs;
use crate::prompt::build::context::Kind as Generation;
use crate::prompt::build::group::party::{Member, Party};
use crate::prompt::build::reasoning::history::{self, Turn as Reasoned};
use crate::prompt::build::reasoning::split::Split;
use crate::prompt::build::reasoning::stored::Reasoning;
use crate::prompt::build::reasoning::template::Settings as Thinking;
use crate::prompt::injection::note::{CharaNote, Note};
use crate::prompt::injection::sources::Sources;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::context::{Clock, Context};
use crate::prompt::regex::script::Placement;
use crate::prompt::regex::scripts::{self, At, Scripts, Stage};
use crate::prompt::tokens::TokenCounter;
use crate::provider::backend::{Caching, Lifetime, Request};
use crate::store::characters::Characters;
use crate::store::chats::{Folder as ChatFolder, Group};
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::file::Settings;
use crate::store::settings::personas::{self, Persona, Position};

/// `OR_Website`, the model SillyTavern names for "the one the OpenRouter
/// account picks", which the API itself does not take.
const ACCOUNT_MODEL: &str = "OR_Website";

/// Where a request marks the prompt for a provider that caches only what it
/// is told to: the end of the system prompts it opens with, and two changes of
/// role into the history, which moves with the turns so that each request
/// reads the prefix the one before it wrote.
const CACHING: Caching = Caching {
    at_depth: Some(2),
    system_prompt: true,
    lifetime: Lifetime::FiveMinutes,
};

pub(super) static COUNTER: LazyLock<TokenCounter> = LazyLock::new(TokenCounter::new);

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
    /// What splits marked reasoning out of the reply, when the settings ask.
    pub split: Option<Split>,
    /// The reasoning of the message a continuing turn adds to.
    pub earlier: Option<Reasoning>,
    /// The group members' names, empty outside a group.
    members: Vec<String>,
    /// The attachments the prompt goes without.
    pub left_out: Vec<LeftOut>,
    pending: Vec<Pending>,
    inlining: Inlining,
    processing: Processing,
    /// Where each message of the processed request came from, once it is
    /// ready.
    origins: Option<Vec<Option<usize>>>,
    scripts: Scripts,
    context: Context,
}

impl Turn {
    /// `text` the model sent at `placement`, through the regex scripts that
    /// rewrite it before it is stored.
    pub fn received(&mut self, text: &str, placement: Placement) -> String {
        stored(
            &self.scripts,
            text,
            placement,
            &self.context,
            &mut self.variables,
        )
    }

    /// Makes the request ready to send: the media of the prompt's messages go
    /// with them, where the preset and the model allow it, and then the
    /// preset's post-processing runs, which may merge messages and so must
    /// come after the media find their messages.
    pub async fn ready(&mut self, shared: &Shared) {
        let pending = std::mem::take(&mut self.pending);
        media::attach(
            shared,
            pending,
            self.inlining,
            &mut self.request,
            &mut self.left_out,
        )
        .await;
        let names = PromptNames {
            char: &self.character,
            user: &self.context.user,
            group: &self.members,
        };
        let messages = std::mem::take(&mut self.request.messages);
        let Processed { messages, origins } = process(messages, self.processing, &names);
        self.request.messages = messages;
        self.origins = Some(origins);
    }

    /// The deepest breakpoint the request carries, as an index into
    /// [`Turn::prompt`]: the newest built message the cached prefix holds,
    /// which post-processing may have merged into fewer messages.
    pub fn deepest_breakpoint(&self) -> Option<usize> {
        let deepest =
            *crate::provider::openrouter::cache::breakpoints(&self.request.messages, &CACHING)
                .last()?;
        match &self.origins {
            Some(origins) => origins
                .get(..=deepest)?
                .iter()
                .rev()
                .flatten()
                .next()
                .copied(),
            None => Some(deepest),
        }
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
pub(super) async fn prepare(
    shared: &Shared,
    cast: &Cast,
    chat_id: &str,
    mut chat: Chat,
    user: Option<NewMessage>,
    kind: Kind,
    model: Option<String>,
) -> Result<Turn, Error> {
    let settings = shared.settings()?;
    let thinking = Thinking::read(&settings);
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
            reasoning_prefix: thinking.template.prefix.clone(),
            reasoning_suffix: thinking.template.suffix.clone(),
            reasoning_separator: thinking.template.separator.clone(),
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
    let mut prompted = plan.prompted(&chat);
    let books = books(shared, &settings, &character, &prompted)?;
    let recalled = recall(shared, &settings, card, chat_id, &prompted, &books).await;
    recalled.hide(&mut prompted);
    let persona = persona_of(&settings, &prompted);
    let context = context_of(&prompted, &mut variables);
    let mut header = header_of(&prompted);
    let lore = Lore {
        books: &books,
        forced: &recalled.entries,
        settings: &settings,
        card,
        character: &character,
        kind,
        preset: &preset,
    };
    let scanned = lore.activate(&context, &mut variables, &mut header);
    let timers = scanned.as_ref().and_then(|_| lore::timers(&header));
    let activated =
        scanned.map(|found| scripts.prompt_world_info(&found, &context, &mut variables));
    let continuing = matches!(plan, Plan::Continue(_));
    let rewritten = scripts.prompt_chat(&prompted, continuing, &context, &mut variables);
    let mut left_out = Vec::new();
    let rewritten = media::with_files(shared, &rewritten, &mut left_out);
    let reasoned = Reasoned {
        settings: &thinking,
        scripts: &scripts,
        context: &context,
        continuing,
    };
    let rewritten = history::add(&rewritten, &reasoned, &mut variables);
    let continued = match plan {
        Plan::Continue(index) => prompted.message(index),
        _ => None,
    };
    let earlier = continued.as_ref().and_then(Reasoning::of);
    let open = earlier.is_some() && continued.is_some_and(|message| message.text().is_empty());
    let split = match (thinking.auto_parse, open) {
        (false, _) => None,
        (true, false) => Split::new(&thinking.template),
        (true, true) => Split::thinking(&thinking.template),
    };
    let note = Note::read(prompted.header().and_then(Header::metadata), &settings);
    let chara_note = CharaNote::read(&settings, card);
    let depth_prompt = &character.extensions.depth_prompt;
    let member_depth_prompts = party
        .as_ref()
        .map(|party| party.depth_prompts(&context, &mut variables))
        .unwrap_or_default();
    let mut injections = Sources {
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
    recalled.raise(&mut injections);
    let builder = builder_settings(&preset, &settings);
    let built = build(Build {
        preset: &preset,
        chat: &rewritten,
        persona_at: persona
            .as_ref()
            .map_or(Position::Nowhere, |found| found.position),
        world_info: activated.as_ref(),
        injections: &injections,
        settings: &builder,
        kind: if continuing {
            Generation::Continue
        } else {
            Generation::Normal
        },
        group: names.as_deref(),
        context: &context,
        variables,
        counter: &COUNTER,
    });
    let prompt = built.messages;
    let pending = media::pending(&prompt, &prompted);
    let request = Request {
        caching: CACHING,
        ..request(&Outgoing {
            model: &model,
            messages: &prompt,
            preset: &preset,
            settings: &builder,
            counter: &COUNTER,
        })
    };
    Ok(Turn {
        members: names.unwrap_or_default(),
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
        split,
        earlier,
        left_out,
        pending,
        inlining: Inlining::of(&fields),
        processing: builder.processing,
        origins: None,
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
