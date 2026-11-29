//! A group's replies: the members the group's strategy picks answer one after
//! the other in one stream, and auto mode keeps the rounds going until the
//! reply is stopped, as SillyTavern's `generateGroupWrapper` and
//! `groupChatAutoModeWorker` do
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/group-chats.js#L945>).

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::run::Reply;
use super::turn::{self, Cast, Ensemble, Home};
use super::{Asked, Ended, Kind, Prompt, Slot, event, opened, save_user};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::{CHAT, now};
use crate::api::state::Shared;
use crate::format::chat::{Chat, NewMessage};
use crate::prompt::build::group::speakers::{self, Ask, Dice, Member, Said};
use crate::provider::error::ProviderError;
use crate::provider::key::Key;
use crate::provider::openrouter::client::KEY_VAR;
use crate::store::chats::{Groups, Revision};

const GROUP: &str = "The group's id.";

/// The `extra.type` of a message no member spoke.
const NARRATOR: &str = "narrator";

/// A round of replies to ask a group for.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = reply::GroupAsked)]
pub struct GroupAsked {
    #[serde(flatten)]
    pub asked: Asked,
    /// The member who answers, by card file, over the group's own choice.
    #[serde(default)]
    pub member: Option<String>,
    /// Keeps asking for rounds, the group's `auto_mode_delay` seconds apart,
    /// until the reply is stopped or its reader goes away.
    #[serde(default)]
    pub auto: bool,
}

/// The `speaker` event: the member whose reply the next events carry.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Speaker)]
pub struct Speaker {
    /// The member's card file.
    pub member: String,
    pub name: String,
}

/// The `round` event: every member the round picked has answered.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Round)]
pub struct Round {
    pub revision: String,
    /// The members who answered, by card file, in order.
    pub members: Vec<String>,
}

/// The prompt one member of a group would be asked with.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::GroupPrompt)]
pub struct GroupPrompt {
    /// The member, by card file.
    pub member: String,
    #[serde(flatten)]
    pub prompt: Prompt,
}

/// The key a group chat's reply is held under. A card's file name cannot open
/// with a slash, so no card's chat shares it.
fn key_of(chat: &str) -> String {
    format!("/group chats/{chat}")
}

/// The group, with its members' cards, once it is known to hold `chat`.
fn ensemble(shared: &Shared, id: &str, chat: &str) -> Result<Ensemble, Error> {
    let group = Groups::new(shared.data().clone()).get(id)?;
    if !group.chats().contains(&chat) {
        return Err(Error::new(Code::NotFound, "the group has no such chat"));
    }
    Ok(Ensemble::read(shared, group))
}

/// The members `ensemble`'s strategy picks to answer `chat`.
fn picked(ensemble: &Ensemble, chat: &Chat, choice: Choice<'_>) -> Vec<String> {
    let members: Vec<Member<'_>> = ensemble
        .cards
        .iter()
        .map(|(avatar, card)| Member {
            avatar,
            name: &card.name,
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
        },
        forced: choice.member,
    };
    speakers::pick(&ask, &mut Dice::new(turn::random()))
}

/// What one round's choice of members reads besides the group and the chat.
#[derive(Clone, Copy)]
struct Choice<'a> {
    kind: Kind,
    input: &'a str,
    auto: bool,
    member: Option<&'a str>,
}

/// The chat a round reads and the kind of turn it takes: a regenerate reads
/// the chat without its last round and answers it afresh, as
/// `regenerateGroup` does.
fn round_view(mut held: Chat, kind: Kind) -> (Chat, Kind) {
    if !matches!(kind, Kind::Regenerate) {
        return (held, kind);
    }
    for index in last_round(&held) {
        let _gone = held.delete(index);
    }
    (held, Kind::Send)
}

/// The first member the round picks, or the one `asked` names, and the turn
/// they would answer with. `None` when no member would answer.
fn first_turn(
    shared: &Shared,
    ensemble: &Ensemble,
    chat: &str,
    held: Chat,
    sent: Option<NewMessage>,
    asked: &GroupAsked,
) -> Result<Option<(String, turn::Turn)>, Error> {
    let (held, kind) = round_view(held, asked.asked.kind);
    let choice = Choice {
        kind,
        input: &asked.asked.text,
        auto: asked.auto,
        member: asked.member.as_deref(),
    };
    let Some(member) = picked(ensemble, &held, choice).into_iter().next() else {
        return Ok(None);
    };
    let cast = Cast {
        speaker: member.strip_suffix(".png").unwrap_or(&member).to_owned(),
        ensemble: Some(ensemble.clone()),
    };
    let turn = turn::prepare(
        shared,
        &cast,
        chat,
        held,
        sent,
        kind,
        asked.asked.model.clone(),
    )?;
    Ok(Some((member, turn)))
}

/// `regenerateGroup`: the messages of the chat's last round come off its end,
/// back to the user's last message, before a new round answers.
fn drop_last_round(shared: &Shared, chat: &str, revision: Revision) -> Result<Revision, Error> {
    let opened = shared.chats().open(Home::Group.folder(), chat)?;
    let last = last_round(&opened.chat);
    if last.is_empty() {
        return Ok(revision);
    }
    let (_, saved) =
        shared
            .chats()
            .change(Home::Group.folder(), chat, &revision, now(), |chat| {
                for index in &last {
                    let _gone = chat.delete(*index);
                }
                Ok(())
            })?;
    Ok(saved)
}

/// The indexes of the messages that end the chat and share the last
/// message's `gen_id`, stopping at the user's or a hidden message, newest
/// first.
fn last_round(chat: &Chat) -> Vec<usize> {
    let round_of = |index: usize| {
        chat.message(index)
            .and_then(|message| message.extra()?.get("gen_id").cloned())
    };
    let wanted = chat.len().checked_sub(1).and_then(round_of);
    let mut found = Vec::new();
    for index in (0..chat.len()).rev() {
        let Some(message) = chat.message(index) else {
            break;
        };
        if message.speaker().is_user() || message.hidden() {
            break;
        }
        let own = round_of(index);
        if wanted.is_some() && own.is_some() && own != wanted {
            break;
        }
        found.push(index);
    }
    found
}

/// Where a group chat's replies go and what they are held to, for the whole
/// request.
struct Line {
    shared: Shared,
    chat: String,
    key: Key,
    stop: Arc<tokio::sync::Notify>,
    slot: String,
    out: mpsc::Sender<Event>,
}

impl Line {
    /// Asks for `turn`'s reply to the chat at `revision`, and answers how it
    /// ended. Each member's prompt is held under a slot of its own, so a
    /// cache break compares it with that member's last prompt.
    async fn answer(&self, turn: turn::Turn, revision: &Revision) -> super::Done {
        let slot = format!(
            "{}/{}",
            self.slot,
            turn.avatar.as_deref().unwrap_or_default()
        );
        Reply {
            shared: self.shared.clone(),
            home: Home::Group,
            chat: self.chat.clone(),
            revision: revision.clone(),
            turn,
            key: self.key.clone(),
            stop: Arc::clone(&self.stop),
            slot,
            out: self.out.clone(),
        }
        .run()
        .await
    }

    fn is_gone(&self) -> bool {
        self.out.is_closed()
    }
}

/// One reply request's rounds.
struct Rounds {
    line: Line,
    ensemble: Ensemble,
    chat: String,
    revision: Revision,
    /// The user's new message, which the first member's turn saves, or the
    /// round itself when no member answers.
    pending: Option<NewMessage>,
    choice: Owned,
    model: Option<String>,
}

/// [`Choice`], owned for the task that runs the rounds.
struct Owned {
    kind: Kind,
    input: String,
    auto: bool,
    member: Option<String>,
}

impl Rounds {
    async fn run(mut self, slot: Slot) {
        let delay = self
            .ensemble
            .group
            .fields()
            .get("auto_mode_delay")
            .and_then(Value::as_u64)
            .unwrap_or(5);
        loop {
            let stopped = self.round().await;
            if stopped || !self.choice.auto || self.line.is_gone() {
                break;
            }
            let paused = tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(delay)) => false,
                () = self.line.stop.notified() => true,
                () = self.line.out.closed() => true,
            };
            if paused {
                break;
            }
            self.choice.kind = Kind::Send;
            self.choice.input.clear();
            self.choice.member = None;
        }
        drop(slot);
    }

    /// One round: each member the choice picks answers, in order. Answers
    /// whether it was stopped or failed, which ends the rounds.
    async fn round(&mut self) -> bool {
        let chat = match self
            .line
            .shared
            .chats()
            .open(Home::Group.folder(), &self.chat)
        {
            Ok(opened) => opened.chat,
            Err(_) => return true,
        };
        let choice = Choice {
            kind: self.choice.kind,
            input: &self.choice.input,
            auto: self.choice.auto && self.choice.input.is_empty(),
            member: self.choice.member.as_deref(),
        };
        let members = picked(&self.ensemble, &chat, choice);
        if members.is_empty()
            && let Err(error) = self.save_pending(None)
        {
            let _gone = self.line.out.send(event("failed", &error)).await;
            return true;
        }
        let round_id = now().unix_millis();
        let mut answered = Vec::new();
        let kind = self.choice.kind;
        for member in members {
            let Some(stem) = member.strip_suffix(".png") else {
                continue;
            };
            let ended = self.answer(stem, &member, kind, round_id).await;
            answered.push(member);
            if ended {
                return true;
            }
        }
        let round = Round {
            revision: self.revision.to_string(),
            members: answered,
        };
        let _gone = self.line.out.send(event("round", &round)).await;
        false
    }

    /// One member's reply, announced with a `speaker` event once the user's
    /// message it answers is saved. Answers whether the rounds end with it.
    async fn answer(&mut self, stem: &str, member: &str, kind: Kind, round_id: i64) -> bool {
        let prepared = self
            .line
            .shared
            .chats()
            .open(Home::Group.folder(), &self.chat)
            .map_err(Error::from)
            .and_then(|opened| {
                let cast = Cast {
                    speaker: stem.to_owned(),
                    ensemble: Some(self.ensemble.clone()),
                };
                turn::prepare(
                    &self.line.shared,
                    &cast,
                    &self.chat,
                    opened.chat,
                    self.pending.clone(),
                    kind,
                    self.model.clone(),
                )
            });
        let mut turn = match prepared.and_then(|mut turn| {
            self.save_pending(turn.user.take())?;
            Ok(turn)
        }) {
            Ok(turn) => turn,
            Err(error) => {
                let _gone = self.line.out.send(event("failed", &error)).await;
                return true;
            }
        };
        turn.gen_id = Some(round_id);
        turn.ready(&self.line.shared).await;
        let speaker = Speaker {
            member: member.to_owned(),
            name: turn.character.clone(),
        };
        let _gone = self.line.out.send(event("speaker", &speaker)).await;
        let done = self.line.answer(turn, &self.revision).await;
        self.revision = Revision::new(done.revision.clone());
        matches!(done.finish, Ended::Stopped | Ended::Failed) || self.line.is_gone()
    }

    /// Saves `message`, else the user's message still pending, and moves the
    /// revision on past it.
    fn save_pending(&mut self, message: Option<NewMessage>) -> Result<(), Error> {
        let pending = self.pending.take();
        let message = message.or(pending);
        self.revision = save_user(
            &self.line.shared,
            &Home::Group,
            &self.chat,
            message,
            self.revision.clone(),
            &self.line.out,
        )?;
        Ok(())
    }
}

/// Asks the group's members for their replies and streams them.
///
/// The stream is `text/event-stream`. A `saved` event comes first when the
/// user's message went into the chat. Then, for each member the group's
/// strategy picks, a `speaker` event (`Speaker`) names the member, and
/// `text`, `reasoning` and `done` events follow as for a character's reply.
/// A `round` event (`Round`) ends each round. With `auto`, the next round
/// starts the group's `auto_mode_delay` seconds later, until the reply is
/// stopped or its reader goes away. A stop ends the round, and auto mode,
/// where it is; what arrived is saved.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/reply",
    operation_id = "groupReply",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = GroupAsked,
    responses(
        (status = OK, description = "The replies, as server-sent events.", content_type = "text/event-stream", body = String),
        (status = BAD_REQUEST, description = "No model or preset is chosen, or the chat has no message to swipe or continue.", body = Failure),
        (status = NOT_FOUND, description = "No such group or chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision, or a reply to it is under way.", body = Failure),
    ),
)]
async fn reply(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(asked): Json<GroupAsked>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, Error> {
    let key = key_of(&chat);
    let stop = shared
        .replies()
        .start(&key)
        .ok_or_else(|| Error::new(Code::Conflict, "a reply to this chat is under way"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key,
    };
    let (api_key, _) = shared
        .openrouter_key()?
        .ok_or_else(|| ProviderError::NoKey {
            var: KEY_VAR.to_owned(),
        })?;
    let ensemble = ensemble(&shared, &group, &chat)?;
    let (held, sent) = opened(&shared, &Home::Group, &chat, &asked.asked)?;
    let _checked = first_turn(&shared, &ensemble, &chat, held, sent.clone(), &asked)?;
    let (out, events) = mpsc::channel(64);
    let mut revision = Revision::new(asked.asked.revision.clone());
    let mut kind = asked.asked.kind;
    if matches!(kind, Kind::Regenerate) {
        revision = drop_last_round(&shared, &chat, revision)?;
        kind = Kind::Send;
    }
    let rounds = Rounds {
        line: Line {
            shared,
            chat: chat.clone(),
            key: api_key,
            stop,
            slot: slot.key().to_owned(),
            out,
        },
        ensemble,
        chat,
        revision,
        pending: sent,
        choice: Owned {
            kind,
            input: asked.asked.text,
            auto: asked.auto,
            member: asked.member,
        },
        model: asked.asked.model,
    };
    tokio::spawn(rounds.run(slot));
    let stream = futures_util::stream::unfold(events, |mut events| async move {
        events.recv().await.map(|event| (Ok(event), events))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// Stops the group's reply under way, the rest of its round, and auto mode.
#[utoipa::path(
    delete,
    path = "/groups/{group}/chats/{chat}/reply",
    operation_id = "stopGroupReply",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    responses(
        (status = NO_CONTENT, description = "The reply is stopping."),
        (status = NOT_FOUND, description = "No reply to this chat is under way.", body = Failure),
    ),
)]
async fn stop(
    State(shared): State<Shared>,
    Path((_group, chat)): Path<(String, String)>,
) -> Result<StatusCode, Error> {
    if shared.replies().stop(&key_of(&chat)) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::new(
            Code::NotFound,
            "no reply to this chat is under way",
        ))
    }
}

/// The prompt the first member the group would pick, or the member named,
/// would be asked with, without asking the model or changing the chat.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/reply/prompt",
    operation_id = "groupReplyPrompt",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = GroupAsked,
    responses(
        (status = OK, description = "The prompt.", body = GroupPrompt),
        (status = BAD_REQUEST, description = "No model or preset is chosen, no member would answer, or the chat has no message to swipe or continue.", body = Failure),
        (status = NOT_FOUND, description = "No such group or chat.", body = Failure),
        (status = CONFLICT, description = "The chat changed since that revision.", body = Failure),
    ),
)]
async fn prompt(
    State(shared): State<Shared>,
    Path((group, chat)): Path<(String, String)>,
    Json(asked): Json<GroupAsked>,
) -> Result<Rendered<GroupPrompt>, Error> {
    let ensemble = ensemble(&shared, &group, &chat)?;
    let (held, sent) = opened(&shared, &Home::Group, &chat, &asked.asked)?;
    let (member, mut turn) = first_turn(&shared, &ensemble, &chat, held, sent, &asked)?
        .ok_or_else(|| Error::new(Code::BadRequest, "no member of the group would answer"))?;
    turn.ready(&shared).await;
    Ok(Rendered(
        StatusCode::OK,
        GroupPrompt {
            member,
            prompt: Prompt::of(turn),
        },
    ))
}

/// The routes over a group chat's replies.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new()
        .routes(routes!(reply, stop))
        .routes(routes!(prompt))
}
