//! The prompt a built turn would be sent, as the client sees it: each
//! message with its role, its tokens and what put it there.
//!
//! The dry run behind `/reply/prompt` and a group's own answer this, and
//! nothing else needs to know how a prompt's sources read.

use serde::Serialize;
use utoipa::ToSchema;

use super::{COUNTER, Outgoing, Turn};
use crate::api::routes::chats::reply::media::LeftOut;
use crate::prompt::build::chat_completion::message::{Message, Source};

/// The prompt a reply would be asked with, as the provider would get it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Prompt)]
pub struct Prompt {
    pub model: String,
    /// The prompt of a text completion turn, as one string. `messages` is
    /// empty then.
    pub text: Option<String>,
    /// The strings a text completion stops at.
    pub stops: Vec<String>,
    pub messages: Vec<Shown>,
    /// What the prompt costs against the preset's budget.
    pub tokens: usize,
    /// The prompt budget in tokens for this turn (context window minus reply length).
    pub max_context: usize,
    /// The preset prompt the budget ran out on, when it did. The prompt holds
    /// what fitted before it.
    pub exceeded: Option<String>,
    /// The attachments the prompt goes without, and why.
    pub left_out: Vec<LeftOut>,
    /// Index into `messages` of the deepest cache breakpoint, when caching marks
    /// the prompt.
    pub cached_until: Option<usize>,
    /// The lorebook entries activated for this prompt.
    pub lore: Vec<ShownLore>,
    /// Whether the world info token budget cut activation short.
    pub lore_over_budget: bool,
}

/// One lorebook entry that activated for the prompt.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::ShownLore)]
pub struct ShownLore {
    pub book: String,
    pub uid: i64,
    pub title: String,
    pub place: String,
    pub tokens: usize,
}

pub(in crate::api::routes::chats::reply) struct LoreHit {
    pub book: String,
    pub uid: i64,
    pub title: String,
    pub place: String,
    pub content: String,
}

/// One message of the prompt and what put it there.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Shown)]
pub struct Shown {
    /// `system`, `user` or `assistant`.
    pub role: String,
    /// The name a dialogue example carries, which the provider is not sent.
    pub name: Option<String>,
    pub content: String,
    pub source: Origin,
    pub tokens: usize,
}

/// What put a message in the prompt.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Origin)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Origin {
    /// A prompt or marker of the preset, by its identifier.
    Prompt {
        identifier: String,
    },
    NewChat,
    NewExampleChat,
    /// One message of a block of the card's dialogue examples.
    Example {
        block: usize,
        message: usize,
    },
    /// A message of the chat, by its index.
    ChatMessage {
        index: usize,
    },
    /// Texts injected `depth` messages from the end of the chat.
    AtDepth {
        depth: i64,
        parts: Vec<String>,
    },
    EmptyUserMessage,
    ContinueNudge,
    /// The message to continue, by its index, sent last.
    ContinuePrefill {
        index: usize,
    },
    AssistantPrefill,
    /// The instruction of a `quiet` reply.
    QuietPrompt,
    /// The tool calls the chat's message keeps, by its index.
    ToolCalls {
        index: usize,
    },
    /// The result of one of them.
    ToolResult {
        index: usize,
    },
}

impl Origin {
    pub(in crate::api::routes::chats::reply) fn of(source: &Source) -> Self {
        match source {
            Source::Prompt(identifier) => Self::Prompt {
                identifier: identifier.clone(),
            },
            Source::NewChat => Self::NewChat,
            Source::NewExampleChat => Self::NewExampleChat,
            Source::Example { block, message } => Self::Example {
                block: *block,
                message: *message,
            },
            Source::ChatMessage(index) => Self::ChatMessage { index: *index },
            Source::AtDepth { depth, parts } => Self::AtDepth {
                depth: *depth,
                parts: parts.clone(),
            },
            Source::EmptyUserMessage => Self::EmptyUserMessage,
            Source::ContinueNudge => Self::ContinueNudge,
            Source::ContinuePrefill(index) => Self::ContinuePrefill { index: *index },
            Source::AssistantPrefill => Self::AssistantPrefill,
            Source::QuietPrompt => Self::QuietPrompt,
            Source::ToolCalls(index) => Self::ToolCalls { index: *index },
            Source::ToolResult(index) => Self::ToolResult { index: *index },
        }
    }
}

impl Shown {
    fn of(message: &Message) -> Self {
        Self {
            role: message.role.as_str().to_owned(),
            name: message.name.clone(),
            content: message.text.clone(),
            source: Origin::of(&message.source),
            tokens: message.tokens,
        }
    }
}

impl Prompt {
    pub(in crate::api::routes::chats::reply) fn of(turn: Turn) -> Self {
        let cached_until = match &turn.outgoing {
            Outgoing::Chat(chat) => chat.deepest_breakpoint(),
            Outgoing::Text(_) => None,
        };
        let (text, stops) = turn.text_prompt();
        Self {
            tokens: turn.tokens(),
            max_context: turn
                .context
                .max_context
                .saturating_sub(turn.context.max_response),
            text,
            stops,
            model: turn.model().to_owned(),
            messages: turn.prompt().iter().map(Shown::of).collect(),
            exceeded: turn.exceeded,
            left_out: turn.left_out,
            cached_until,
            lore: turn
                .lore_hits
                .into_iter()
                .map(|hit| ShownLore {
                    tokens: COUNTER.count(&turn.context.model, &hit.content),
                    book: hit.book,
                    uid: hit.uid,
                    title: hit.title,
                    place: hit.place,
                })
                .collect(),
            lore_over_budget: turn.lore_over_budget,
        }
    }
}
