//! The tool calls of a reply: run, kept in the chat as SillyTavern keeps
//! them, and sent back so that the model can go on.
//!
//! SillyTavern builds the whole prompt again after each round. Taverne sends
//! the request it already sent with the calls and their results added, so the
//! prompt the provider cached stays the prefix of the next.

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use super::super::event;
use super::super::run::{Arrived, Reply};
use super::{Plan, random};
use crate::api::error::Error;
use crate::api::routes::chats::now;
use crate::prompt::build::chat_completion::message::NO_CONTENT;
use crate::prompt::build::chat_completion::request::processing::{PromptNames, process};
use crate::prompt::build::chat_completion::settings::Processing;
use crate::prompt::build::tools::stored::{self, Invocation};
use crate::provider::backend::{Message, Role};
use crate::store::chats::ChatError;

/// How many rounds of tool calls one reply may make. The request after the
/// last round may call no tool, so the reply ends in text.
pub(in crate::api::routes::chats::reply) const ROUNDS: usize = 5;

/// The `tools` event: the calls of one round ran and went into the chat.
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
        let extra = self.extra(arrived);
        let ((index, message), revision) = self.shared.chats().change(
            self.home.folder(),
            &self.chat,
            &self.revision,
            now(),
            |chat| {
                if !arrived.text.is_empty() || !arrived.reasoning.is_empty() {
                    self.apply(chat, &arrived.text, extra)?;
                } else if let Plan::Replace(index) = self.turn.plan
                    && !chat.delete(index)
                {
                    return Err(ChatError::NoMessage(index));
                }
                self.keep_state(chat);
                let index = chat.append(stored::message(&invocations, now()));
                Ok((index, chat.lines()[index].clone()))
            },
        )?;
        self.revision = revision;
        self.turn.plan = Plan::Append;
        let called = Called {
            revision: self.revision.to_string(),
            index,
            message,
            failed,
        };
        let _gone = self.out.send(event("tools", &called)).await;
        self.send_back(&arrived.text, &invocations);
        if round >= ROUNDS {
            self.turn.request.may_call = false;
        }
        Ok(())
    }

    /// The calls and their results, added to the request as
    /// `populateChatHistory` sends them. A post-processing mode that keeps no
    /// tool calls turns them into text.
    fn send_back(&mut self, text: &str, invocations: &[Invocation]) {
        let mut calls = Message::text(Role::Assistant, text);
        calls.tool_calls = invocations.iter().map(Invocation::call).collect();
        let results = invocations.iter().map(|invocation| {
            let result = if invocation.result.is_empty() {
                NO_CONTENT
            } else {
                &invocation.result
            };
            let mut message = Message::text(Role::Tool, result);
            message.tool_call_id = Some(invocation.id.clone());
            message
        });
        let added: Vec<Message> = std::iter::once(calls).chain(results).collect();
        let added = match self.turn.processing {
            Processing::None
            | Processing::MergeTools
            | Processing::SemiTools
            | Processing::StrictTools => added,
            Processing::Merge | Processing::Semi | Processing::Strict | Processing::Single => {
                let names = PromptNames {
                    char: &self.turn.character,
                    user: &self.turn.context.user,
                    group: &[],
                };
                process(added, Processing::Merge, &names).messages
            }
        };
        self.turn.request.messages.extend(added);
    }
}
