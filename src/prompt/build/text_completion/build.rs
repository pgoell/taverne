//! The text completion prompt, as SillyTavern 1.19.0's `Generate` and its
//! `getCombinedPrompt` build it in `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>).
//!
//! The builder reads no files and calls no network: the caller hands it the
//! card, the chat, the world info the chat activated and a way to count
//! tokens. For a group chat it also hands over the members' names and depth
//! prompts, which is what SillyTavern's `selected_group` stands in for.

use serde_json::Value;

use crate::format::card::{Card, DepthPrompt};
use crate::format::chat::Chat;
use crate::prompt::build::context::Kind;
use crate::prompt::build::text_completion::examples;
use crate::prompt::build::text_completion::history::{self, Frame};
use crate::prompt::build::text_completion::options::{Examples, Options};
use crate::prompt::build::text_completion::reply;
use crate::prompt::injection::note::{CharaNote, Note};
use crate::prompt::injection::prompts::{Place, Prompts};
use crate::prompt::injection::sources::Sources;
use crate::prompt::injection::summary::Summary;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::context::handlebars::{Template, TemplateError};
use crate::prompt::template::context::preset::{self, Position};
use crate::prompt::template::context::story::{self, Story};
use crate::prompt::template::instruct::{self, Instruct, Line, Turn, replace_name};
use crate::prompt::world_info::activation::{Activated, Active};
use crate::store::settings::personas::{self, Persona};

/// `inject_ids.STORY_STRING`: the key a story string that goes into the chat
/// is raised under.
const STORY_STRING: &str = "__STORY_STRING__";

/// What one turn's prompt is built from.
pub struct Inputs<'a> {
    pub card: &'a Card,
    /// The persona the chat is written with.
    pub persona: Option<&'a Persona>,
    pub chat: &'a Chat,
    /// The world info entries the chat activated.
    pub world_info: Option<&'a Activated>,
    /// The chat's author's note.
    pub note: &'a Note,
    /// The character's own note, when the settings keep one.
    pub chara_note: Option<&'a CharaNote>,
    /// Every member's name in the group's order, SillyTavern's
    /// `getGroupNames`, when the chat is a group's. `None` for a one-on-one
    /// chat, which is what `selected_group` being unset stands for.
    pub group: Option<&'a [String]>,
    /// The depth prompts of the group's members, which replace the speaker's
    /// own. Empty when the group swaps cards or the chat is not a group's.
    pub member_depth_prompts: &'a [DepthPrompt],
    /// The chat's latest summary, in its template.
    pub summary: Option<&'a Summary>,
    pub kind: Kind<'a>,
}

/// Where a part of the prompt came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// The rendered story string, with instruct mode's prefix and suffix.
    StoryString,
    /// The example dialogue blocks that fit.
    Examples,
    /// The context template's chat start marker.
    ChatStart,
    /// The chat's message at this index.
    Chat(usize),
    /// A message the injection step put between the chat's: the author's
    /// note, the card's or a group member's depth prompt, the persona, world
    /// info at a depth, or a story string that goes into the chat.
    Injected,
    /// The system prompt's post-history instructions.
    PostHistory,
    /// The instruct template's user alignment message.
    Alignment,
    /// What opens the reply: the instruct template's reply sequence, or the
    /// speaker's name.
    ReplyPrefix,
    /// "Start reply with", when instruct mode is off.
    Bias,
}

/// One stretch of the prompt and where it came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Part {
    pub source: Source,
    pub text: String,
}

/// The prompt a text completion model takes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Prompt {
    /// The prompt itself.
    pub text: String,
    /// The strings the completion stops at.
    pub stops: Vec<String>,
    /// The prompt's parts in order. They join into [`Self::text`] unless the
    /// options collapse newlines, which runs over the joined text.
    pub parts: Vec<Part>,
}

/// Builds the prompt for `inputs`.
///
/// `context` is the turn's macro context and `variables` the stores its
/// macros read and write. `count` counts a text's tokens with the model's
/// tokenizer; the builder adds [`Options::token_padding`] where SillyTavern
/// does.
pub fn build(
    inputs: &Inputs<'_>,
    options: &Options,
    context: &Context,
    variables: &mut Variables,
    count: &dyn Fn(&str) -> usize,
) -> Result<Prompt, TemplateError> {
    let template = Template::parse(&options.context.story_string)?;
    let context = Context {
        instruct: options.instruct.clone(),
        system_prompt: options
            .system_prompt
            .as_ref()
            .map(|found| found.content.clone()),
        chat_start: options.context.chat_start.clone(),
        example_separator: options.context.example_separator.clone(),
        ..context.clone()
    };
    let mut turn = Builder {
        inputs,
        options,
        context: &context,
        variables,
    };
    Ok(turn.build(&template, count))
}

pub(crate) struct Builder<'a, 'v> {
    pub(crate) inputs: &'a Inputs<'a>,
    pub(crate) options: &'a Options,
    pub(crate) context: &'a Context,
    pub(crate) variables: &'v mut Variables,
}

impl Builder<'_, '_> {
    fn build(&mut self, template: &Template, count: &dyn Fn(&str) -> usize) -> Prompt {
        let instruct = self.options.instruct.as_ref();
        let kind = self.inputs.kind;
        let (bias, own_bias) = self.bias();
        let force_name = matches!(kind, Kind::Quiet(_))
            || (kind != Kind::Impersonate
                && ((!bias.is_empty() && !own_bias) || self.options.always_force_name2));

        let separator = self.heading();
        let block_heading = if instruct.is_some() {
            "<START>\n".to_owned()
        } else {
            separator.clone()
        };
        let mut blocks = examples::blocks(
            &self.replaced(&self.context.mes_examples.clone()),
            &block_heading,
        );
        if let Some(found) = self.inputs.world_info {
            for entry in &found.em_top {
                let parsed = examples::blocks(&self.replaced(&entry.content), &block_heading);
                blocks.splice(0..0, parsed);
            }
            for entry in &found.em_bottom {
                let parsed = examples::blocks(&self.replaced(&entry.content), &block_heading);
                blocks.extend(parsed);
            }
        }
        let raw = blocks.clone();
        if let Some(template) = instruct {
            blocks = examples::wrapped(
                &blocks,
                template,
                &separator,
                self.inputs.group,
                self.context,
                self.variables,
            );
        }

        let mut prompts = self.prompts();
        let system = self.system();
        let story = Story {
            system,
            wi_before: joined(self.inputs.world_info.map(|found| found.before.as_slice())),
            wi_after: joined(self.inputs.world_info.map(|found| found.after.as_slice())),
            anchor_before: prompts.text(Place::BeforePrompt, self.context, self.variables),
            anchor_after: prompts.text(Place::InPrompt, self.context, self.variables),
            persona: self.story_persona(),
            mes_examples: blocks.concat(),
            mes_examples_raw: raw.concat(),
        };
        let position = self.options.context.position;
        let newline =
            instruct.is_none_or(|found| found.wrap && found.story_string_suffix.is_empty());
        let story_context = self.story_context();
        let rendered = story.render(
            template,
            &story_context,
            self.variables,
            story::Ending::of(position, newline),
        );
        let mut combined = match instruct {
            Some(found) => self.instruct_story(found, &rendered),
            None => rendered,
        };
        if position == Position::InChat {
            prompts.set(
                STORY_STRING,
                &combined,
                Place::InChat,
                i64::from(self.options.context.depth),
                role_of(self.options.context.role),
            );
            combined.clear();
        }
        if self.options.examples == Examples::Stripped {
            blocks.clear();
        }

        let chat = self.chat(&prompts);
        let alignment = instruct
            .filter(|found| !found.user_alignment_message.is_empty())
            .map(|found| {
                let text = evaluate(&found.user_alignment_message, self.context, self.variables);
                let line = Line {
                    name: &self.context.user,
                    text: &text,
                    role: instruct::Role::User,
                    turn: Turn::First,
                    many_authors: false,
                };
                found.format(&line, self.context, self.variables)
            });
        let frame = Frame {
            story: &combined,
            examples: &blocks,
            pinned: self.options.examples == Examples::Pinned,
            alignment,
            chat_start: self.chat_start(),
            ending: self.ending(&bias, force_name),
            bias: (instruct.is_none() && kind != Kind::Impersonate && !bias.trim().is_empty())
                .then(|| bias.clone()),
            continuing: kind == Kind::Continue,
            strip_last_newline: instruct
                .is_none_or(|found| found.wrap && !matches!(kind, Kind::Quiet(_))),
            padding: self.options.token_padding,
            budget: self.options.budget(),
        };
        let mut parts = history::assemble(&frame, chat, count);
        for part in &mut parts {
            part.text.retain(|character| character != '\r');
        }
        parts.retain(|part| !part.text.is_empty());
        let mut text: String = parts.iter().map(|part| part.text.as_str()).collect();
        if self.options.collapse_newlines {
            text = collapse(&text);
        }
        let last_is_user = self
            .inputs
            .chat
            .messages()
            .last()
            .is_some_and(|message| message.speaker().is_user());
        Prompt {
            text,
            stops: reply::stops(
                self.options,
                self.context,
                self.variables,
                kind,
                last_is_user,
                self.inputs.group,
            ),
            parts,
        }
    }

    /// `getBiasStrings` with nothing typed: the bias of the newest message the
    /// persona or a narrator sent, else "Start reply with". The flag says
    /// whether it is the latter.
    fn bias(&mut self) -> (String, bool) {
        if matches!(self.inputs.kind, Kind::Continue | Kind::Impersonate) {
            return (String::new(), false);
        }
        let mut found = String::new();
        let messages: Vec<_> = self.inputs.chat.messages().collect();
        for message in messages.into_iter().rev() {
            let extra = message.extra();
            let narrator = extra
                .and_then(|bag| bag.get("type"))
                .and_then(Value::as_str)
                == Some("narrator");
            if message.speaker().is_user() || message.hidden() || narrator {
                let bias = extra
                    .and_then(|bag| bag.get("bias"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !bias.trim().is_empty() {
                    bias.clone_into(&mut found);
                }
                break;
            }
        }
        if found.is_empty() {
            found.clone_from(&self.options.user_prompt_bias);
        }
        let own = found == self.options.user_prompt_bias;
        (evaluate(&found, self.context, self.variables), own)
    }

    /// The context template's example separator and its newline, or nothing.
    fn heading(&mut self) -> String {
        let separator = &self.options.context.example_separator;
        if separator.is_empty() {
            String::new()
        } else {
            format!("{}\n", evaluate(separator, self.context, self.variables))
        }
    }

    /// `addChatsSeparator`: the chat start marker and its newline, or nothing.
    fn chat_start(&mut self) -> String {
        let start = &self.options.context.chat_start;
        if start.is_empty() {
            String::new()
        } else {
            evaluate(&format!("{start}\n"), self.context, self.variables)
        }
    }

    /// `baseChatReplace`: macros resolved, newlines collapsed when the options
    /// say so, and every `\r` gone.
    pub(crate) fn replaced(&mut self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let mut out = evaluate(text, self.context, self.variables);
        if self.options.collapse_newlines {
            out = collapse(&out);
        }
        out.replace('\r', "")
    }

    /// The extension prompts this turn raises, with the card's depth prompt
    /// trimmed and its newlines collapsed when the options say so.
    fn prompts(&self) -> Prompts {
        let card = &self.inputs.card.extensions.depth_prompt;
        let mut depth_prompt = card.clone();
        depth_prompt.prompt = card.prompt.trim().to_owned();
        if self.options.collapse_newlines {
            depth_prompt.prompt = collapse(&depth_prompt.prompt);
        }
        let inputs = self.inputs;
        Sources {
            note: inputs.note,
            chara_note: inputs.chara_note,
            depth_prompt: Some(&depth_prompt),
            member_depth_prompts: inputs.member_depth_prompts,
            persona: inputs.persona,
            world_info: inputs.world_info,
            user_messages: inputs
                .chat
                .messages()
                .filter(|message| message.speaker().is_user())
                .count(),
            summary: inputs.summary,
        }
        .gather()
    }

    /// The system prompt the story string's `{{system}}` reads: the card's
    /// own when the options prefer it and it has one, else the system
    /// prompt's. Nothing when the system prompt is off.
    fn system(&mut self) -> String {
        let Some(system_prompt) = &self.options.system_prompt else {
            return String::new();
        };
        let metadata = self
            .inputs
            .chat
            .header()
            .and_then(|header| header.metadata());
        let chat_own = metadata
            .and_then(|found| found.get("system_prompt"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let card_own = if chat_own.is_empty() {
            self.context.char_prompt.clone()
        } else {
            chat_own.trim().to_owned()
        };
        let card_own = if self.options.prefer_character_prompt {
            self.replaced(&card_own)
        } else {
            String::new()
        };
        let original = with_original(self.context, &system_prompt.content);
        let system = if card_own.is_empty() {
            self.replaced(&system_prompt.content)
        } else {
            evaluate(&card_own, &original, self.variables)
        };
        if self.options.instruct.is_some() {
            evaluate(&system, &original, self.variables)
        } else {
            system
        }
    }

    /// `{{persona}}` for the story string: the persona's description when it
    /// sits in the prompt, else nothing.
    fn story_persona(&self) -> String {
        match self.inputs.persona {
            Some(persona) if persona.position == personas::Position::InPrompt => {
                persona.description.trim().to_owned()
            }
            _ => String::new(),
        }
    }

    /// The macro context the story string renders with: the card's fields
    /// with their newlines collapsed when the options say so.
    fn story_context(&self) -> Context {
        let mut context = self.context.clone();
        if self.options.collapse_newlines {
            for field in [
                &mut context.description,
                &mut context.personality,
                &mut context.scenario,
            ] {
                *field = collapse(field);
            }
        }
        context
    }

    /// `formatInstructModeStoryString`.
    fn instruct_story(&mut self, instruct: &Instruct, story: &str) -> String {
        if story.is_empty() {
            return String::new();
        }
        let wraps = self.options.context.position != Position::InChat;
        let separator = if instruct.wrap { "\n" } else { "" };
        let mut out = story.to_owned();
        if wraps && !instruct.story_string_prefix.is_empty() {
            let prefix = evaluate(&instruct.story_string_prefix, self.context, self.variables);
            out = format!("{}{separator}{out}", replace_name(&prefix, "System"));
        }
        if wraps && !instruct.story_string_suffix.is_empty() {
            out.push_str(&evaluate(
                &instruct.story_string_suffix,
                self.context,
                self.variables,
            ));
        }
        out
    }
}

pub(crate) fn with_original(context: &Context, original: &str) -> Context {
    Context {
        original: Some(original.to_owned()),
        ..context.clone()
    }
}

fn joined(entries: Option<&[Active]>) -> String {
    entries
        .unwrap_or_default()
        .iter()
        .map(|entry| entry.content.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn role_of(role: preset::Role) -> personas::Role {
    match role {
        preset::Role::System => personas::Role::System,
        preset::Role::User => personas::Role::User,
        preset::Role::Assistant => personas::Role::Assistant,
    }
}

/// `collapseNewlines`: every run of newlines as one.
pub(crate) fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if character == '\n' && out.ends_with('\n') {
            continue;
        }
        out.push(character);
    }
    out
}
