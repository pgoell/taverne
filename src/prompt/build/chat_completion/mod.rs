//! The messages a chat completion request carries: the preset's prompts in
//! the order it puts them, its markers filled from the character, the persona
//! and the world info, the texts that pick their own depth spliced into the
//! history, the card's own prompts where the preset allows them, every macro
//! resolved, and the history cut from its oldest end to fit the context less
//! the reply.
//!
//! Follows `prepareOpenAIMessages` and the functions it calls in SillyTavern's
//! `public/scripts/openai.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/openai.js>):
//! `preparePromptsForChatCompletion`, `populateChatCompletion`,
//! `populationInjectionPrompts`, `populateChatHistory`,
//! `populateDialogueExamples` and the `Message`, `MessageCollection` and
//! `ChatCompletion` classes, with `public/scripts/PromptManager.js` for the
//! prompts and their order.
//!
//! Everything the build reads is a value, so it opens no file and asks no
//! clock. The character's fields and the persona's description come from the
//! macro [`Context`], which
//! [`build::context::Inputs`](crate::prompt::build::context::Inputs) fills
//! from the card: SillyTavern resolves them once per turn and every prompt
//! then reads the same text, so [`build`] resolves them once as well and
//! resolves each prompt's own macros where it goes in.
//!
//! A group chat changes four things, as `selected_group` does there: the chat
//! opens with the group's own line, the group nudge closes it, the speakers'
//! names go into the messages, and an example line may be any member's.
//!
//! Out of scope, as issue #24 has it: tool calls, media, text completion,
//! continuing a message, impersonation, the quiet prompt, the logit bias and
//! the per-provider changes a request takes on its way out.

mod collection;
mod examples;
mod history;
/// One message of the request, where it came from, and what it costs.
pub mod message;
/// Where a prompt stops starting with the one the turn before sent.
pub mod prefix;

use collection::{AUTHORS_NOTE_PROMPT, Beside, Collection, resolved_fields};
use message::{Budget, Message, Role, Source};

use crate::format::chat::Chat;
use crate::prompt::injection::prompts::Prompts;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::tokens::TokenCounter;
use crate::prompt::world_info::activation::Activated;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::personas::Position;

/// `[Start a new Chat]`, SillyTavern's `default_new_chat_prompt`.
const NEW_CHAT: &str = "[Start a new Chat]";

/// `[Example Chat]`, its `default_new_example_chat_prompt`.
const NEW_EXAMPLE_CHAT: &str = "[Example Chat]";

/// `[Start a new group chat. Group members: {{group}}]`, its
/// `default_new_group_chat_prompt`.
const NEW_GROUP_CHAT: &str = "[Start a new group chat. Group members: {{group}}]";

/// `[Write the next reply only as {{char}}.]`, its
/// `default_group_nudge_prompt`.
const GROUP_NUDGE: &str = "[Write the next reply only as {{char}}.]";

/// `{0}`, its `default_wi_format`.
const WI_FORMAT: &str = "{0}";

/// `{{personality}}`, its `default_personality_format`.
const PERSONALITY_FORMAT: &str = "{{personality}}";

/// `{{scenario}}`, its `default_scenario_format`.
const SCENARIO_FORMAT: &str = "{{scenario}}";

/// Ten messages are five turns, the start of the history moving once in that
/// many.
const HISTORY_STEP: usize = 10;

/// The tokens `populateChatCompletion` holds back for the `<|start|>assistant`
/// the reply is primed with.
const PRIMING: usize = 3;

/// The markers and prompts `populateChatCompletion` adds before the user's
/// own, in the order it adds them. The order only decides which prompt runs
/// out of budget first; where each message lands is the preset's to say.
const FIRST: [&str; 9] = [
    "worldInfoBefore",
    collection::MAIN,
    "worldInfoAfter",
    "charDescription",
    "charPersonality",
    "scenario",
    "personaDescription",
    "nsfw",
    collection::JAILBREAK,
];

/// The marker the chat's own messages go in at.
const CHAT_HISTORY: &str = "chatHistory";

/// The marker the card's dialogue examples go in at.
const DIALOGUE_EXAMPLES: &str = "dialogueExamples";

/// The prompt that asks the model for more about the character, which
/// `populateChatCompletion` adds after the user's own prompts.
const ENHANCE_DEFINITIONS: &str = "enhanceDefinitions";

/// The settings a chat completion prompt is shaped by, outside the preset's
/// own prompts: `oai_settings` of `public/scripts/openai.js` and the
/// `power_user` keys that reach this path. Every default but
/// [`Settings::history_step`] is SillyTavern's.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settings {
    /// `wi_format`: the world info entries in a wrapper, `{0}` standing for
    /// them.
    pub wi_format: String,
    /// `scenario_format`: what the scenario marker holds, which reads the
    /// scenario through its own macro.
    pub scenario_format: String,
    /// `personality_format`, the same for the personality.
    pub personality_format: String,
    /// `new_chat_prompt`: the line that opens the chat history.
    pub new_chat_prompt: String,
    /// `new_group_chat_prompt`: the line that opens a group chat's history.
    pub new_group_chat_prompt: String,
    /// `new_example_chat_prompt`: the line that opens one block of examples.
    pub new_example_chat_prompt: String,
    /// `group_nudge_prompt`: the line that closes a group chat's history and
    /// tells the model who speaks.
    pub group_nudge_prompt: String,
    /// `names_behavior`: whether a message carries its speaker's name.
    pub names: Names,
    /// `send_if_empty`: a message to send as the user when the character spoke
    /// last. Empty for none, which is the default.
    pub send_if_empty: String,
    /// `power_user.prefer_character_prompt`: whether the card's system prompt
    /// may replace the preset's main prompt.
    pub prefer_character_prompt: bool,
    /// `power_user.prefer_character_jailbreak`: whether the card's
    /// post-history instructions may replace the preset's.
    pub prefer_character_jailbreak: bool,
    /// `power_user.collapse_newlines`: whether a run of newlines in a card
    /// field becomes one.
    pub collapse_newlines: bool,
    /// `power_user.pin_examples`: whether the dialogue examples are weighed
    /// against the budget before the chat history rather than after it.
    pub pin_examples: bool,
    /// How many messages the history is cut by at a time when it does not fit
    /// whole, so that its start, and the cached prefix up to it, stays put for
    /// many turns. Taverne's own; 1 cuts as SillyTavern does. Where stepping
    /// would cut every message, the history is cut as SillyTavern cuts it.
    pub history_step: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            wi_format: WI_FORMAT.to_owned(),
            scenario_format: SCENARIO_FORMAT.to_owned(),
            personality_format: PERSONALITY_FORMAT.to_owned(),
            new_chat_prompt: NEW_CHAT.to_owned(),
            new_group_chat_prompt: NEW_GROUP_CHAT.to_owned(),
            new_example_chat_prompt: NEW_EXAMPLE_CHAT.to_owned(),
            group_nudge_prompt: GROUP_NUDGE.to_owned(),
            names: Names::Default,
            send_if_empty: String::new(),
            prefer_character_prompt: true,
            prefer_character_jailbreak: true,
            collapse_newlines: false,
            pin_examples: false,
            history_step: HISTORY_STEP,
        }
    }
}

/// `character_names_behavior` of `public/scripts/openai.js`: where a
/// message's speaker is named.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Names {
    /// `NONE`: nowhere.
    None,
    /// `DEFAULT`: in front of the text of a group member's message, and of a
    /// message that shows a picture of its own.
    #[default]
    Default,
    /// `COMPLETION`: in the message's `name`, which the request to OpenRouter
    /// leaves out, so nowhere here.
    Completion,
    /// `CONTENT`: in front of every message's text but a narrator's.
    Content,
}

impl Names {
    /// The setting the number `names_behavior` holds, `DEFAULT` for one
    /// SillyTavern does not know.
    #[must_use]
    pub fn of_number(number: i64) -> Self {
        match number {
            -1 => Self::None,
            1 => Self::Completion,
            2 => Self::Content,
            _ => Self::Default,
        }
    }
}

/// Everything one chat completion prompt is built from.
pub struct Request<'a> {
    /// The chat completion preset: its prompts, their order and the budget.
    pub preset: &'a Preset,
    /// The chat, as the file holds it. Its hidden messages are left out, as
    /// SillyTavern leaves them out.
    pub chat: &'a Chat,
    /// Where the persona's description goes,
    /// `power_user.persona_description_position`. Only
    /// [`Position::InPrompt`] fills the persona marker; the other places are
    /// the injection pass's, and reach the prompt through `injections`.
    pub persona_at: Position,
    /// The world info entries the chat activated, or `None` when no lorebook
    /// is in play. Only the ones above and below the character are read here;
    /// the ones at a depth arrive through `injections`.
    pub world_info: Option<&'a Activated>,
    /// The extension prompts the turn raised, which
    /// [`injection::sources::Sources::gather`](crate::prompt::injection::sources::Sources::gather)
    /// collects: the author's note, the character's depth prompt, the
    /// persona's description at a depth, and the world info entries at a
    /// depth.
    pub injections: &'a Prompts,
    pub settings: &'a Settings,
    /// The macro context, with the card's fields as the card holds them.
    pub context: &'a Context,
    /// The variables the macros read and write, which come back out in
    /// [`Built::variables`] for the caller to save.
    pub variables: Variables,
    /// The token counter the budget is measured with. The tokenizer is the one
    /// [`Context::model`] names.
    pub counter: &'a TokenCounter,
    /// The names of a group's members, in the group's order, or `None` for a
    /// chat with one character.
    pub group: Option<&'a [String]>,
}

/// A built prompt.
pub struct Built {
    /// The messages, in the order the request carries them.
    pub messages: Vec<Message>,
    /// The variables as the build left them, to save back into the chat and
    /// the settings.
    pub variables: Variables,
    /// The prompt the budget ran out on, when it did. SillyTavern stops there
    /// and sends what it has, so the messages are what fitted before it.
    pub exceeded: Option<String>,
}

/// Builds the prompt.
///
/// Every prompt the preset turns on goes in at its place in the order, markers
/// among them. The budget is the preset's context size less the room its reply
/// needs; when it runs out, the chat history loses its oldest messages first,
/// whole messages at a time, and a block of dialogue examples that no longer
/// fits is dropped with every block after it. A prompt that is not the history
/// or the examples is never cut: the budget running out on one of those ends
/// the build and names it in [`Built::exceeded`].
pub fn build(mut request: Request<'_>) -> Built {
    let mut variables = std::mem::take(&mut request.variables);
    let fields = resolved_fields(
        request.context,
        request.settings.collapse_newlines,
        &mut variables,
    );
    let collection = Collection::prepare(&request, &fields, &mut variables);
    let mut slots: Vec<Vec<Message>> = vec![Vec::new(); collection.len()];
    let mut budget = Budget::new(
        request.preset.openai_max_context,
        request.preset.openai_max_tokens,
    );
    let exceeded = Filling {
        request: &request,
        fields: &fields,
        collection: &collection,
        slots: &mut slots,
        budget: &mut budget,
        variables: &mut variables,
    }
    .run()
    .err();
    Built {
        messages: slots
            .into_iter()
            .flatten()
            .filter(|message| !message.text.is_empty())
            .collect(),
        variables,
        exceeded,
    }
}

/// The prompt as it is filled: one list of messages per prompt of the
/// collection, in its place, as `ChatCompletion` holds a `MessageCollection`
/// per prompt.
struct Filling<'a, 'r> {
    request: &'a Request<'r>,
    fields: &'a Context,
    collection: &'a Collection,
    slots: &'a mut Vec<Vec<Message>>,
    budget: &'a mut Budget,
    variables: &'a mut Variables,
}

impl Filling<'_, '_> {
    /// `populateChatCompletion`. The error is the identifier the budget ran
    /// out on, which is `TokenBudgetExceededError` there.
    fn run(&mut self) -> Result<(), String> {
        self.budget.take(PRIMING);
        for identifier in FIRST {
            self.add(identifier)?;
        }
        for identifier in self.collection.user_pass() {
            self.add(&identifier)?;
        }
        self.add(ENHANCE_DEFINITIONS)?;
        self.beside_main()?;
        let messages = self.history();
        if self.request.settings.pin_examples {
            self.examples();
            self.chat_history(&messages);
        } else {
            self.chat_history(&messages);
            self.examples();
        }
        Ok(())
    }

    /// `addToChatCompletion`: the prompt as one message at its own place. A
    /// prompt the request does not send, one the order list turns off, and one
    /// that goes in among the messages instead are all left out. The main
    /// prompt is added even when it is off, because the author's note is
    /// placed against it.
    fn add(&mut self, identifier: &str) -> Result<(), String> {
        let Some(at) = self.collection.index(identifier) else {
            return Ok(());
        };
        let entry = self.collection.at(at);
        if (entry.disabled && identifier != collection::MAIN) || entry.absolute {
            return Ok(());
        }
        let (role, text) = (entry.role, entry.text.clone());
        let message = self.message(role, text, Source::Prompt(identifier.to_owned()));
        if !self.budget.affords(message.tokens) {
            return Err(identifier.to_owned());
        }
        self.budget.take(message.tokens);
        self.slots[at] = vec![message];
        Ok(())
    }

    /// `injectToMain`: the author's note above or below the main prompt, where
    /// its own place says. Nothing goes in when the request sends no main
    /// prompt, because the note has nothing to sit against.
    fn beside_main(&mut self) -> Result<(), String> {
        let Some(note) = self.collection.index(AUTHORS_NOTE_PROMPT) else {
            return Ok(());
        };
        let entry = self.collection.at(note);
        let Some(beside) = entry.beside_main else {
            return Ok(());
        };
        let Some(main) = self.collection.index(collection::MAIN) else {
            return Ok(());
        };
        if self.slots[main].is_empty() {
            return Ok(());
        }
        let message = self.message(
            entry.role,
            entry.text.clone(),
            Source::Prompt(AUTHORS_NOTE_PROMPT.to_owned()),
        );
        if !self.budget.affords(message.tokens) {
            return Err(AUTHORS_NOTE_PROMPT.to_owned());
        }
        if message.text.is_empty() {
            return Ok(());
        }
        self.budget.take(message.tokens);
        match beside {
            Beside::Start => self.slots[main].insert(0, message),
            Beside::End => self.slots[main].push(message),
        }
        Ok(())
    }

    /// The chat with everything that picked a depth spliced in.
    fn history(&mut self) -> Vec<Message> {
        let model = self.request.context.model.clone();
        let speakers = history::Speakers {
            names: self.request.settings.names,
            group: self.request.group.is_some(),
            user: &self.request.context.user,
        };
        let chat = history::of_chat(self.request.chat, &speakers, self.request.counter, &model);
        history::inject(
            &self.collection.absolute(),
            self.request.injections,
            chat,
            self.fields,
            self.variables,
            self.request.counter,
            &model,
        )
    }

    /// `populateChatHistory`: the new-chat line, then as many of the newest
    /// messages as the budget still holds. The line's own tokens are held
    /// back while the messages are weighed, so that a full history cannot
    /// crowd it out.
    fn chat_history(&mut self, messages: &[Message]) {
        let Some(at) = self.collection.index(CHAT_HISTORY) else {
            return;
        };
        let settings = self.request.settings;
        let opening_line = if self.request.group.is_some() {
            &settings.new_group_chat_prompt
        } else {
            &settings.new_chat_prompt
        };
        let line = evaluate(opening_line, self.fields, self.variables);
        let opening = self.message(Role::System, line, Source::NewChat);
        self.budget.take(opening.tokens);
        let nudge = self.request.group.map(|_| {
            let line = evaluate(&settings.group_nudge_prompt, self.fields, self.variables);
            self.message(Role::System, line, Source::GroupNudge)
        });
        let nudge_tokens = nudge.as_ref().map_or(0, |found| found.tokens);
        self.budget.take(nudge_tokens);
        let model = self.request.context.model.clone();
        let mut kept = history::fitting(
            messages,
            &self.request.settings.send_if_empty,
            self.request.settings.history_step,
            self.budget,
            self.request.counter,
            &model,
        );
        self.budget.give_back(opening.tokens);
        if !opening.text.is_empty() {
            self.budget.take(opening.tokens);
            kept.insert(0, opening);
        }
        self.budget.give_back(nudge_tokens);
        if let Some(nudge) = nudge.filter(|found| !found.text.is_empty()) {
            self.budget.take(nudge.tokens);
            kept.push(nudge);
        }
        self.slots[at] = kept;
    }

    /// `populateDialogueExamples`: the card's examples, block by block, each
    /// behind its own opening line. A block the budget cannot hold whole is
    /// left out, and so is every block after it.
    fn examples(&mut self) {
        let Some(at) = self.collection.index(DIALOGUE_EXAMPLES) else {
            return;
        };
        let line = evaluate(
            &self.request.settings.new_example_chat_prompt,
            self.fields,
            self.variables,
        );
        let opening = self.message(Role::System, line, Source::NewExampleChat);
        let blocks = examples::blocks(
            &self.fields.mes_examples,
            &self.fields.user,
            &self.fields.char,
            self.request.group,
        );
        let mut kept = Vec::new();
        for (block, lines) in blocks.iter().enumerate() {
            let messages: Vec<Message> = lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    Message::named(
                        Role::System,
                        line.text.clone(),
                        line.name,
                        Source::Example {
                            block,
                            message: index,
                        },
                        self.request.counter,
                        self.model(),
                    )
                })
                .collect();
            let wanted =
                opening.tokens + messages.iter().map(|message| message.tokens).sum::<usize>();
            if !self.budget.affords(wanted) {
                break;
            }
            for message in std::iter::once(opening.clone()).chain(messages) {
                self.budget.take(message.tokens);
                if !message.text.is_empty() {
                    kept.push(message);
                }
            }
        }
        self.slots[at] = kept;
    }

    fn message(&self, role: Role, text: String, source: Source) -> Message {
        Message::new(role, text, source, self.request.counter, self.model())
    }

    fn model(&self) -> &str {
        &self.request.context.model
    }
}
