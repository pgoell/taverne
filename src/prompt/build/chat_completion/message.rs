//! One message of a chat completion request, where it came from, and the
//! budget it is weighed against.

use crate::prompt::build::tools::stored::Invocation;
use crate::prompt::tokens::TokenCounter;

/// `tokensPerMessage` of `/api/tokenizers/openai/count` in SillyTavern's
/// `src/endpoints/tokenizers.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/tokenizers.js>).
const PER_MESSAGE: usize = 3;

/// `tokensPerName` of the same endpoint.
const PER_NAME: usize = 1;

/// `tokensPadding` of the same endpoint, which it adds once per request. One
/// message is one request here, because `countTokensOpenAIAsync` in
/// `public/scripts/tokenizers.js` asks for each message on its own.
const PADDING: usize = 3;

/// What that same function takes off again for a count that is not `full`,
/// which every chat completion count is.
const DISCOUNT: usize = 2;

/// The group nudge's identifier, which squashing leaves apart.
pub(super) const GROUP_NUDGE: &str = "groupNudge";

/// Who a message is from, as the chat completion API names it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    System,
    User,
    Assistant,
    /// The result of a tool call.
    Tool,
}

impl Role {
    /// The role a preset's `role` names. A name SillyTavern knows none of
    /// reads as the system's, as `getPromptRole` answers for one.
    pub fn of_name(name: &str) -> Self {
        match name {
            "user" => Self::User,
            "assistant" => Self::Assistant,
            _ => Self::System,
        }
    }

    /// The name the request carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }

    /// The role an extension prompt's own number names, as `getPromptRole`
    /// answers it. A number SillyTavern knows no role for reads as the
    /// system's.
    pub fn of_injected(role: crate::store::settings::personas::Role) -> Self {
        use crate::store::settings::personas::Role as Injected;
        match role {
            Injected::User => Self::User,
            Injected::Assistant => Self::Assistant,
            _ => Self::System,
        }
    }

    /// The same role as an extension prompt's, which is
    /// `extension_prompt_roles` rather than a name.
    pub(super) fn injected(self) -> crate::store::settings::personas::Role {
        use crate::store::settings::personas::Role as Injected;
        match self {
            Self::System | Self::Tool => Injected::System,
            Self::User => Injected::User,
            Self::Assistant => Injected::Assistant,
        }
    }
}

/// What put a message in the prompt, so that a reader can be shown why the
/// prompt looks as it does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
    /// A prompt of the preset, by its identifier. A marker the builder filled
    /// from the character, the persona or the world info carries the marker's
    /// own identifier, as SillyTavern's prompt manager shows it.
    Prompt(String),
    /// `new_chat_prompt`, the line that opens the chat history.
    NewChat,
    /// `new_example_chat_prompt`, the line that opens one block of dialogue
    /// examples.
    NewExampleChat,
    /// One message of a block of the card's dialogue examples.
    Example {
        /// Which `<START>` block it came from, counted from zero.
        block: usize,
        /// Where in that block it stands.
        message: usize,
    },
    /// A message of the chat, by its index in the chat file.
    ChatMessage(usize),
    /// Texts injected `depth` messages from the end of the chat, joined into
    /// one message because they share a depth, a role and an injection order.
    AtDepth {
        depth: i64,
        /// What was joined, in that order: the identifier of each preset
        /// prompt, then the key of each extension prompt, which is the
        /// author's note, the character's depth prompt, the persona's
        /// description or a world info entry.
        parts: Vec<String>,
    },
    /// `send_if_empty`, the user message that follows a chat the character
    /// spoke last in.
    EmptyUserMessage,
    /// `continue_nudge_prompt`, which follows the message to continue.
    ContinueNudge,
    /// The message to continue, sent last so that the reply goes on from it,
    /// with the assistant prefill before it when the character spoke it.
    ContinuePrefill(usize),
    /// `assistant_prefill` or `assistant_impersonation`, which the reply is
    /// made to start with.
    AssistantPrefill,
    /// A quiet turn's instruction, the last message before any prefill.
    QuietPrompt,
    /// The tool calls a message of the chat keeps, by its index.
    ToolCalls(usize),
    /// The result of one of them.
    ToolResult(usize),
}

/// One message of the request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub role: Role,
    /// The `name` the request carries, which only a dialogue example has.
    pub name: Option<String>,
    pub text: String,
    pub source: Source,
    /// What it costs against the budget.
    pub tokens: usize,
    /// The tools an assistant message called, with their results until
    /// [`Message::expanded`] moves those into messages of their own.
    pub calls: Vec<Invocation>,
    /// The call a tool message answers.
    pub call_id: Option<String>,
}

impl Message {
    /// A message and its cost under `model`'s tokenizer.
    pub fn new(
        role: Role,
        text: String,
        source: Source,
        counter: &TokenCounter,
        model: &str,
    ) -> Self {
        Self {
            tokens: cost(role, &text, None, counter, model),
            role,
            name: None,
            text,
            source,
            calls: Vec::new(),
            call_id: None,
        }
    }

    /// The tool calls the chat message at `index` keeps, as one message that
    /// costs what the calls and their results will cost once
    /// [`Message::expanded`], so that the history keeps all or none of them.
    pub(super) fn invoked(
        calls: Vec<Invocation>,
        index: usize,
        counter: &TokenCounter,
        model: &str,
    ) -> Self {
        let mut message = Self::new(
            Role::Assistant,
            String::new(),
            Source::ToolCalls(index),
            counter,
            model,
        );
        message.tokens = calls_cost(&calls, counter, model)
            + calls
                .iter()
                .map(|call| cost(Role::Tool, &call.result, None, counter, model))
                .sum::<usize>();
        message.calls = calls;
        message
    }

    /// A message of tool calls as the request sends it: the calls, then each
    /// result in a tool message of its own. Any other message stays as it
    /// is.
    pub(super) fn expanded(self, counter: &TokenCounter, model: &str) -> Vec<Self> {
        let Source::ToolCalls(index) = self.source else {
            return vec![self];
        };
        let results = self.calls.iter().map(|call| {
            let text = call.sent_result().to_owned();
            let mut result = Self::new(Role::Tool, text, Source::ToolResult(index), counter, model);
            result.call_id = Some(call.id.clone());
            result
        });
        let results: Vec<Self> = results.collect();
        let tokens = calls_cost(&self.calls, counter, model);
        std::iter::once(Self { tokens, ..self })
            .chain(results)
            .collect()
    }

    /// A message that carries a `name`, which costs the name's own tokens even
    /// when the message has no text: `Message.setName` counts it afresh where
    /// `Message.createAsync` leaves an empty message at no cost.
    pub(super) fn named(
        role: Role,
        text: String,
        name: &str,
        source: Source,
        counter: &TokenCounter,
        model: &str,
    ) -> Self {
        Self {
            tokens: cost(role, &text, Some(name), counter, model),
            role,
            name: Some(name.to_owned()),
            text,
            source,
            calls: Vec::new(),
            call_id: None,
        }
    }
}

/// What the calls of an assistant message cost, counted as their JSON.
fn calls_cost(calls: &[Invocation], counter: &TokenCounter, model: &str) -> usize {
    let sent: Vec<_> = calls
        .iter()
        .map(|call| {
            serde_json::json!({
                "id": call.id,
                "type": "function",
                "function": {"name": call.name, "arguments": call.parameters},
            })
        })
        .collect();
    let json = serde_json::to_string(&sent).unwrap_or_default();
    cost(Role::Assistant, &json, None, counter, model)
}

/// What one message costs: the tokenizer's count of its role, its text and its
/// name, with the per-message, per-name and padding constants the endpoint
/// adds. A message with neither text nor name costs nothing, because
/// `Message.createAsync` counts nothing for one.
fn cost(role: Role, text: &str, name: Option<&str>, counter: &TokenCounter, model: &str) -> usize {
    if text.is_empty() && name.is_none() {
        return 0;
    }
    let named = name.map_or(0, |name| counter.count(model, name) + PER_NAME);
    PER_MESSAGE + counter.count(model, role.as_str()) + counter.count(model, text) + named + PADDING
        - DISCOUNT
}

/// `squashSystemMessages` of `ChatCompletion`: a run of system messages that
/// carry no name becomes one, joined by a newline. The lines that open the
/// chat history and an example block, and the group nudge, stay apart, and an
/// empty system message is dropped.
pub(super) fn squash(messages: Vec<Message>, counter: &TokenCounter, model: &str) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    let mut joining = false;
    let mut grown = false;
    for message in messages {
        if message.role == Role::System && message.text.is_empty() {
            continue;
        }
        let squashes = message.role == Role::System
            && message.name.is_none()
            && !matches!(message.source, Source::NewChat | Source::NewExampleChat)
            && !matches!(&message.source, Source::Prompt(id) if id == GROUP_NUDGE);
        match out.last_mut() {
            Some(last) if squashes && joining => {
                last.text.push('\n');
                last.text.push_str(&message.text);
                grown = true;
            }
            _ => {
                recount(&mut out, &mut grown, counter, model);
                joining = squashes;
                out.push(message);
            }
        }
    }
    recount(&mut out, &mut grown, counter, model);
    out
}

/// Counts the last message afresh once a run of system messages joined into
/// it has ended.
fn recount(out: &mut [Message], grown: &mut bool, counter: &TokenCounter, model: &str) {
    if std::mem::take(grown)
        && let Some(last) = out.last_mut()
    {
        last.tokens = cost(last.role, &last.text, None, counter, model);
    }
}

/// The tokens left for the prompt, as `ChatCompletion`'s `tokenBudget` holds
/// them: the context less the reply, less what is reserved as the prompt is
/// filled. It goes negative, because a reservation can outrun it.
pub(super) struct Budget {
    left: i64,
}

impl Budget {
    /// `setTokenBudget`: the context size less the room the reply needs.
    pub(super) fn new(context: i64, reply: i64) -> Self {
        Self {
            left: context - reply,
        }
    }

    /// Whether `tokens` more would still fit.
    pub(super) fn affords(&self, tokens: usize) -> bool {
        self.left - i64::try_from(tokens).unwrap_or(i64::MAX) >= 0
    }

    pub(super) fn take(&mut self, tokens: usize) {
        self.left -= i64::try_from(tokens).unwrap_or(i64::MAX);
    }

    pub(super) fn give_back(&mut self, tokens: usize) {
        self.left += i64::try_from(tokens).unwrap_or(i64::MAX);
    }
}
