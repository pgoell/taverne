//! What a reply is asked to be, what it does to the chat, and the chat its
//! prompt is built from.

use serde_json::Value;

use crate::api::error::{Code, Error};
use crate::api::routes::chats::reply::{Asked, Kind};
use crate::format::chat::Chat;
use crate::prompt::build::context::Kind as Generation;
use crate::prompt::macros::context::variables::Variables;
use crate::store::chats::ChatError;

/// What a reply is asked to be.
pub(in crate::api::routes::chats::reply) struct Wanted<'a> {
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

/// What a reply does to the chat once it has arrived.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::api::routes::chats::reply) enum Plan {
    /// A new message at the end.
    Append,
    /// The character's last message, at that index, makes way for a new one.
    Replace(usize),
    /// A group's last round, these lines of the chat file, newest first,
    /// makes way for a new message.
    ReplaceRound(Vec<Value>),
    /// A new swipe of the character's last message, at that index, shown.
    Swipe(usize),
    /// More text at the end of the last message, at that index.
    Continue(usize),
}

impl Plan {
    /// What `kind` does to `chat`, which already holds the user's new message
    /// when there is one. `None` leaves the chat as it was: the reply goes
    /// back to the client, for an impersonation and a quiet reply.
    pub(super) fn of(kind: Kind, chat: &Chat) -> Result<Option<Self>, Error> {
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
    pub(super) fn prompted(plan: Option<&Self>, chat: &Chat) -> Chat {
        let mut prompted = chat.clone();
        if let Some(Self::Replace(index) | Self::Swipe(index)) = plan {
            let _dropped = prompted.delete(*index);
        }
        prompted
    }

    /// Takes the messages the reply replaces off `chat`.
    pub(in crate::api::routes::chats::reply) fn make_way(
        &self,
        chat: &mut Chat,
    ) -> Result<(), ChatError> {
        match self {
            Self::Replace(index) if !chat.delete(*index) => Err(ChatError::NoMessage(*index)),
            Self::ReplaceRound(round) => {
                take_off(chat, round);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// Deletes the newest message of `chat` that equals each line of `round`. A
/// quick reply may have moved or edited messages since the round was read, so
/// no index is trusted to still name one of them.
pub(in crate::api::routes::chats::reply) fn take_off(chat: &mut Chat, round: &[Value]) {
    for line in round {
        if let Some(index) = chat.lines().iter().rposition(|held| held == line) {
            let _gone = chat.delete(index);
        }
    }
}

impl Kind {
    /// The builders' kind of turn, a quiet one answering `instruction`.
    pub(super) fn generation(self, instruction: &str) -> Generation<'_> {
        match self {
            Self::Send | Self::Regenerate | Self::Swipe => Generation::Normal,
            Self::Continue => Generation::Continue,
            Self::Impersonate => Generation::Impersonate,
            Self::Quiet => Generation::Quiet(instruction),
        }
    }
}
