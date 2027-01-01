//! Where a finished reply lands: the chat file, the chat's own state and the
//! settings.
//!
//! What a reply leaves behind is more than its text. Which message or swipe
//! it becomes follows the turn's plan, its `extra` carries the reasoning, the
//! tokens and the model, and the build's variables and world info timers go
//! into the chat whether or not a message does. All of that is here, so the
//! streaming side has one call to make: [`Reply::save`].

use std::time::Instant;

use serde_json::{Map, Value};

use super::{Arrived, Reply, repair};
use crate::api::error::Error;
use crate::api::routes::chats::now;
use crate::api::routes::chats::reply::lore;
use crate::api::routes::chats::reply::turn::plan::Plan;
use crate::api::routes::chats::reply::{CacheBreak, Done, Ended, Used};
use crate::format::chat::{Chat, NewMessage, Speaker};
use crate::prompt::build::reasoning::stored::Reasoning;
use crate::prompt::macros::context::variables::Store;
use crate::prompt::regex::script::Placement;
use crate::provider::backend::{Finish, Usage};
use crate::store::chats::ChatError;
use crate::store::settings::file::Settings;

impl Reply {
    /// Writes what arrived into the chat, with the variables and the world
    /// info timers the build left. A reply that brought neither text nor
    /// reasoning changes nothing, so a failed or stopped request loses nothing
    /// the chat held. A group's last round makes way for text alone.
    pub(super) fn save(&self, mut arrived: Arrived, cache_break: Option<CacheBreak>) -> Done {
        let ended = ended(&arrived);
        arrived.text = self.turn.kept(&arrived.text);
        let mut done = Done {
            revision: self.revision.to_string(),
            index: None,
            swipe: None,
            message: None,
            text: None,
            finish: ended,
            usage: arrived.usage.map(Used::of),
            cache_break,
            error: arrived.failure.take(),
            left_out: self.turn.left_out.clone(),
        };
        if (arrived.text.is_empty() && arrived.reasoning.is_empty())
            || self.keeps_old_round(&arrived.text)
        {
            return done;
        }
        let Some(plan) = self.turn.plan.clone() else {
            done.text = Some(arrived.text.trim().to_owned());
            if !self.aside {
                self.keep_aside(&mut done);
            }
            return done;
        };
        let extra = self.extra(&arrived);
        let complete = matches!(done.finish, Ended::Stop);
        let saved = self.shared.chats().change(
            self.home.folder(),
            &self.chat,
            &self.revision,
            now(),
            |chat| {
                self.keep_state(chat);
                let (index, swipe) = self.apply(&plan, chat, &arrived.text, extra, complete)?;
                Ok((index, swipe, chat.lines()[index].clone()))
            },
        );
        match saved {
            Ok(((index, swipe, message), revision)) => {
                done.revision = revision.to_string();
                done.index = Some(index);
                done.swipe = swipe;
                done.message = Some(message);
                if let Err(failed) = self.keep_global() {
                    done.error.get_or_insert(failed);
                }
            }
            Err(failed) => done.error = Some(Error::from(failed)),
        }
        done
    }

    /// What an impersonation or a quiet reply changed besides the chat's
    /// messages, which it leaves alone: the variables and the world info
    /// timers, kept as SillyTavern keeps them for every generation.
    fn keep_aside(&self, done: &mut Done) {
        let held = match self.shared.chats().open(self.home.folder(), &self.chat) {
            Ok(opened) => opened.chat,
            Err(failed) => {
                done.error = Some(Error::from(failed));
                return;
            }
        };
        let mut kept = held.clone();
        self.keep_state(&mut kept);
        if kept.header() != held.header() || kept.lines() != held.lines() {
            let saved = self.shared.chats().change(
                self.home.folder(),
                &self.chat,
                &self.revision,
                now(),
                |chat| {
                    self.keep_state(chat);
                    Ok(())
                },
            );
            match saved {
                Ok(((), revision)) => done.revision = revision.to_string(),
                Err(failed) => done.error = Some(Error::from(failed)),
            }
        }
        if let Err(failed) = self.keep_global() {
            done.error.get_or_insert(failed);
        }
    }

    /// Repairs malformed LLM markup on saved AI replies while leaving user
    /// impersonations and non-chat (quiet) outputs untouched.
    fn repair(&self, text: &str, complete: bool) -> String {
        if self.turn.output == Placement::AiOutput && self.turn.plan.is_some() {
            repair::repair_reply(text, complete)
        } else {
            text.to_owned()
        }
    }

    /// Whether a group's last round stays, because `text` has nothing to
    /// replace it with.
    pub(in crate::api::routes::chats::reply) fn keeps_old_round(&self, text: &str) -> bool {
        matches!(self.turn.plan, Some(Plan::ReplaceRound(_)))
            && self.turn.kept(text).trim().is_empty()
    }

    /// A new message of the character's.
    pub(in crate::api::routes::chats::reply) fn message(
        &self,
        text: &str,
        extra: Map<String, Value>,
        complete: bool,
    ) -> NewMessage {
        let mut message = NewMessage::new(
            Speaker::Character(self.turn.character.clone()),
            self.repair(text.trim(), complete),
            now(),
        );
        message.extra = extra;
        message.avatar.clone_from(&self.turn.avatar);
        message
    }

    /// Takes what the reply replaces off `chat` and puts in the tool rounds
    /// held back until now.
    pub(in crate::api::routes::chats::reply) fn make_way(
        &self,
        plan: &Plan,
        chat: &mut Chat,
    ) -> Result<(), ChatError> {
        plan.make_way(chat)?;
        for message in &self.turn.held_back {
            chat.append(message.clone());
        }
        Ok(())
    }

    /// Puts the reply where the plan says.
    pub(in crate::api::routes::chats::reply) fn apply(
        &self,
        plan: &Plan,
        chat: &mut Chat,
        text: &str,
        extra: Map<String, Value>,
        complete: bool,
    ) -> Result<(usize, Option<usize>), ChatError> {
        self.make_way(plan, chat)?;
        match *plan {
            Plan::Append | Plan::Replace(_) | Plan::ReplaceRound(_) => {
                Ok((chat.append(self.message(text, extra, complete)), None))
            }
            Plan::Swipe(index) => {
                let repaired = self.repair(text.trim(), complete);
                let swipe = chat
                    .add_swipe(index, &repaired, now())
                    .ok_or(ChatError::NoSwipe(index))?;
                if !chat.pick_swipe(index, swipe) || !chat.set_extra(index, extra) {
                    return Err(ChatError::NoSwipe(index));
                }
                Ok((index, Some(swipe)))
            }
            Plan::Continue(index) => {
                let before = chat
                    .message(index)
                    .ok_or(ChatError::NoMessage(index))?
                    .text()
                    .to_owned();
                let postfix = if before.is_empty() || before.ends_with(' ') {
                    ""
                } else {
                    self.turn.builder.continue_postfix.as_str()
                };
                let continued = self.repair(&format!("{before}{postfix}{text}"), complete);
                let extra = merge_continued_usage(chat.lines().get(index), extra);
                if !chat.edit(index, &continued) || !chat.set_extra(index, extra) {
                    return Err(ChatError::NoMessage(index));
                }
                Ok((index, None))
            }
        }
    }

    /// The chat's own variables, the world info timers and the resolved
    /// greeting, as the build left them. A chat with no header has nowhere to
    /// keep the first two.
    ///
    /// Only the names the turn itself wrote are applied, so that a name a
    /// tool's closure set while the reply ran is kept rather than written over
    /// with the map the turn started from.
    pub(in crate::api::routes::chats::reply) fn keep_state(&self, chat: &mut Chat) {
        let held = chat
            .header()
            .and_then(|header| header.variables())
            .cloned()
            .unwrap_or_default();
        let wanted = self.turn.variables.applied(
            Store::Chat,
            self.turn.variables_before.chat(),
            held.clone(),
        );
        if held != wanted {
            let _kept = chat.set_variables(&wanted);
        }
        if let Some(greeting) = &self.turn.greeting {
            greeting.keep(chat);
        }
        if let Some(timers) = &self.turn.timers {
            let current = chat
                .header()
                .and_then(|header| header.metadata())
                .and_then(|metadata| metadata.get("timedWorldInfo"))
                .cloned();
            let merged =
                lore::merge_timers(self.turn.timers_before.as_ref(), timers, current.as_ref());
            if current.is_some() || has_timers(&merged) {
                let _kept = chat.set_metadata("timedWorldInfo", Some(merged));
            }
        }
    }

    /// The global variables, written back into the settings when the build
    /// changed them, again only in the names the turn itself wrote.
    fn keep_global(&self) -> Result<(), Error> {
        let held = self
            .shared
            .settings()?
            .variables()
            .cloned()
            .unwrap_or_default();
        let wanted = self.turn.variables.applied(
            Store::Global,
            self.turn.variables_before.global(),
            held.clone(),
        );
        if held == wanted {
            return Ok(());
        }
        Settings::change(self.shared.data(), |settings| {
            settings.set_variables(&wanted);
            Ok(())
        })
    }

    /// `extra` of the saved message: what SillyTavern writes, `api`, `model`,
    /// the reasoning keys and `token_count`, and the tokens the reply was
    /// billed for. A continued message's new reasoning follows what it held.
    pub(in crate::api::routes::chats::reply) fn extra(
        &self,
        arrived: &Arrived,
    ) -> Map<String, Value> {
        let mut extra = Map::new();
        extra.insert("api".to_owned(), self.turn.api().into());
        extra.insert("model".to_owned(), self.turn.model().into());
        if let Some(round) = self.turn.gen_id {
            extra.insert("gen_id".to_owned(), round.into());
        }
        if !arrived.reasoning.is_empty() {
            let earlier = self.turn.earlier.as_ref().map(|held| held.text.as_str());
            let reasoning = Reasoning {
                text: format!("{}{}", earlier.unwrap_or_default(), arrived.reasoning),
                duration: arrived.thought.map(|(began, ended)| {
                    let took = ended.unwrap_or_else(Instant::now) - began;
                    u64::try_from(took.as_millis()).unwrap_or(u64::MAX)
                }),
                kind: arrived.kind,
            };
            extra.extend(reasoning.to_extra());
        }
        if let Some(usage) = arrived.usage {
            extra.insert("token_count".to_owned(), usage.completion.into());
            if let Ok(used) = serde_json::to_value(Used::of(usage)) {
                extra.insert("usage".to_owned(), used);
            }
        }
        extra
    }
}

/// Accumulates previous token counts and USD cost onto a continued message so
/// continuing a reply keeps the full cost of all requests that built it.
fn merge_continued_usage(
    previous: Option<&Value>,
    mut extra: Map<String, Value>,
) -> Map<String, Value> {
    let Some(prior) = previous
        .and_then(|line| line.get("extra"))
        .and_then(Usage::from_extra)
    else {
        return extra;
    };
    let Some(current) = Usage::from_extra(&Value::Object(extra.clone())) else {
        return extra;
    };
    let combined = prior + current;
    extra.insert("token_count".to_owned(), combined.completion.into());
    if let Ok(used) = serde_json::to_value(Used::of(combined)) {
        extra.insert("usage".to_owned(), used);
    }
    extra
}

fn has_timers(timers: &Value) -> bool {
    ["sticky", "cooldown"].iter().any(|key| {
        timers
            .get(*key)
            .and_then(Value::as_object)
            .is_some_and(|entries| !entries.is_empty())
    })
}

fn ended(arrived: &Arrived) -> Ended {
    if arrived.failure.is_some() {
        return Ended::Failed;
    }
    if arrived.stopped {
        return Ended::Stopped;
    }
    match &arrived.finish {
        Some(Finish::Length) => Ended::Length,
        Some(Finish::Refused) => Ended::Refused,
        _ => Ended::Stop,
    }
}
