//! Who answers a group's round, and which messages a regenerate replaces, as
//! `generateGroupWrapper` and `regenerateGroup` decide
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L945>).

use serde_json::Value;

use super::GroupAsked;
use crate::api::error::{Code, Error};
use crate::api::routes::chats::reply::Kind;
use crate::api::routes::chats::reply::turn;
use crate::api::routes::chats::reply::turn::cast::{Cast, Ensemble};
use crate::api::routes::chats::reply::turn::plan::take_off;
use crate::api::state::Shared;
use crate::format::chat::{Chat, Message, NewMessage};
use crate::prompt::build::group::speakers::{self, Ask, Dice, Member, Said};

/// The `extra.type` of a message no member spoke.
const NARRATOR: &str = "narrator";

/// The members `ensemble`'s strategy picks to answer `chat`.
pub(super) fn picked(ensemble: &Ensemble, chat: &Chat, choice: Choice<'_>) -> Vec<String> {
    let members: Vec<Member<'_>> = ensemble
        .cards
        .iter()
        .map(|(avatar, card)| Member {
            avatar,
            name: card.chat_name(),
            talkativeness: card.extensions.talkativeness,
        })
        .collect();
    let said: Vec<Said<'_>> = chat
        .messages()
        .map(|message| Said {
            is_user: message.speaker().is_user(),
            is_system: message.hidden(),
            is_narrator: message
                .extra()
                .and_then(|extra| extra.get("type"))
                .and_then(Value::as_str)
                == Some(NARRATOR),
            name: message.speaker().name(),
            avatar: message.avatar(),
            text: message.text(),
        })
        .collect();
    let muted = ensemble.group.muted();
    let ask = Ask {
        activation: ensemble.group.activation(),
        members: &members,
        muted: &muted,
        allow_self_responses: ensemble.group.allows_self_responses(),
        chat: &said,
        input: choice.input,
        auto: choice.auto,
        turn: match choice.kind {
            Kind::Send | Kind::Regenerate => speakers::Turn::Normal,
            Kind::Swipe => speakers::Turn::Swipe,
            Kind::Continue => speakers::Turn::Continue,
            Kind::Impersonate => speakers::Turn::Impersonate,
            Kind::Quiet => speakers::Turn::Quiet,
        },
        forced: choice.member,
    };
    speakers::pick(&ask, &mut Dice::new(turn::random()))
}

/// The one member a quiet turn over `chat` is built for, by card file:
/// whoever `activateSwipe` with `allowSystem` picks, else the group's first
/// member, as `generateGroupWrapper` picks for a `quiet` type. `None` only
/// when no member's card is there.
pub(in crate::api::routes::chats::reply) fn quiet_speaker(
    ensemble: &Ensemble,
    chat: &Chat,
) -> Option<String> {
    let choice = Choice {
        kind: Kind::Quiet,
        input: "",
        auto: false,
        member: None,
    };
    picked(ensemble, chat, choice).into_iter().next()
}

/// What one round's choice of members reads besides the group and the chat.
#[derive(Clone, Copy)]
pub(super) struct Choice<'a> {
    pub(super) kind: Kind,
    pub(super) input: &'a str,
    pub(super) auto: bool,
    pub(super) member: Option<&'a str>,
}

/// The chat a round reads and the kind of turn it takes: a regenerate reads
/// the chat without its last round and answers it afresh, as
/// `regenerateGroup` does.
///
/// The lines of that round come back as well. They stay in the chat file until
/// the first answer is there to replace them.
fn round_view(mut held: Chat, kind: Kind) -> (Chat, Kind, Vec<Value>) {
    if !matches!(kind, Kind::Regenerate) {
        return (held, kind, Vec::new());
    }
    let replaced = last_round(&held);
    take_off(&mut held, &replaced);
    (held, Kind::Send, replaced)
}

/// The members the first round picks, in order, and the turn the first of
/// them answers with. The turn is built before the chat changes, so a request
/// that cannot be built fails there, and the round then sends that same turn.
pub(super) struct First {
    pub(super) members: Vec<String>,
    pub(super) turn: Option<turn::Turn>,
    /// The round a regenerate replaces, as the chat file's lines, newest
    /// first.
    pub(super) replaced: Vec<Value>,
}

/// The first round's [`First`], or the one member `asked` names.
pub(super) async fn first_turn(
    shared: &Shared,
    ensemble: &Ensemble,
    chat: &str,
    held: Chat,
    sent: Option<NewMessage>,
    asked: &GroupAsked,
) -> Result<First, Error> {
    if matches!(asked.asked.kind, Kind::Impersonate | Kind::Quiet) {
        return Err(Error::new(
            Code::BadRequest,
            "a group chat cannot impersonate or answer a quiet prompt yet",
        ));
    }
    let (held, kind, replaced) = round_view(held, asked.asked.kind);
    let choice = Choice {
        kind,
        input: &asked.asked.text,
        auto: asked.auto && asked.asked.text.is_empty(),
        member: asked.member.as_deref(),
    };
    let members = picked(ensemble, &held, choice);
    let Some(member) = members.first() else {
        return Ok(First {
            members,
            turn: None,
            replaced,
        });
    };
    let cast = Cast {
        speaker: member.strip_suffix(".png").unwrap_or(member).to_owned(),
        ensemble: Some(ensemble.clone()),
        home: None,
    };
    let turn = turn::prepare(
        shared,
        &cast,
        chat,
        held,
        sent,
        turn::Wanted {
            kind,
            instruction: &asked.asked.text,
            model: asked.asked.model.clone(),
            skip_wian: false,
            variables: None,
        },
    )
    .await?;
    Ok(First {
        members,
        turn: Some(turn),
        replaced,
    })
}

/// The messages that end the chat and share the last message's `gen_id`, as
/// the chat file's lines, newest first, stopping at the user's or a hidden
/// message. A last message with no `gen_id`, as a greeting is, is a round of
/// its own.
fn last_round(chat: &Chat) -> Vec<Value> {
    let round_of = |message: &Message<'_>| message.extra()?.get("gen_id").cloned();
    let wanted = chat
        .len()
        .checked_sub(1)
        .and_then(|last| round_of(&chat.message(last)?));
    let size = (0..chat.len())
        .rev()
        .map_while(|index| chat.message(index))
        .take_while(|message| {
            !message.speaker().is_user() && !message.hidden() && round_of(message) == wanted
        })
        .take(if wanted.is_some() { usize::MAX } else { 1 })
        .count();
    chat.lines().iter().rev().take(size).cloned().collect()
}
