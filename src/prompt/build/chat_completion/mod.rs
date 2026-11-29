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
//! Out of scope: tool calls, media, text completion and the
//! per-provider changes a request takes on its way out other than
//! OpenRouter's, which [`request`] makes.

mod collection;
mod examples;
mod history;
/// One message of the request, where it came from, and what it costs.
pub mod message;
/// The request OpenRouter receives for a built prompt.
pub mod request;
/// What shapes the request outside the preset's own prompts.
pub mod settings;

use super::context::Kind;
use collection::{BESIDE_MAIN, Beside, Collection, IMPERSONATE, resolved_fields};
use history::Speakers;
use message::{Budget, GROUP_NUDGE, Message, Role, Source, squash};
use settings::Settings;

use crate::format::chat::Chat;
use crate::prompt::injection::prompts::Prompts;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::tokens::TokenCounter;
use crate::prompt::world_info::activation::Activated;
use crate::store::presets::chat_completion::Preset;
use crate::store::settings::personas::Position;

/// The tokens `populateChatCompletion` holds back for the `<|start|>assistant`
/// the reply is primed with.
const PRIMING: usize = 3;

/// The markers and prompts `populateChatCompletion` adds before the control
/// prompts, in the order it adds them. The order only decides which prompt
/// runs out of budget first; where each message lands is the preset's to say.
const FIRST: [&str; 7] = [
    "worldInfoBefore",
    collection::MAIN,
    "worldInfoAfter",
    "charDescription",
    "charPersonality",
    "scenario",
    "personaDescription",
];

/// The prompts it adds after the control prompts and before the user's own.
const SYSTEM: [&str; 2] = ["nsfw", collection::JAILBREAK];

/// What a continue nudge reads the message to continue from.
const LAST_CHAT_MESSAGE: &str = "{{lastChatMessage}}";

/// The marker the chat's own messages go in at.
const CHAT_HISTORY: &str = "chatHistory";

/// The marker the card's dialogue examples go in at.
const DIALOGUE_EXAMPLES: &str = "dialogueExamples";

/// The prompt that asks the model for more about the character, which
/// `populateChatCompletion` adds after the user's own prompts.
const ENHANCE_DEFINITIONS: &str = "enhanceDefinitions";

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
    /// Which turn the prompt asks for.
    pub kind: Kind<'a>,
    /// The members' names in a group chat, `None` in a character's chat. An
    /// example line may open with any of them.
    pub group: Option<&'a [String]>,
    /// The macro context, with the card's fields as the card holds them.
    pub context: &'a Context,
    /// The variables the macros read and write, which come back out in
    /// [`Built::variables`] for the caller to save.
    pub variables: Variables,
    /// The token counter the budget is measured with. The tokenizer is the one
    /// [`Context::model`] names.
    pub counter: &'a TokenCounter,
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
    let mut tail = Vec::new();
    let exceeded = Filling {
        request: &request,
        fields: &fields,
        collection: &collection,
        slots: &mut slots,
        tail: &mut tail,
        budget: &mut budget,
        variables: &mut variables,
    }
    .run()
    .err();
    let mut messages: Vec<Message> = slots.into_iter().flatten().chain(tail).collect();
    let model = &request.context.model;
    if request.settings.squash_system_messages {
        messages = squash(messages, request.counter, model);
    }
    messages.retain(|message| !message.text.is_empty() || !message.calls.is_empty());
    if let Some(prefill) = assistant_prefill(&request, &fields, &mut variables) {
        messages.push(prefill);
    }
    Built {
        messages,
        variables,
        exceeded,
    }
}

/// The assistant prefill as the request's last message, which the reply then
/// starts from.
fn assistant_prefill(
    request: &Request<'_>,
    fields: &Context,
    variables: &mut Variables,
) -> Option<Message> {
    let text = evaluate(request.settings.prefill(request.kind)?, fields, variables);
    (!text.is_empty()).then(|| {
        Message::new(
            Role::Assistant,
            text,
            Source::AssistantPrefill,
            request.counter,
            &request.context.model,
        )
    })
}

/// The prompt as it is filled: one list of messages per prompt of the
/// collection, in its place, as `ChatCompletion` holds a `MessageCollection`
/// per prompt.
struct Filling<'a, 'r> {
    request: &'a Request<'r>,
    fields: &'a Context,
    collection: &'a Collection,
    slots: &'a mut Vec<Vec<Message>>,
    /// What goes after every prompt of the collection: the continue nudge,
    /// then the control prompts, as `ChatCompletion.add` pushes a collection
    /// with no place of its own.
    tail: &'a mut Vec<Message>,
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
        let mut control = self.control();
        self.budget.take(tokens(&control));
        for identifier in SYSTEM {
            self.add(identifier)?;
        }
        for identifier in self.collection.user_pass() {
            self.add(&identifier)?;
        }
        self.add(ENHANCE_DEFINITIONS)?;
        for identifier in BESIDE_MAIN {
            self.beside_main(identifier)?;
        }
        let model = self.request.context.model.clone();
        let speakers = Speakers {
            names: self.request.settings.names,
            user: &self.fields.user,
            in_group: self.request.group.is_some(),
        };
        let tools = self.request.settings.function_calling;
        let mut chat = history::of_chat(
            self.request.chat,
            &speakers,
            tools,
            self.request.counter,
            &model,
        );
        let newest = chat.last().and_then(|message| match message.source {
            Source::ChatMessage(index) => self.request.chat.message(index),
            _ => None,
        });
        let newest = newest.map(|message| message.text().trim().to_owned());
        if let Some(prefilled) = self.continue_prefill(&mut chat) {
            self.budget.take(prefilled.tokens);
            control.push(prefilled);
        }
        let messages = self.inject(chat);
        if self.request.settings.pin_examples {
            self.examples();
            self.chat_history(messages, newest);
        } else {
            self.chat_history(messages, newest);
            self.examples();
        }
        self.budget.give_back(tokens(&control));
        self.tail.extend(control);
        Ok(())
    }

    /// The control prompts, which go after everything else: the
    /// impersonation prompt on the persona's turn, and a quiet turn's
    /// instruction, last of all.
    fn control(&mut self) -> Vec<Message> {
        match self.request.kind {
            Kind::Impersonate => self.prompt_message(IMPERSONATE).into_iter().collect(),
            Kind::Quiet(instruction) => {
                let text = evaluate(instruction, self.fields, self.variables);
                if text.is_empty() {
                    return Vec::new();
                }
                vec![self.message(Role::System, text, Source::QuietPrompt)]
            }
            Kind::Normal | Kind::Continue => Vec::new(),
        }
    }

    /// A prompt of the collection as one message, wherever it then goes.
    fn prompt_message(&self, identifier: &str) -> Option<Message> {
        let entry = self.collection.at(self.collection.index(identifier)?);
        Some(self.message(
            entry.role,
            entry.text.clone(),
            Source::Prompt(identifier.to_owned()),
        ))
    }

    /// The message to continue, out of the chat and into the control prompts
    /// so that it goes last, when the settings prefill it. The character's
    /// message carries the assistant prefill in front.
    fn continue_prefill(&mut self, chat: &mut Vec<Message>) -> Option<Message> {
        let settings = self.request.settings;
        if self.request.kind != Kind::Continue || !settings.continue_prefill {
            return None;
        }
        let message = chat.pop()?;
        let prefill = if message.role == Role::Assistant {
            evaluate(&settings.assistant_prefill, self.fields, self.variables)
        } else {
            String::new()
        };
        Some(history::prefilled(
            message,
            &prefill,
            self.request.counter,
            &self.request.context.model,
        ))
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

    /// `injectToMain`: an extension prompt of [`BESIDE_MAIN`] above or below
    /// the main prompt, where its own place says. Nothing goes in when the
    /// request sends no main prompt, because the prompt has nothing to sit
    /// against.
    fn beside_main(&mut self, identifier: &str) -> Result<(), String> {
        let Some(note) = self.collection.index(identifier) else {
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
            Source::Prompt(identifier.to_owned()),
        );
        if !self.budget.affords(message.tokens) {
            return Err(identifier.to_owned());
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
    fn inject(&mut self, chat: Vec<Message>) -> Vec<Message> {
        let model = self.request.context.model.clone();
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
    /// messages as the budget still holds, then the group nudge. The line's
    /// and the nudge's own tokens are held back while the messages are
    /// weighed, so that a full history cannot crowd them out. A continue
    /// that does not prefill takes the message to continue out of the history
    /// and sends it after everything else, with the continue nudge.
    fn chat_history(&mut self, mut messages: Vec<Message>, newest: Option<String>) {
        let Some(at) = self.collection.index(CHAT_HISTORY) else {
            return;
        };
        let settings = self.request.settings;
        let opening = if self.request.group.is_some() {
            &settings.new_group_chat_prompt
        } else {
            &settings.new_chat_prompt
        };
        let line = evaluate(opening, self.fields, self.variables);
        let opening = self.message(Role::System, line, Source::NewChat);
        self.budget.take(opening.tokens);
        let nudge = (self.request.group.is_some() && self.request.kind != Kind::Impersonate)
            .then(|| self.prompt_message(GROUP_NUDGE))
            .flatten();
        self.budget
            .take(nudge.as_ref().map_or(0, |nudge| nudge.tokens));
        let continued = self.continue_nudge(&mut messages, newest);
        self.budget.take(tokens(&continued));
        let model = self.request.context.model.clone();
        let mut kept = history::fitting(
            &messages,
            &settings.send_if_empty,
            settings.history_step,
            self.budget,
            self.request.counter,
            &model,
        );
        self.budget.give_back(opening.tokens);
        if !opening.text.is_empty() {
            self.budget.take(opening.tokens);
            kept.insert(0, opening);
        }
        if let Some(nudge) = nudge {
            kept.push(nudge);
        }
        self.slots[at] = kept;
        self.tail.extend(continued);
    }

    /// The newest message of the chat itself, out of the history, and the
    /// continue nudge after it, when a continue does not prefill.
    fn continue_nudge(
        &mut self,
        messages: &mut Vec<Message>,
        newest: Option<String>,
    ) -> Vec<Message> {
        let settings = self.request.settings;
        let Some(newest) = newest else {
            return Vec::new();
        };
        if self.request.kind != Kind::Continue || settings.continue_prefill {
            return Vec::new();
        }
        let mut out = Vec::new();
        if let Some(at) = messages
            .iter()
            .rposition(|message| matches!(message.source, Source::ChatMessage(_)))
        {
            out.push(messages.remove(at));
        }
        let nudge = settings
            .continue_nudge_prompt
            .replace(LAST_CHAT_MESSAGE, &newest);
        let text = evaluate(&nudge, self.fields, self.variables);
        let text = evaluate(&text, self.fields, self.variables);
        out.push(self.message(Role::System, text, Source::ContinueNudge));
        out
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
        let kept = examples::fitting(
            self.fields,
            self.request.group,
            &opening,
            self.budget,
            self.request.counter,
            &self.request.context.model,
        );
        self.slots[at] = kept;
    }

    fn message(&self, role: Role, text: String, source: Source) -> Message {
        Message::new(role, text, source, self.request.counter, self.model())
    }

    fn model(&self) -> &str {
        &self.request.context.model
    }
}

fn tokens(messages: &[Message]) -> usize {
    messages.iter().map(|message| message.tokens).sum()
}
