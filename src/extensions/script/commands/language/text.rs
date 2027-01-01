use serde_json::Value as Json;

use crate::extensions::script::commands::{Act, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::{self, Value};
use crate::prompt::regex::pattern::Pattern;
use crate::prompt::regex::scripts::MAX_OUTPUT_BYTES;

/// The punctuation `/trimend` cuts a text back to, SillyTavern's own set in
/// `trimToEndSentence`.
const SENTENCE_END: &[char] = &[
    '.', '!', '?', '*', '"', ')', '}', '`', ']', '$', '。', '！', '？', '”', '）', '】', '’', '」',
    '_',
];

const PATTERN: Arg = Arg::text("pattern").needed();

/// Operations on one string, which touch nothing outside the run.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["upper", "uppercase", "to-upper"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| Ok(Value::Text(call.text().to_uppercase()))),
    },
    Command {
        names: &["lower", "lowercase", "to-lower"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| Ok(Value::Text(call.text().to_lowercase()))),
    },
    Command {
        names: &["substr", "substring"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("start").of(Kind::Number),
            Arg::text("end").of(Kind::Number),
        ],
        act: Act::Now(substr),
    },
    Command {
        names: &["replace", "re"],
        shape: Shape::WHOLE,
        named: &[
            PATTERN,
            Arg::text("replacer"),
            Arg::text("mode").among(&["literal", "regex"]),
        ],
        act: Act::Now(replace),
    },
    Command {
        names: &["test"],
        shape: Shape::WHOLE,
        named: &[PATTERN],
        act: Act::Now(test),
    },
    Command {
        names: &["match"],
        shape: Shape::WHOLE,
        named: &[PATTERN],
        act: Act::Now(matched),
    },
    Command {
        names: &["trimstart"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| Ok(Value::Text(trim_start(&call.text())))),
    },
    Command {
        names: &["trimend"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| Ok(Value::Text(trim_end(&call.text())))),
    },
    Command {
        names: &["fuzzy"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("list").of(Kind::List),
            Arg::text("threshold").of(Kind::Number),
            Arg::text("mode").among(&["first", "best"]),
        ],
        act: Act::Now(closest),
    },
];

/// `/substr start=-3 end=-1 text`: a slice, counted from the end where an
/// index is negative, as JavaScript's `String.prototype.slice` counts.
fn substr(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let chars: Vec<char> = call.text().chars().collect();
    let length = chars.len();
    let start = call
        .named
        .text("start")
        .and_then(|text| value::number(&text))
        .map_or(0, |index| place(index, length));
    let end = call
        .named
        .text("end")
        .filter(|text| !text.is_empty())
        .and_then(|text| value::number(&text))
        .map_or(length, |index| place(index, length));
    if end <= start {
        return Ok(Value::default());
    }
    Ok(Value::Text(chars[start..end].iter().collect()))
}

/// One index of `/substr`, counted from the end where it is negative and held
/// inside the string either way.
fn place(index: f64, length: usize) -> usize {
    let whole = index.trunc() as i64;
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    let found = if whole < 0 { length + whole } else { whole };
    usize::try_from(found.clamp(0, length)).unwrap_or(0)
}

/// `/replace pattern=… replacer=… text`: a literal replacement, or a regular
/// expression one with `mode=regex`.
fn replace(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let pattern = call
        .named
        .text("pattern")
        .filter(|pattern| !pattern.is_empty())
        .ok_or_else(|| Error::refused("argument of 'pattern=' cannot be empty"))?;
    let replacer = call.named.text("replacer").unwrap_or_default();
    let text = call.text();
    match call
        .named
        .text("mode")
        .unwrap_or_else(|| "literal".to_owned())
        .as_str()
    {
        "literal" => {
            let found = text.matches(pattern.as_str()).count();
            let kept = text.len() - found * pattern.len();
            if kept.saturating_add(found.saturating_mul(replacer.len())) > MAX_OUTPUT_BYTES {
                return Err(Error::refused("the replaced text would be too long"));
            }
            Ok(Value::Text(text.replace(&pattern, &replacer)))
        }
        "regex" => {
            let found = compiled(&pattern)?;
            let replaced = found
                .replace_in(&text, &replacer)
                .ok_or_else(|| Error::refused("the pattern took too long on that text"))?;
            Ok(Value::Text(replaced))
        }
        other => Err(Error::refused(format!(
            "invalid '/replace mode=' argument: {other}"
        ))),
    }
}

/// `/test pattern=… text`: whether the pattern matches.
fn test(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let pattern = call
        .named
        .text("pattern")
        .filter(|pattern| !pattern.is_empty())
        .ok_or_else(|| Error::refused("argument of 'pattern=' cannot be empty"))?;
    let found = compiled(&pattern)?;
    Ok(Value::Text(found.test(&call.text()).to_string()))
}

/// `/match pattern=… text`: the groups of the match as JSON, or of every
/// match when the pattern is global.
fn matched(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let pattern = call
        .named
        .text("pattern")
        .filter(|pattern| !pattern.is_empty())
        .ok_or_else(|| Error::refused("argument of 'pattern=' cannot be empty"))?;
    let found = compiled(&pattern)?;
    let text = call.text();
    let matches = found
        .groups_in(&text)
        .ok_or_else(|| Error::refused("the pattern took too long on that text"))?;
    let listed: Vec<Json> = matches
        .iter()
        .map(|one| Json::Array(one.iter().map(as_json).collect()))
        .collect();
    if found.is_global() {
        return Ok(Value::Text(Json::Array(listed).to_string()));
    }
    Ok(Value::Text(match listed.into_iter().next() {
        Some(one) => one.to_string(),
        None => String::new(),
    }))
}

fn as_json(group: &Option<String>) -> Json {
    match group {
        Some(text) => Json::String(text.clone()),
        None => Json::Null,
    }
}

fn compiled(pattern: &str) -> Result<Pattern, Error> {
    Pattern::parse(pattern).ok_or_else(|| {
        Error::refused("the value of 'pattern' argument is not a valid regular expression")
    })
}

/// SillyTavern's `trimToStartSentence`: the text from after the first `.`,
/// `!` or `?`, or from after the first newline.
fn trim_start(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let first = |wanted: char| chars.iter().position(|&char| char == wanted);
    let mut at = first('.');
    let mut after_newline = false;
    for (wanted, newline) in [('!', false), ('?', false), ('\n', true)] {
        let found = first(wanted).filter(|&found| found > 0);
        if let Some(found) = found
            && at.is_none_or(|held| found < held)
        {
            at = Some(found);
            after_newline = newline;
        }
    }
    let Some(at) = at.filter(|&at| at > 0) else {
        return text.to_owned();
    };
    let skip = if after_newline { at + 1 } else { at + 2 };
    chars.into_iter().skip(skip).collect()
}

/// SillyTavern's `trimToEndSentence`: the text up to the last punctuation
/// mark, dropping one space before it.
fn trim_end(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut last = None;
    for at in (0..chars.len()).rev() {
        let char = chars[at];
        if !SENTENCE_END.contains(&char) {
            continue;
        }
        last = Some(if at > 0 && chars[at - 1].is_whitespace() {
            at - 1
        } else {
            at
        });
        break;
    }
    let Some(last) = last else {
        return text.trim_end().to_owned();
    };
    chars[..=last]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// `/fuzzy list=["a","b"] threshold=0.4 mode=first text`: the item of the list
/// that matches the text most closely.
///
/// SillyTavern runs Fuse.js, whose bitap search scores a match by how far it
/// strays from the pattern. This scores a match by the edit distance of the
/// best-matching stretch of the text, over the pattern's length, so an item
/// the text contains scores 0 and an item nothing of which appears scores 1.
/// The ranking agrees with Fuse's on the cases a script can tell apart, but
/// the scores themselves are not Fuse's.
fn closest(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let Some(given) = call.named.text("list").filter(|_| !text.is_empty()) else {
        return Ok(Value::default());
    };
    let resolved = super::math::resolved(call, &given);
    let Ok(Json::Array(items)) = serde_json::from_str::<Json>(&resolved) else {
        return Ok(Value::default());
    };
    let items: Vec<String> = items.iter().map(value::from_json).collect();
    let threshold = call
        .named
        .text("threshold")
        .and_then(|given| value::number(&given))
        .map_or(0.4, |given| given.clamp(0.0, 1.0));
    let best = call.named.text("mode").as_deref() == Some("best");
    let found = if best {
        items
            .iter()
            .map(|item| (score(&text, item), item))
            .filter(|&(score, _)| score <= threshold)
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, item)| item.clone())
    } else {
        items
            .iter()
            .find(|item| score(item, &text) <= threshold)
            .cloned()
    };
    Ok(Value::Text(found.unwrap_or_default()))
}

/// How far `query` is from the stretch of `text` it fits best, over its own
/// length, which is 0 for a stretch that matches it and 1 for one that shares
/// nothing with it.
fn score(query: &str, text: &str) -> f64 {
    let (query, text) = (query.to_lowercase(), text.to_lowercase());
    if query.is_empty() {
        return 0.0;
    }
    if text.contains(&query) {
        return 0.0;
    }
    let query: Vec<char> = query.chars().take(MAX_MATCH).collect();
    let text: Vec<char> = text.chars().take(MAX_MATCH).collect();
    let mut row: Vec<usize> = vec![0; text.len() + 1];
    let mut next: Vec<usize> = vec![0; text.len() + 1];
    for (down, &letter) in query.iter().enumerate() {
        next[0] = down + 1;
        for across in 0..text.len() {
            let swap = row[across] + usize::from(letter != text[across]);
            next[across + 1] = swap.min(row[across + 1] + 1).min(next[across] + 1);
        }
        core::mem::swap(&mut row, &mut next);
    }
    let ratio = row.into_iter().min().unwrap_or(query.len()) as f64 / query.len() as f64;
    ratio.min(1.0)
}

/// The longest text `/fuzzy` compares, so that one call cannot hold the
/// server on a long message.
const MAX_MATCH: usize = 4096;
