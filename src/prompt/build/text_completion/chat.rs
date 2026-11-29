//! The chat as `Generate` writes it into a text completion prompt
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>):
//! the messages the prompt keeps, the injected ones spliced in, and each
//! written by `formatMessageHistoryItem`.

use serde_json::Value;

use crate::prompt::build::text_completion::build::{Builder, Source, with_original};
use crate::prompt::build::text_completion::history::Entry;
use crate::prompt::build::text_completion::options::Kind;
use crate::prompt::injection::prompts::{Message, Prompts, splice};
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::instruct::{self, Instruct, Turn};

/// A string `Generate` marks the end of a continued message with, so the
/// template's suffix after it can be cut off.
const FORMAT_TOKEN: &str = "\u{0}\u{fffc}\u{0}\u{fffd}";

impl Builder<'_, '_> {
    /// The chat as the prompt writes it, oldest first: the messages the prompt
    /// keeps, with the injected ones spliced in and the post-history
    /// instructions after the newest.
    pub(crate) fn chat(&mut self, prompts: &Prompts) -> Vec<Entry> {
        let mut kept = Vec::new();
        let mut messages = Vec::new();
        for (index, message) in self.inputs.chat.messages().enumerate() {
            if message.hidden() {
                continue;
            }
            let narrator = message
                .extra()
                .and_then(|bag| bag.get("type"))
                .and_then(Value::as_str)
                == Some("narrator");
            let speaker = message.speaker();
            let role = if narrator {
                instruct::Role::System
            } else if speaker.is_user() {
                instruct::Role::User
            } else {
                instruct::Role::Assistant
            };
            let name = match (speaker.name().is_empty(), role) {
                (true, instruct::Role::Assistant | instruct::Role::System) => {
                    self.context.char.clone()
                }
                _ => (*speaker.name()).to_owned(),
            };
            let text = if index == 0 {
                evaluate(message.text(), self.context, self.variables)
            } else {
                message.text().to_owned()
            };
            kept.push(Source::Chat(index));
            messages.push(Message {
                role,
                name,
                text,
                injected: false,
            });
        }
        let continuing = self.inputs.kind == Kind::Continue;
        let spliced = splice(prompts, &messages, self.context, self.variables, continuing);
        let mut sources = kept.into_iter();
        let mut items: Vec<(Source, Message)> = spliced
            .into_iter()
            .map(|message| {
                let source = if message.injected {
                    Source::Injected
                } else {
                    sources.next().unwrap_or(Source::Injected)
                };
                (source, message)
            })
            .collect();
        let post_history = self.post_history();
        if !post_history.is_empty() {
            let item = (
                Source::PostHistory,
                Message {
                    role: instruct::Role::User,
                    name: String::new(),
                    text: post_history,
                    injected: false,
                },
            );
            let at = if continuing {
                items.len().saturating_sub(1)
            } else {
                items.len()
            };
            items.insert(at, item);
        }
        let many_authors = self.many_authors();
        self.write(items, &many_authors)
    }

    /// `selected_group || forceAvatar` per message of the chat, by its index:
    /// whether the prompt shows who speaks, which is what makes a template
    /// that forces names name everyone but the persona.
    fn many_authors(&self) -> Vec<bool> {
        let group = self.inputs.group.is_some();
        self.inputs
            .chat
            .messages()
            .map(|message| group || message.forces_avatar())
            .collect()
    }

    /// The system prompt's post-history instructions, or the card's own when
    /// the options prefer them and it has some.
    pub(crate) fn post_history(&mut self) -> String {
        let Some(system_prompt) = &self.options.system_prompt else {
            return String::new();
        };
        let card_own = if self.options.prefer_character_jailbreak {
            self.replaced(&self.context.char_instruction.clone())
        } else {
            String::new()
        };
        if card_own.is_empty() {
            self.replaced(&system_prompt.post_history)
        } else {
            let original = with_original(self.context, &system_prompt.post_history);
            evaluate(&card_own, &original, self.variables)
        }
    }

    /// Every message written as the prompt writes it: `formatMessageHistoryItem`
    /// with the first message's and the persona's last message's sequences,
    /// and a continued message without what follows its text.
    pub(crate) fn write(
        &mut self,
        items: Vec<(Source, Message)>,
        many_authors: &[bool],
    ) -> Vec<Entry> {
        let instruct = self.options.instruct.clone();
        let kind = self.inputs.kind;
        let in_group = self.inputs.group.is_some();
        let last_user = items
            .iter()
            .rposition(|(_, message)| message.role == instruct::Role::User);
        let newest = items.len().checked_sub(1);
        let mut entries = Vec::with_capacity(items.len());
        for (at, (source, message)) in items.into_iter().enumerate() {
            let turn = match &instruct {
                Some(_) if Some(at) == last_user && kind != Kind::Impersonate => Turn::Last,
                Some(_) if at == 0 => Turn::First,
                _ => Turn::Middle,
            };
            let many = match source {
                Source::Chat(index) => many_authors.get(index).copied().unwrap_or(in_group),
                _ => in_group,
            };
            let mut text = self.line(instruct.as_ref(), &message, turn, many);
            if kind == Kind::Continue && Some(at) == newest {
                text = match &instruct {
                    Some(found) => {
                        let marked = Message {
                            text: format!(
                                "{}{FORMAT_TOKEN}",
                                message.text.replace(FORMAT_TOKEN, "")
                            ),
                            ..message.clone()
                        };
                        let written = self.line(Some(found), &marked, Turn::Last, many);
                        cut_after(&written, FORMAT_TOKEN, "")
                    }
                    None => cut_after(&text, "", &message.text),
                };
            }
            entries.push(Entry {
                source,
                text,
                is_user: message.role == instruct::Role::User,
                injected: message.injected,
            });
        }
        entries
    }

    pub(crate) fn line(
        &mut self,
        instruct: Option<&Instruct>,
        message: &Message,
        turn: Turn,
        many_authors: bool,
    ) -> String {
        match instruct {
            Some(found) => found.format(
                &message.line(turn, many_authors),
                self.context,
                self.variables,
            ),
            None if message.role == instruct::Role::System || message.name.is_empty() => {
                format!("{}\n", message.text)
            }
            None => format!("{}: {}\n", message.name, message.text),
        }
    }
}

/// `text` up to its last `mark`, or, with no mark, up to the end of the last
/// `kept` in it.
fn cut_after(text: &str, mark: &str, kept: &str) -> String {
    if !mark.is_empty()
        && let Some(at) = text.rfind(mark)
    {
        return text[..at].to_owned();
    }
    match text.rfind(kept) {
        Some(at) => text[..at + kept.len()].to_owned(),
        None => text.to_owned(),
    }
}
