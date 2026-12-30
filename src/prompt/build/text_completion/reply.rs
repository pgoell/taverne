//! The strings a reply stops at, as SillyTavern's `getStoppingStrings`
//! gathers them for a text completion API, and what the reply goes through
//! before it reaches the chat, as its `cleanUpMessage` and
//! `trimToEndSentence` write it
//! (<https://github.com/SillyTavern/SillyTavern/blob/release/public/script.js>,
//! <https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/utils.js>)
//! for a chat with no regex scripts. A group chat hands over its members'
//! names, which stop the reply where another member would speak and cut it
//! there as `cleanGroupMessage` does.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::prompt::build::context::Kind;
use crate::prompt::build::text_completion::build::collapse;
use crate::prompt::build::text_completion::options::Options;
use crate::prompt::macros::context::Context;
use crate::prompt::macros::context::variables::Variables;
use crate::prompt::macros::engine::evaluate;
use crate::prompt::template::instruct::Instruct;
use crate::store::settings::file::Settings;

static TRAILING_SPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)[^\S\r\n]+$").expect("the pattern compiles"));

static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\p{Emoji_Presentation}|\p{Extended_Pictographic}").expect("the pattern compiles")
});

const END_OF_TEXT: &str = "<|endoftext|>";

/// The marks `trimToEndSentence` takes as the end of a sentence.
const SENTENCE_ENDS: [char; 19] = [
    '.', '!', '?', '*', '"', ')', '}', '`', ']', '$', '。', '！', '？', '”', '）', '】', '’', '」',
    '_',
];

/// The stop strings for a turn of `kind`: the speakers' names when the
/// context template asks for them, every other group member's name, the
/// instruct template's sequences, the context template's markers, then the
/// user's own, each once and none empty. `last_is_user` says whether the
/// chat's newest message is the persona's, and `group` holds every member's
/// name in a group chat.
pub fn stops(
    options: &Options,
    context: &Context,
    variables: &mut Variables,
    kind: Kind,
    last_is_user: bool,
    group: Option<&[String]>,
) -> Vec<String> {
    let mut found = Vec::new();
    let template = &options.context;
    if template.names_as_stop_strings {
        let char = format!("\n{}:", context.char);
        let user = format!("\n{}:", context.user);
        found.push(if kind == Kind::Impersonate {
            char.clone()
        } else {
            user.clone()
        });
        found.push(user);
        if kind == Kind::Continue && last_is_user {
            found.push(char);
        }
        if !context.char.is_empty() || kind == Kind::Impersonate {
            found.extend(others(group, &context.char).map(|name| format!("\n{name}:")));
        }
    }
    if let Some(instruct) = &options.instruct {
        found.extend(instruct.stop_sequences(context, variables));
    }
    if template.use_stop_strings {
        for marker in [&template.chat_start, &template.example_separator] {
            if !marker.is_empty() {
                found.push(format!("\n{}", evaluate(marker, context, variables)));
            }
        }
    }
    for stop in &options.custom_stops {
        found.push(if options.custom_stops_macro {
            evaluate(stop, context, variables)
        } else {
            stop.clone()
        });
    }
    if options.single_line {
        found.insert(0, "\n".to_owned());
    }
    let mut unique: Vec<String> = Vec::with_capacity(found.len());
    for stop in found {
        if !stop.is_empty() && !unique.contains(&stop) {
            unique.push(stop);
        }
    }
    unique
}

/// Every group member but the one speaking, in the group's order, as
/// `getStoppingStrings` and `cleanGroupMessage` both pick them. Nothing for a
/// one-on-one chat.
fn others<'a>(group: Option<&'a [String]>, speaker: &'a str) -> impl Iterator<Item = &'a str> {
    group
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .filter(move |name| !name.is_empty() && *name != speaker)
}

/// `reply` cleaned up for a turn of `kind`. `stops` are the turn's stop
/// strings: a reply that ends in the start of one loses that start. `group`
/// holds every member's name in a group chat, where the reply is cut where
/// another member starts to speak. A quiet turn keeps an unfinished last
/// sentence, as `Generate` shows it with `displayIncompleteSentences`.
pub fn clean(
    reply: &str,
    options: &Options,
    context: &Context,
    variables: &mut Variables,
    kind: Kind,
    stops: &[String],
    group: Option<&[String]>,
) -> String {
    let impersonate = kind == Kind::Impersonate;
    let quiet = matches!(kind, Kind::Quiet(_));
    let mut out = biased(reply, options, context, variables, kind);
    for stop in stops.iter().filter(|stop| !stop.is_empty()) {
        cut_partial_stop(&mut out, stop);
    }
    if options.collapse_newlines {
        out = collapse(&out);
    }
    out = TRAILING_SPACE.replace_all(&out, "").into_owned();
    let (own, other) = if impersonate {
        (&context.user, &context.char)
    } else {
        (&context.char, &context.user)
    };
    let (own_shows, other_shows) = if impersonate {
        (options.allow_name1_display, options.allow_name2_display)
    } else {
        (options.allow_name2_display, options.allow_name1_display)
    };
    if !other_shows {
        drop_other_speaker(&mut out, other);
    }
    cut_at(&mut out, END_OF_TEXT);
    if let Some(instruct) = &options.instruct {
        drop_sequences(&mut out, instruct, impersonate);
    }
    if group.is_some() && !options.disable_group_trimming {
        for name in others(group, &context.char) {
            cut_at_line_name(&mut out, name);
        }
    }
    if !options.allow_name2_display {
        out = drop_line_names(&out, &context.char);
    }
    if !own_shows && let Some(rest) = out.strip_prefix(&format!("{own}:")) {
        out = rest.trim_start().to_owned();
    }
    if impersonate {
        out = out.trim().to_owned();
    }
    if options.trim_sentences && !quiet {
        out = trim_to_end_sentence(&out);
    }
    if options.trim_spaces {
        out = out.trim().to_owned();
    }
    out
}

/// `reply` after "Start reply with", which the model was given to go on
/// from, for a turn that sends it.
fn biased(
    reply: &str,
    options: &Options,
    context: &Context,
    variables: &mut Variables,
    kind: Kind,
) -> String {
    if matches!(kind, Kind::Continue | Kind::Impersonate) || options.user_prompt_bias.is_empty() {
        return reply.to_owned();
    }
    let bias = evaluate(&options.user_prompt_bias, context, variables);
    format!("{bias}{reply}")
}

/// What `cleanUpMessage` takes off a group member's reply, by the user's
/// `power_user` settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupTrimming {
    /// Cuts the reply where another member starts to speak, unless
    /// `disable_group_trimming` is on.
    pub others: bool,
    /// Takes off the `speaker:` a line opens with, unless
    /// `allow_name2_display` is on.
    pub own_name: bool,
}

impl GroupTrimming {
    /// The trimming the user's settings ask for, SillyTavern's defaults
    /// where they say nothing.
    pub fn read(settings: &Settings) -> Self {
        let flag = |key: &str| {
            settings
                .at(&["power_user", key])
                .and_then(Value::as_bool)
                .unwrap_or(false)
        };
        Self {
            others: !flag("disable_group_trimming"),
            own_name: !flag("allow_name2_display"),
        }
    }
}

/// A group member's reply as `cleanUpMessage` leaves it, which every API's
/// reply goes through: cut where another member starts to speak, and without
/// the `speaker:` the model opened a line with, as `trimming` asks.
///
/// ```
/// use taverne::prompt::build::text_completion::reply::{GroupTrimming, clean_group_turn};
///
/// let members = ["Dot".to_owned(), "Bob".to_owned()];
/// let reply = "Dot: One.\nBob: Two.";
/// let all = GroupTrimming { others: true, own_name: true };
/// assert_eq!(clean_group_turn(reply, "Dot", &members, all), "One.");
/// let none = GroupTrimming::default();
/// assert_eq!(clean_group_turn(reply, "Dot", &members, none), reply);
/// ```
pub fn clean_group_turn(
    reply: &str,
    speaker: &str,
    members: &[String],
    trimming: GroupTrimming,
) -> String {
    let mut out = reply.to_owned();
    if trimming.others {
        for name in others(Some(members), speaker) {
            cut_at_line_name(&mut out, name);
        }
    }
    if trimming.own_name {
        out = drop_line_names(&out, speaker);
    }
    out
}

/// Empties a reply that opens with the other speaker's name, and cuts it
/// where a line does: the model has started writing the other side's turn.
fn drop_other_speaker(out: &mut String, other: &str) {
    if other.is_empty() {
        return;
    }
    if out.starts_with(&format!("{other}:")) {
        out.clear();
    }
    if let Some(at) = out.find(&format!("\n{other}:")) {
        out.truncate(at);
    }
}

/// `cleanGroupMessage` for one member: the reply up to the first line that
/// opens with `name` and a colon, the newline before that line included.
fn cut_at_line_name(out: &mut String, name: &str) {
    let mark = format!("{name}:");
    let mut from = 0;
    while let Some(at) = out[from..].find(&mark) {
        let at = from + at;
        if at == 0 {
            out.clear();
            return;
        }
        if out[..at].ends_with('\n') {
            out.truncate(at - 1);
            return;
        }
        from = at + mark.len();
    }
}

/// Cuts the reply at the instruct template's stop and input sequences, and
/// takes out the reply sequences that leaked into it.
fn drop_sequences(out: &mut String, instruct: &Instruct, impersonate: bool) {
    cut_at(out, &instruct.stop_sequence);
    if !instruct.input_sequence.trim().is_empty() {
        cut_at(out, &instruct.input_sequence);
    }
    if !instruct.sequences_as_stop_strings {
        return;
    }
    let sequences = if impersonate {
        vec![&instruct.input_sequence]
    } else {
        vec![&instruct.output_sequence, &instruct.last_output_sequence]
    };
    for line in sequences
        .into_iter()
        .flat_map(|sequence| sequence.split('\n'))
        .filter(|line| !line.trim().is_empty())
    {
        *out = out.replace(line, "");
    }
}

/// Takes off the longest start of `stop` that `text` ends in.
fn cut_partial_stop(text: &mut String, stop: &str) {
    let ends = stop
        .char_indices()
        .map(|(at, character)| at + character.len_utf8())
        .rev();
    for end in ends {
        if text.ends_with(&stop[..end]) {
            text.truncate(text.len() - end);
            return;
        }
    }
}

fn cut_at(text: &mut String, mark: &str) {
    if mark.is_empty() {
        return;
    }
    if let Some(at) = text.find(mark) {
        text.truncate(at);
    }
}

/// `replace(new RegExp('(^|\n)' + name + ':\\s*', 'g'), '$1')`.
fn drop_line_names(text: &str, name: &str) -> String {
    if !text.contains(&format!("{name}:")) {
        return text.to_owned();
    }
    let pattern = format!(r"(^|\n){}:\s*", regex::escape(name));
    match Regex::new(&pattern) {
        Ok(found) => found.replace_all(text, "$1").into_owned(),
        Err(_) => text.to_owned(),
    }
}

/// `trimToEndSentence`: `text` up to its last sentence end, or the emoji or
/// mark after the whitespace that ends it, without trailing whitespace.
pub fn trim_to_end_sentence(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut last = None;
    for (at, character) in characters.iter().enumerate().rev() {
        let emoji = EMOJI.is_match(character.encode_utf8(&mut [0; 4]));
        if SENTENCE_ENDS.contains(character) || emoji {
            let after_space = at > 0 && characters[at - 1].is_whitespace();
            last = Some(if !emoji && after_space { at - 1 } else { at });
            break;
        }
    }
    match last {
        None => text.trim_end().to_owned(),
        Some(at) => characters[..=at]
            .iter()
            .collect::<String>()
            .trim_end()
            .to_owned(),
    }
}
