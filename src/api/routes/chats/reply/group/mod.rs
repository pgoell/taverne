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

pub(super) use pick::quiet_speaker;
use pick::{Choice, First, first_turn, picked};
use streamed::{GroupEvent, GroupStreamed};

use super::run::Reply;
use super::summary;
use super::turn;
use super::turn::cast::{Cast, Ensemble, Home};
use super::turn::plan::{Plan, take_off};
use super::{Asked, Ended, Kind, Prompt, Slot, opened, save_user};
use crate::api::error::{Code, Error, Failure, Json};
use crate::api::routes::characters::groups::{GROUP, holding};
use crate::api::routes::chats::answer::Rendered;
use crate::api::routes::chats::{CHAT, now};
use crate::api::state::Shared;
use crate::extensions::script::quick_replies::triggers;
use crate::format::chat::NewMessage;
use crate::provider::error::ProviderError;
use crate::store::chats::Revision;

mod pick;
mod streamed;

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
    /// until the reply is stopped, or its reader goes away and the round
    /// under way ends.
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
pub(super) fn key_of(chat: &str) -> String {
    format!("/group chats/{chat}")
}

/// The group, with its members' cards, once it is known to hold `chat`.
pub(super) fn ensemble(shared: &Shared, id: &str, chat: &str) -> Result<Ensemble, Error> {
    Ok(Ensemble::read(shared, holding(shared, id, chat)?))
}

/// Where a group chat's replies go and what they are held to, for the whole
/// request.
struct Line {
    shared: Shared,
    chat: String,
    stop: Arc<tokio::sync::Notify>,
    slot: String,
    out: mpsc::UnboundedSender<Event>,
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
            stop: Arc::clone(&self.stop),
            slot,
            aside: false,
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
    /// The first round's members and the turn already built for the first.
    first: Option<First>,
    /// The round a regenerate replaces, until an answer has replaced it.
    replaced: Vec<Value>,
    choice: Owned,
    model: Option<String>,
}

/// How one member's turn left the round.
struct Said {
    /// Whether the rounds end here, because the reply was stopped or failed.
    ended: bool,
    /// Whether the reply went into the chat, which is what calls for a new
    /// summary.
    kept: bool,
}

impl Said {
    /// A turn that ends the rounds and left the chat as it was.
    fn over() -> Self {
        Self {
            ended: true,
            kept: false,
        }
    }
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
            self.replaced.clear();
            self.choice.kind = Kind::Send;
            self.choice.input.clear();
            self.choice.member = None;
        }
        drop(slot);
    }

    /// One round: each member the choice picks answers, in order, and the
    /// chat's summary is made anew after them when one is due. Answers
    /// whether it was stopped or failed, which ends the rounds.
    async fn round(&mut self) -> bool {
        let (members, mut ready) = match self.first.take() {
            Some(first) => {
                self.replaced = first.replaced;
                (first.members, first.turn)
            }
            None => match self.members() {
                Some(members) => (members, None),
                None => return true,
            },
        };
        if members.is_empty()
            && let Err(error) = self.save_pending(None).await
        {
            let _gone = self.line.out.send(GroupEvent::Failed(error).event());
            return true;
        }
        let round_id = now().unix_millis();
        let mut answered = Vec::new();
        let mut spoke = false;
        let mut stopped = false;
        let kind = self.choice.kind;
        for member in members {
            let built = ready.take();
            let Some(stem) = member.strip_suffix(".png") else {
                continue;
            };
            let said = self.answer(stem, &member, kind, round_id, built).await;
            answered.push(member);
            spoke |= said.kept;
            if said.ended {
                stopped = true;
                break;
            }
        }
        if spoke {
            summary::after_round(
                &self.line.shared,
                &self.ensemble,
                &self.chat,
                self.model.as_deref(),
            );
        }
        if stopped {
            return true;
        }
        let round = Round {
            revision: self.revision.to_string(),
            members: answered,
        };
        let _gone = self.line.out.send(GroupEvent::Round(round).event());
        false
    }

    /// The members the choice picks over the chat as the file now holds it,
    /// or `None` when it cannot be read.
    fn members(&self) -> Option<Vec<String>> {
        let opened = self
            .line
            .shared
            .chats()
            .open(Home::Group.folder(), &self.chat)
            .ok()?;
        let choice = Choice {
            kind: self.choice.kind,
            input: &self.choice.input,
            auto: self.choice.auto && self.choice.input.is_empty(),
            member: self.choice.member.as_deref(),
        };
        Some(picked(&self.ensemble, &opened.chat, choice))
    }

    /// One member's reply, announced with a `speaker` event once the user's
    /// message it answers is saved, from the turn `ready` holds when one was
    /// built for it already.
    async fn answer(
        &mut self,
        stem: &str,
        member: &str,
        kind: Kind,
        round_id: i64,
        ready: Option<turn::Turn>,
    ) -> Said {
        let prepared = match ready {
            Some(turn) => Ok(turn),
            None => self.prepare_triggered(stem, kind).await,
        };
        let mut turn = match prepared {
            Ok(mut turn) => match self.save_pending(turn.user.take()).await {
                Ok(()) => turn,
                Err(error) => {
                    let _gone = self.line.out.send(GroupEvent::Failed(error).event());
                    return Said::over();
                }
            },
            Err(error) => {
                let _gone = self.line.out.send(GroupEvent::Failed(error).event());
                return Said::over();
            }
        };
        turn.gen_id = Some(round_id);
        if !self.replaced.is_empty() {
            turn.plan = Some(Plan::ReplaceRound(self.replaced.clone()));
        }
        turn.ready(&self.line.shared).await;
        let speaker = Speaker {
            member: member.to_owned(),
            name: turn.character.clone(),
        };
        let _gone = self.line.out.send(GroupEvent::Speaker(speaker).event());
        triggers::group_member_draft(&self.line.shared, &self.chat, &mut self.revision).await;
        triggers::world_info(
            &self.line.shared,
            None,
            &self.chat,
            &turn.automations,
            &mut self.revision,
        )
        .await;
        let done = self.line.answer(turn, &self.revision).await;
        self.revision = Revision::new(done.revision.clone());
        let kept = done.index.is_some();
        if kept {
            self.replaced.clear();
        }
        Said {
            ended: matches!(done.finish, Ended::Stopped | Ended::Failed),
            kept,
        }
    }

    /// `stem`'s turn after the before-generation quick replies, which run
    /// only once the turn is known to be one the settings can ask for.
    async fn prepare_triggered(&mut self, stem: &str, kind: Kind) -> Result<turn::Turn, Error> {
        let turn = self.prepare(stem, kind).await?;
        if turn.unasked(&self.line.shared).is_some() {
            return Ok(turn);
        }
        let checked = self.revision.clone();
        let shared = self.line.shared.clone();
        triggers::before_generation(&shared, None, &self.chat, &mut self.revision).await;
        if self.revision == checked {
            return Ok(turn);
        }
        self.prepare(stem, kind).await
    }

    async fn prepare(&self, stem: &str, kind: Kind) -> Result<turn::Turn, Error> {
        let mut opened = self
            .line
            .shared
            .chats()
            .open(Home::Group.folder(), &self.chat)?;
        take_off(&mut opened.chat, &self.replaced);
        let cast = Cast {
            speaker: stem.to_owned(),
            ensemble: Some(self.ensemble.clone()),
            home: None,
        };
        turn::prepare(
            &self.line.shared,
            &cast,
            &self.chat,
            opened.chat,
            self.pending.clone(),
            turn::Wanted {
                kind,
                instruction: "",
                model: self.model.clone(),
                skip_wian: false,
                variables: None,
            },
        )
        .await
    }

    /// Saves `message`, else the user's message still pending, and moves the
    /// revision on past it.
    async fn save_pending(&mut self, message: Option<NewMessage>) -> Result<(), Error> {
        let pending = self.pending.take();
        let message = message.or(pending);
        self.revision = save_user(
            &self.line.shared,
            &Home::Group,
            &self.chat,
            message,
            self.revision.clone(),
            &self.line.out,
        )
        .await?;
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
/// where it is; what arrived is saved. A reader that goes away ends no
/// round: its members all answer, and only no new round starts.
#[utoipa::path(
    post,
    path = "/groups/{group}/chats/{chat}/reply",
    operation_id = "groupReply",
    tag = "groups",
    params(("group" = String, Path, description = GROUP), ("chat" = String, Path, description = CHAT)),
    request_body = GroupAsked,
    responses(
        (status = OK, description = "The replies, as server-sent events.", content_type = "text/event-stream", body = GroupStreamed),
        (status = BAD_REQUEST, description = "No preset is selected, or the chat has no message to swipe or continue.", body = Failure),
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
        .map_err(|busy| busy.into_error("a reply to this chat is under way"))?;
    let slot = Slot {
        replies: Arc::clone(shared.replies()),
        key,
    };
    let ensemble = ensemble(&shared, &group, &chat)?;
    let mut revision = Revision::new(asked.asked.revision.clone());
    let (held, sent) = opened(&shared, &Home::Group, &chat, &asked.asked, &revision)?;
    let mut first = first_turn(&shared, &ensemble, &chat, held, sent.clone(), &asked).await?;
    let askable = match &first.turn {
        Some(turn) => turn.unasked(&shared).is_none(),
        None => false,
    };
    let checked = revision.clone();
    if askable {
        triggers::before_generation(&shared, None, &chat, &mut revision).await;
    }
    if revision != checked {
        let (held, sent) = opened(&shared, &Home::Group, &chat, &asked.asked, &revision)?;
        first = first_turn(&shared, &ensemble, &chat, held, sent, &asked).await?;
    }
    let (out, events) = mpsc::unbounded_channel();
    let mut kind = asked.asked.kind;
    if matches!(kind, Kind::Regenerate) {
        kind = Kind::Send;
    }
    let rounds = Rounds {
        line: Line {
            shared,
            chat: chat.clone(),
            stop,
            slot: slot.key().to_owned(),
            out,
        },
        ensemble,
        chat,
        revision,
        pending: sent,
        first: Some(first),
        replaced: Vec::new(),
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
    let (held, sent) = opened(
        &shared,
        &Home::Group,
        &chat,
        &asked.asked,
        &Revision::new(asked.asked.revision.clone()),
    )?;
    let first = first_turn(&shared, &ensemble, &chat, held, sent, &asked).await?;
    let (Some(member), Some(mut turn)) = (first.members.into_iter().next(), first.turn) else {
        return Err(Error::new(
            Code::BadRequest,
            "no member of the group would answer",
        ));
    };
    if !turn.names_a_model() {
        return Err(ProviderError::NoModel.into());
    }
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
