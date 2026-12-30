//! The chat history as `Generate` in SillyTavern's `public/script.js`
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>)
//! fits it into the context: the injected messages first, then the newest
//! messages until the next one would not fit, then as many example blocks as
//! are left room for, and for a continued message the oldest messages again
//! until the whole prompt fits.

use crate::prompt::build::context::Kind;
use crate::prompt::build::text_completion::build::{Builder, Part, Source};
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::instruct::{self, Instruct, Line, Names, Turn, replace_name};

/// The name a quiet turn's reply sequence is written for, `quietName`'s
/// default.
const QUIET_NAME: &str = "System";

/// One message of the history, already written as the prompt writes it.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub source: Source,
    pub text: String,
    pub is_user: bool,
    pub injected: bool,
}

/// What `modifyLastPromptLine` puts after the last message: the instruct
/// template's reply sequence, or a name on a line of its own.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ending {
    /// Text that goes straight after the message.
    pub text: String,
    /// Whether a newline goes in after that text unless it already ends in one.
    pub newline: bool,
    /// The name and colon that open the reply, after that newline.
    pub name: String,
}

impl Ending {
    fn apply(&self, last: &str) -> String {
        let mut out = format!("{last}{}", self.text);
        if self.newline && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&self.name);
        out
    }
}

/// Everything around the history that takes room in the context.
pub(crate) struct Frame<'a> {
    pub story: &'a str,
    pub examples: &'a [String],
    pub pinned: bool,
    /// The instruct template's user alignment message, already written.
    pub alignment: Option<String>,
    /// The chat start marker and its newline, or nothing.
    pub chat_start: String,
    pub ending: Ending,
    /// The text the reply is made to begin with when instruct mode is off and
    /// the prompt is not an impersonation; instruct mode puts it in
    /// [`Self::ending`] instead.
    pub bias: Option<String>,
    pub continuing: bool,
    /// Whether the last message loses its trailing newline: always without
    /// instruct mode, and with it when the template wraps.
    pub strip_last_newline: bool,
    pub padding: usize,
    pub budget: usize,
}

/// The parts of the prompt, in order, from `chat`: the history oldest message
/// first, as the builder wrote it.
pub(crate) fn assemble(
    frame: &Frame<'_>,
    chat: Vec<Entry>,
    count: &dyn Fn(&str) -> usize,
) -> Vec<Part> {
    let mut newest_first: Vec<Entry> = chat.into_iter().rev().collect();
    let cycle = if frame.continuing && newest_first.len() > 1 {
        Some(newest_first.remove(0))
    } else {
        None
    };
    if newest_first.is_empty() {
        newest_first.push(Entry {
            source: Source::Chat(0),
            text: String::new(),
            is_user: false,
            injected: false,
        });
    }
    let fit = Fit {
        frame,
        count,
        cycle: cycle.as_ref().map_or("", |entry| entry.text.as_str()),
        tail: frame.ending.apply(""),
        alignment: frame.alignment.clone().unwrap_or_default(),
    };
    let (kept, chat_text) = fit.history(newest_first);
    let used = fit.examples(&chat_text);
    let mut sent: Vec<Entry> = kept.into_iter().rev().collect();
    if !frame.continuing
        && frame.strip_last_newline
        && let Some(last) = sent.last_mut()
        && last.text.ends_with('\n')
    {
        last.text.pop();
    }
    let ending = sent.last().map_or_else(String::new, |last| {
        frame.ending.apply(&last.text)[last.text.len()..].to_owned()
    });
    let used = if cycle.is_some() {
        fit.shrink(&mut sent, &ending, used)
    } else {
        used
    };
    parts(frame, &frame.examples[..used], sent, ending, cycle)
}

/// The counts the fitting runs on, and what stays fixed while it runs.
struct Fit<'a> {
    frame: &'a Frame<'a>,
    count: &'a dyn Fn(&str) -> usize,
    /// The continued message, which the prompt ends in.
    cycle: &'a str,
    /// What follows the last message when the chat has none.
    tail: String,
    alignment: String,
}

impl Fit<'_> {
    /// `getTokenCountAsync`, which counts an empty text as nothing.
    fn counted(&self, text: &str) -> usize {
        if text.is_empty() {
            0
        } else {
            (self.count)(text)
        }
    }

    fn padded(&self, text: &str) -> usize {
        if text.is_empty() {
            0
        } else {
            (self.count)(text) + self.frame.padding
        }
    }

    /// `getMessagesTokenCount`.
    fn whole(&self, examples: &str, chat: &str) -> usize {
        self.padded(
            &[
                self.frame.story,
                examples,
                &self.alignment,
                chat,
                &self.tail,
                self.cycle,
            ]
            .concat(),
        )
    }

    /// The messages that fit, newest first: the injected ones, then the rest
    /// from the newest until one does not fit, then the user alignment message
    /// unless the oldest kept is the persona's. Also the chat as it was
    /// counted.
    fn history(&self, newest_first: Vec<Entry>) -> (Vec<Entry>, String) {
        let pinned = if self.frame.pinned {
            self.frame.examples.concat()
        } else {
            String::new()
        };
        let mut chat_text = self.frame.chat_start.clone();
        let mut tokens = self.whole(&pinned, &chat_text);
        let mut taken = vec![false; newest_first.len()];
        let injected = (0..newest_first.len()).filter(|at| newest_first[*at].injected);
        let passes: [Vec<usize>; 2] = [injected.collect(), (0..newest_first.len()).collect()];
        for order in passes {
            for at in order {
                if taken[at] {
                    continue;
                }
                tokens += self.counted(&newest_first[at].text);
                if tokens >= self.frame.budget {
                    break;
                }
                chat_text.push_str(&newest_first[at].text);
                taken[at] = true;
            }
        }
        let mut kept: Vec<Entry> = newest_first
            .into_iter()
            .zip(taken)
            .filter_map(|(entry, taken)| taken.then_some(entry))
            .collect();
        let stopped_at_user = kept.last().is_some_and(|entry| entry.is_user);
        if !self.alignment.is_empty() && !stopped_at_user {
            chat_text = format!("{}{chat_text}", self.alignment);
            kept.push(Entry {
                source: Source::Alignment,
                text: self.alignment.clone(),
                is_user: true,
                injected: true,
            });
        }
        (kept, chat_text)
    }

    /// How many example blocks fit after the chat, oldest first.
    fn examples(&self, chat_text: &str) -> usize {
        if self.frame.pinned {
            return self.frame.examples.len();
        }
        let mut tokens = self.whole("", chat_text);
        let mut used = 0;
        for example in self.frame.examples {
            tokens += self.counted(example);
            if tokens >= self.frame.budget {
                break;
            }
            used += 1;
        }
        used
    }

    /// `checkPromptSize` for a continued message: example blocks and then the
    /// oldest messages go until the whole prompt fits. Answers how many
    /// example blocks are left.
    fn shrink(&self, sent: &mut Vec<Entry>, ending: &str, mut used: usize) -> usize {
        let chat = joined(sent);
        let after = [ending, "\n", &self.tail, self.cycle].concat();
        let mut dropped = 0;
        let mut cut = 0;
        loop {
            let prompt = [
                self.frame.story,
                &self.frame.examples[..used].concat(),
                &self.frame.chat_start,
                &chat[cut..],
                &after,
            ]
            .concat();
            if self.padded(&prompt) <= self.frame.budget {
                break;
            }
            if used > 0 && !self.frame.pinned {
                used -= 1;
            } else if dropped == sent.len() {
                break;
            } else {
                cut += sent[dropped].text.len();
                dropped += 1;
            }
        }
        sent.drain(..dropped);
        used
    }
}

/// The prompt's parts in order, with the empty ones left out.
fn parts(
    frame: &Frame<'_>,
    examples: &[String],
    sent: Vec<Entry>,
    ending: String,
    cycle: Option<Entry>,
) -> Vec<Part> {
    let part = |source, text: &str| Part {
        source,
        text: text.to_owned(),
    };
    let mut parts = vec![
        part(Source::StoryString, frame.story),
        part(Source::Examples, &examples.concat()),
        part(Source::ChatStart, &frame.chat_start),
    ];
    let has_last = !sent.is_empty();
    parts.extend(sent.into_iter().map(|entry| Part {
        source: entry.source,
        text: entry.text,
    }));
    if has_last {
        parts.push(part(Source::ReplyPrefix, &ending));
        if let Some(bias) = &frame.bias {
            parts.push(part(Source::Bias, &spaced(&parts, bias)));
        }
    }
    if let Some(entry) = cycle {
        parts.push(Part {
            source: entry.source,
            text: entry.text,
        });
    }
    parts.retain(|part| !part.text.is_empty());
    parts
}

/// The bias as `getCombinedPrompt` adds it: after a space unless the prompt
/// so far ends in whitespace.
fn spaced(parts: &[Part], bias: &str) -> String {
    let after = parts
        .iter()
        .rev()
        .map(|part| part.text.as_str())
        .find(|text| !text.is_empty())
        .and_then(|text| text.chars().last());
    let bias = bias.trim_start();
    if after.is_some_and(char::is_whitespace) {
        bias.to_owned()
    } else {
        format!(" {bias}")
    }
}

fn joined(entries: &[Entry]) -> String {
    entries.iter().map(|entry| entry.text.as_str()).collect()
}

impl Builder<'_, '_> {
    /// `modifyLastPromptLine`: what goes after the last message of the chat.
    pub(crate) fn ending(&mut self, bias: &str, force_name: bool) -> Ending {
        let kind = self.inputs.kind;
        let impersonate = kind == Kind::Impersonate;
        if let Kind::Quiet(instruction) = kind {
            return Ending {
                text: self.quiet(instruction, bias),
                ..Ending::default()
            };
        }
        if kind == Kind::Continue {
            let continuing_on_first = self.inputs.chat.len() == 1;
            if self.options.instruct.is_some() || !force_name || continuing_on_first {
                return Ending::default();
            }
            let last_is_user = self
                .inputs
                .chat
                .messages()
                .last()
                .is_some_and(|message| message.speaker().is_user());
            return Ending {
                text: String::new(),
                newline: true,
                name: if last_is_user {
                    String::new()
                } else {
                    format!("{}:", self.context.char)
                },
            };
        }
        if let Some(instruct) = self.options.instruct.clone() {
            let name = if impersonate {
                self.context.user.clone()
            } else {
                self.context.char.clone()
            };
            return Ending {
                text: self.reply_sequence(&instruct, &name, bias),
                ..Ending::default()
            };
        }
        let name = if impersonate {
            Some(&self.context.user)
        } else if force_name {
            Some(&self.context.char)
        } else {
            None
        };
        name.map_or_else(Ending::default, |name| Ending {
            text: String::new(),
            newline: true,
            name: format!("{name}:"),
        })
    }

    /// A quiet turn's instruction after the chat: on a line of its own, or in
    /// instruct mode as a narrator's message followed by the system reply
    /// sequence. Neither opens with a speaker's name.
    fn quiet(&mut self, instruction: &str, bias: &str) -> String {
        let instruction = evaluate(instruction, self.context, self.variables);
        let Some(template) = self.options.instruct.clone() else {
            return format!("\n{instruction}");
        };
        let line = Line {
            name: &self.context.user,
            text: &instruction,
            role: instruct::Role::System,
            turn: Turn::Middle,
            many_authors: false,
        };
        let narrated = template.format(&line, self.context, self.variables);
        format!(
            "{narrated}{}",
            self.reply_sequence(&template, QUIET_NAME, bias)
        )
    }

    /// `formatInstructModePrompt`: the sequence that opens the reply, with the
    /// bias after it. A group names the speaker under [`Names::Force`] too.
    pub(crate) fn reply_sequence(&mut self, instruct: &Instruct, name: &str, bias: &str) -> String {
        let impersonate = self.inputs.kind == Kind::Impersonate;
        let quiet = matches!(self.inputs.kind, Kind::Quiet(_));
        let names = !quiet
            && !name.is_empty()
            && (instruct.names_behavior == Names::Always
                || (self.inputs.group.is_some() && instruct.names_behavior == Names::Force));
        let sequence = if impersonate {
            first_set(&instruct.last_input_sequence, &instruct.input_sequence)
        } else if quiet {
            first_set(&instruct.last_system_sequence, &instruct.output_sequence)
        } else {
            first_set(&instruct.last_output_sequence, &instruct.output_sequence)
        };
        let filler = if names
            && !instruct.last_output_sequence.is_empty()
            && sequence == instruct.last_output_sequence
            && instruct.output_sequence.ends_with(char::is_whitespace)
            && !instruct.last_output_sequence.ends_with(char::is_whitespace)
        {
            instruct
                .output_sequence
                .chars()
                .last()
                .map(String::from)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let mut sequence = sequence.to_owned();
        if instruct.r#macro {
            sequence = replace_name(&evaluate(&sequence, self.context, self.variables), name);
        }
        let separator = if instruct.wrap { "\n" } else { "" };
        let mut text = if names {
            format!("{separator}{sequence}{separator}{filler}{name}:")
        } else if quiet {
            sequence
        } else {
            format!("{separator}{sequence}")
        };
        if !impersonate && !bias.is_empty() {
            if names {
                text.push_str(bias);
            } else {
                text.push_str(separator);
                text.push_str(bias.trim_start());
            }
        }
        if instruct.wrap {
            text.truncate(text.trim_end().len());
        }
        if !names {
            text.push_str(separator);
        }
        text
    }
}

fn first_set<'a>(wanted: &'a str, fallback: &'a str) -> &'a str {
    if wanted.is_empty() { fallback } else { wanted }
}
