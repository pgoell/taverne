//! The tool calls of a reply: run, kept in the chat as SillyTavern keeps
//! them, and sent back so that the model can go on.
//!
//! SillyTavern builds the whole prompt again after each round. Taverne sends
//! the request it already sent with the calls and their results added, so the
//! prompt the provider cached stays the prefix of the next.

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use super::super::Streamed;
use super::super::run::{Arrived, Reply};
use super::plan::Plan;
use super::{COUNTER, Outgoing, random};
use crate::api::error::Error;
use crate::api::routes::chats::now;
use crate::prompt::build::chat_completion::message::{
    Message as PromptMessage, Role as PromptRole, Source as PromptSource,
};
use crate::prompt::build::chat_completion::request::processing::{Processed, PromptNames, process};
use crate::prompt::build::chat_completion::settings::Processing;
use crate::prompt::build::tools::stored::{self, Invocation};
use crate::provider::backend::{Message, Role};

/// How many rounds of tool calls one reply may make. The request after the
/// last round may call no tool, so the reply ends in text.
pub(in crate::api::routes::chats::reply) const ROUNDS: usize = 5;

/// The `tools` event: the calls of one round ran and went into the chat. A
/// group's regenerate that has said nothing yet still holds them back, and
/// they go in with its text.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Called)]
pub struct Called {
    /// The chat's revision now.
    pub revision: String,
    /// The index of the message that keeps the calls.
    pub index: usize,
    /// That message as the chat file holds it.
    #[schema(value_type = Object)]
    pub message: Value,
    /// The calls that failed. The model was sent each failure as the call's
    /// result.
    pub failed: Vec<Failed>,
}

/// A call that failed.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::Failed)]
pub struct Failed {
    /// The call's id.
    pub id: String,
    pub error: String,
}

impl Reply {
    /// Runs the calls that arrived in round `round`, saves what arrived and
    /// the calls into the chat, and makes the request ready to ask again.
    ///
    /// A tool a script registered runs a closure, which may write this very
    /// chat, so the revision the round is saved against is read again once
    /// the calls are through. The reply holds the chat's one reply slot, so
    /// nothing else writes it in between.
    ///
    /// Until a group's regenerate brings text, its rounds are held back from
    /// the file, so that a follow-up that fails or is stopped leaves the old
    /// round in place.
    pub(in crate::api::routes::chats::reply) async fn call_tools(
        &mut self,
        arrived: &Arrived,
        round: usize,
    ) -> Result<(), Error> {
        let mut invocations = Vec::new();
        let mut failed = Vec::new();
        for call in &arrived.calls {
            let ran = self.turn.tools.run(call, random()).await;
            if let Some(error) = ran.error {
                failed.push(Failed {
                    id: call.id.clone(),
                    error,
                });
            }
            invocations.push(ran.invocation);
        }
        let opened = self.shared.chats().open(self.home.folder(), &self.chat)?;
        self.revision = opened.revision;
        let extra = self.extra(arrived);
        let spoke = !arrived.text.is_empty() || !arrived.reasoning.is_empty();
        let plan = self.turn.plan.clone().unwrap_or(Plan::Append);
        let calls = stored::message(&invocations, now());
        let (index, message) = if self.keeps_old_round(&arrived.text) {
            if spoke {
                let said = self.message("", extra, true);
                self.turn.held_back.push(said);
            }
            self.turn.held_back.push(calls);
            let mut replaced = opened.chat;
            self.make_way(&plan, &mut replaced)?;
            let index = replaced.len() - 1;
            (index, replaced.lines()[index].clone())
        } else {
            let (kept, revision) = self.shared.chats().change(
                self.home.folder(),
                &self.chat,
                &self.revision,
                now(),
                |chat| {
                    if spoke {
                        self.apply(&plan, chat, &arrived.text, extra, true)?;
                    } else {
                        self.make_way(&plan, chat)?;
                    }
                    self.keep_state(chat);
                    let index = chat.append(calls);
                    Ok((index, chat.lines()[index].clone()))
                },
            )?;
            self.revision = revision;
            self.turn.plan = Some(Plan::Append);
            self.turn.held_back.clear();
            kept
        };
        let called = Called {
            revision: self.revision.to_string(),
            index,
            message,
            failed,
        };
        let _gone = self.out.send(Streamed::Tools(called).event());
        self.send_back(index, &arrived.text, &invocations, round < ROUNDS);
        Ok(())
    }

    /// The calls and their results, added to the request as
    /// `populateChatHistory` sends them. A post-processing mode that keeps no
    /// tool calls turns them into text.
    fn send_back(&mut self, index: usize, text: &str, invocations: &[Invocation], may_call: bool) {
        let Outgoing::Chat(chat) = &mut self.turn.outgoing else {
            return;
        };
        let model = &chat.request.model;
        let mut prompt_calls = PromptMessage::new(
            PromptRole::Assistant,
            text.to_owned(),
            PromptSource::ToolCalls(index),
            &COUNTER,
            model,
        );
        prompt_calls.calls = invocations.to_vec();
        let prompt_results = invocations.iter().map(|invocation| {
            let mut message = PromptMessage::new(
                PromptRole::Tool,
                invocation.sent_result().to_owned(),
                PromptSource::ToolResult(index),
                &COUNTER,
                model,
            );
            message.call_id = Some(invocation.id.clone());
            message
        });
        let prompt_added: Vec<PromptMessage> = std::iter::once(prompt_calls)
            .chain(prompt_results)
            .collect();

        let mut calls = Message::text(Role::Assistant, text);
        calls.tool_calls = invocations.iter().map(Invocation::call).collect();
        let results = invocations.iter().map(|invocation| {
            let mut message = Message::text(Role::Tool, invocation.sent_result());
            message.tool_call_id = Some(invocation.id.clone());
            message
        });
        let added: Vec<Message> = std::iter::once(calls).chain(results).collect();
        let Processed {
            messages: wire_added,
            origins: wire_origins,
        } = match self.turn.builder.processing {
            Processing::None
            | Processing::MergeTools
            | Processing::SemiTools
            | Processing::StrictTools => Processed {
                origins: (0..added.len()).map(Some).collect(),
                messages: added,
            },
            Processing::Merge | Processing::Semi | Processing::Strict | Processing::Single => {
                let names = PromptNames {
                    char: &self.turn.character,
                    user: &self.turn.context.user,
                    group: &[],
                };
                process(added, Processing::Merge, &names)
            }
        };
        chat.append_tool_round(prompt_added, wire_added, wire_origins, may_call);
    }
}
