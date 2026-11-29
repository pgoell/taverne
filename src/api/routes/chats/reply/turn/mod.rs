//! One turn's prompt, read from the data folder: the card, the persona, the
//! selected preset, the lorebooks and the author's note, run through world
//! info activation, the injection pass and the chat completion builder, in the
//! order SillyTavern's `Generate` in `public/script.js` runs them.

use std::sync::{Arc, LazyLock};

use serde_json::Value;

mod caching;
pub mod cast;
pub(super) mod preset;
/// The tool calls of a reply: run, kept in the chat, and sent back.
pub(super) mod tools;

use cast::{Cast, Ensemble};

use super::lore::recall::recall;
use super::lore::{self, Lore, books};
use super::media::{self, LeftOut, Pending};
use super::{Asked, Kind};
use crate::api::error::{Code, Error};
use crate::api::routes::chats::messages::filling::{
    Filled, Filling, Place, clock, fill_greeting, header_of, persona_of, user_name,
};
use crate::api::state::Shared;
use crate::format::chat::{Chat, Header, NewMessage};
use crate::prompt::build::chat_completion::message::Message;
use crate::prompt::build::chat_completion::request::processing::{Processed, PromptNames, process};
use crate::prompt::build::chat_completion::request::{Outgoing, request};
use crate::prompt::build::chat_completion::settings::Settings as Builder;
use crate::prompt::build::chat_completion::{Request as Build, build};
use crate::prompt::build::context::Inputs;
use crate::prompt::build::context::Kind as Generation;
use crate::prompt::build::group::party::Party;
use crate::prompt::build::reasoning::history::{self, Turn as Reasoned};
use crate::prompt::build::reasoning::split::Split;
use crate::prompt::build::reasoning::stored::Reasoning;
use crate::prompt::build::reasoning::template::Settings as Thinking;
use crate::prompt::build::text_completion::reply::{GroupTrimming, clean_group_turn};
use crate::prompt::build::tools::set::{Action, Tools};
use crate::prompt::injection::note::{CharaNote, Note};
use crate::prompt::injection::sources::Sources;
use crate::prompt::injection::summary::{Settings as Summaries, held};
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::regex::script::Placement;
use crate::prompt::regex::scripts::{self, At, Scripts, Stage};
use crate::prompt::tokens::TokenCounter;
use crate::provider::backend::Request;
use crate::script::tools::Actions;
use crate::store::characters::Characters;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::personas::Position;
use preset::{Inlining, builder_settings, model_of, preset_fields};

pub(super) static COUNTER: LazyLock<TokenCounter> = LazyLock::new(TokenCounter::new);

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
    /// when there is one. `None` leaves the chat as it was: the reply goes
    /// back to the client, for an impersonation and a quiet reply.
    fn of(kind: Kind, chat: &Chat) -> Result<Option<Self>, Error> {
        let last = chat.len().checked_sub(1);
        let character = last.filter(|&index| {
            chat.message(index)
                .is_some_and(|message| !message.speaker().is_user())
        });
        let plan = match kind {
            Kind::Send => Self::Append,
            Kind::Regenerate => character.map_or(Self::Append, Self::Replace),
            Kind::Swipe => character.map(Self::Swipe).ok_or_else(|| {
                Error::new(
                    Code::BadRequest,
                    "the chat ends on no message of the character's",
                )
            })?,
            Kind::Continue => last.map(Self::Continue).ok_or_else(|| {
                Error::new(Code::BadRequest, "the chat has no message to continue")
            })?,
            Kind::Impersonate | Kind::Quiet => return Ok(None),
        };
        Ok(Some(plan))
    }

    /// The chat the prompt is built from: without the message a reply
    /// replaces.
    fn prompted(plan: Option<&Self>, chat: &Chat) -> Chat {
        let mut prompted = chat.clone();
        if let Some(Self::Replace(index) | Self::Swipe(index)) = plan {
            let _dropped = prompted.delete(*index);
        }
        prompted
    }
}

/// A turn ready to send: the prompt, the request that carries it, and what
/// the build changed that the chat and the settings keep.
pub(super) struct Turn {
    /// `None` for a reply the chat does not keep.
    pub plan: Option<Plan>,
    /// The character's name, which a new message is sent under.
    pub character: String,
    /// Where the regex scripts take the reply as coming from.
    pub output: Placement,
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
    /// The two stores as the files held them when the turn was prepared.
    /// What the turn wrote is held against this when the round is saved, so
    /// that a name a tool's closure wrote in between is kept.
    pub variables_before: Variables,
    /// The world info timers the scan left, when a lorebook was in play.
    pub timers: Option<Value>,
    /// The chat's greeting as the build resolved it, which the chat keeps.
    pub greeting: Option<Filled>,
    /// The user's new message, through the regex scripts, to save before the
    /// model is asked.
    pub user: Option<NewMessage>,
    /// What splits marked reasoning out of the reply, when the settings ask.
    pub split: Option<Split>,
    /// The reasoning of the message a continuing turn adds to.
    pub earlier: Option<Reasoning>,
    /// The group members' names, empty outside a group.
    members: Vec<String>,
    /// What a group member's reply loses before it is saved.
    trimming: GroupTrimming,
    /// The attachments the prompt goes without.
    pub left_out: Vec<LeftOut>,
    /// The tools the model is told of, none when the preset offers none.
    pub tools: Tools,
    pending: Vec<Pending>,
    inlining: Inlining,
    pub builder: Builder,
    /// Where each message of the processed request came from, once it is
    /// ready.
    origins: Option<Vec<Option<usize>>>,
    scripts: Scripts,
    pub context: Context,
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
        let Processed { messages, origins } = process(messages, self.builder.processing, &names);
        self.request.messages = messages;
        self.origins = Some(origins);
    }

    /// The reply as the chat keeps it: a group member's without the lines
    /// that open as another member's turn or with the member's own name.
    pub fn kept(&self, reply: &str) -> String {
        if self.members.is_empty() {
            return reply.to_owned();
        }
        clean_group_turn(reply, &self.character, &self.members, self.trimming)
    }

    /// The deepest breakpoint the request carries, as an index into
    /// [`Turn::prompt`]: the newest built message the cached prefix holds,
    /// which post-processing may have merged into fewer messages.
    pub fn deepest_breakpoint(&self) -> Option<usize> {
        let deepest = *crate::provider::openrouter::cache::breakpoints(
            &self.request.messages,
            &self.request.caching,
        )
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

/// What a reply is asked to be.
pub(super) struct Wanted<'a> {
    pub kind: Kind,
    /// The instruction a quiet reply answers.
    pub instruction: &'a str,
    /// The model to ask, over the one the preset names.
    pub model: Option<String>,
    /// `skipWIAN` of `generateQuietPrompt`: no world info at a depth.
    pub skip_wian: bool,
    /// The variables the prompt's macros read and write, over the ones the
    /// chat file and the settings hold. A script run that generates hands its
    /// own in, so a `/setvar` it made is in the prompt it then builds.
    pub variables: Option<Variables>,
}

impl<'a> Wanted<'a> {
    pub fn of(asked: &'a Asked) -> Self {
        Self {
            kind: asked.kind,
            instruction: &asked.text,
            model: asked.model.clone(),
            skip_wian: false,
            variables: None,
        }
    }
}

/// Builds the prompt `wanted` asks for over `chat`, which `cast` answers,
/// as the files now hold everything but the chat.
pub(super) async fn prepare(
    shared: &Shared,
    cast: &Cast,
    chat_id: &str,
    mut chat: Chat,
    user: Option<NewMessage>,
    wanted: Wanted<'_>,
) -> Result<Turn, Error> {
    let kind = wanted.kind;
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
    let model = model_of(wanted.model, &settings, &fields)?;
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
    let before = Variables::new(
        chat.header().and_then(Header::variables),
        settings.variables(),
    );
    let mut variables = wanted.variables.unwrap_or_else(|| before.clone());
    let user = user.map(|mut message| {
        let context = context_of(&chat, &mut variables);
        let regexed = stored(
            &scripts,
            &message.text,
            Placement::UserInput,
            &context,
            &mut variables,
        );
        message.text = evaluate(&regexed, &context, &mut variables);
        let _index = chat.append(message.clone());
        message
    });
    let plan = Plan::of(kind, &chat)?;
    let mut prompted = Plan::prompted(plan.as_ref(), &chat);
    let home = cast.home();
    let place = match &cast.ensemble {
        Some(ensemble) => Place::Group(&ensemble.group),
        None => Place::Card(card),
    };
    let mut filling = Filling::of_message(
        &settings,
        &Characters::new(shared.data().clone()),
        place,
        &prompted,
        chat_id,
        0,
    );
    let greeting = fill_greeting(&mut prompted, |text| filling.fill(text));
    let books = books(shared, &settings, &character, &prompted)?;
    let recalled = recall(shared, &settings, &home, chat_id, &prompted, &books).await;
    recalled.hide(&mut prompted);
    let persona = persona_of(&settings, &prompted);
    let mut context = context_of(&prompted, &mut variables);
    context.summary = held(&chat).to_owned();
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
    let mut activated =
        scanned.map(|found| scripts.prompt_world_info(&found, &context, &mut variables));
    let continuing = matches!(plan, Some(Plan::Continue(_)));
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
        Some(Plan::Continue(index)) => prompted.message(index),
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
    let summary = Summaries::read(&settings).summary(&chat);
    if let Some(found) = activated.as_mut().filter(|_| wanted.skip_wian) {
        found.at_depth.clear();
    }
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
        summary: summary.as_ref(),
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
        kind: match kind {
            Kind::Send | Kind::Regenerate | Kind::Swipe => Generation::Normal,
            Kind::Continue => Generation::Continue,
            Kind::Impersonate => Generation::Impersonate,
            Kind::Quiet => Generation::Quiet(wanted.instruction),
        },
        group: names.as_deref(),
        context: &context,
        variables,
        counter: &COUNTER,
    });
    let prompt = built.messages;
    let pending = media::pending(&prompt, &prompted);
    let tools = if builder.function_calling {
        let scripted = cast
            .ensemble
            .is_none()
            .then(|| Arc::new(Actions::new(shared, card, chat_id)) as Arc<dyn Action>);
        Tools::read(&settings, scripted)
    } else {
        Tools::default()
    };
    let request = Request {
        caching: caching::read(&settings),
        tools: tools.offered(),
        may_call: matches!(plan, Some(Plan::Append | Plan::Replace(_))),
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
        trimming: GroupTrimming::read(&settings),
        plan,
        avatar: cast.ensemble.as_ref().map(|_| avatar.clone()),
        gen_id: None,
        character: character.name,
        output: if kind == Kind::Impersonate {
            Placement::UserInput
        } else {
            Placement::AiOutput
        },
        prompt,
        exceeded: built.exceeded,
        request,
        variables_before: before,
        variables: built.variables,
        timers,
        greeting,
        user,
        split,
        earlier,
        left_out,
        tools,
        pending,
        inlining: Inlining::of(&fields),
        builder,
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

/// A fresh seed for each turn, so every `{{random}}` and every roll of the
/// scan draws afresh.
pub(super) fn random() -> u64 {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    u64::from_le_bytes(bytes)
}
