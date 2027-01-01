use serde_json::{Map, Value, json};

use crate::format::chat::{Timestamp, is_truthy as truthy, mark, render, unmark};

/// What kind of file a chat to import came in, which SillyTavern tells by the
/// file's extension.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// One JSON document from another program: text-generation-webui, Agnai,
    /// CAI Tools, KoboldAI Lite or RisuAI.
    Json,
    /// A SillyTavern chat, or a Chub chat, which is one with its texts
    /// wrapped in objects.
    Jsonl,
}

/// The names the imported messages are written under, where the file names
/// none of its own.
#[derive(Clone, Copy, Debug)]
pub struct Names<'a> {
    pub user: &'a str,
    pub character: &'a str,
}

/// Maximum number of messages accepted from a KoboldAI Lite chat export.
pub const MAX_KOBOLD_MESSAGES: usize = 50_000;

/// Maximum converted output size in bytes for a KoboldAI Lite chat export.
pub const MAX_KOBOLD_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

/// Why a file is no chat that can be imported.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("the file is not JSON: {0}")]
    NotJson(String),
    #[error("the file is no chat of a format SillyTavern imports")]
    Unknown,
    #[error("the imported chat exceeds the allowed size")]
    TooLarge,
}

/// The chats SillyTavern's `/api/chats/import` makes of a file, each as the
/// text of its `.jsonl`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L771>).
/// A CAI Tools file gives one chat for each of its histories, every other
/// file one. `now` dates the messages of a format that carries no dates.
///
/// A `.jsonl` file whose first line names `user_name`, `name` or
/// `chat_metadata` is a chat already: it comes back as it is, except that a
/// Chub chat's texts come out of the objects they are wrapped in, which
/// writes the lines again as `JSON.stringify` would.
pub fn convert(
    text: &str,
    source: Source,
    names: Names<'_>,
    now: Timestamp,
) -> Result<Vec<String>, ImportError> {
    match source {
        Source::Jsonl => Ok(vec![flatten_chub(text)?]),
        Source::Json => {
            let data: Value = serde_json::from_str(text)
                .map_err(|refused| ImportError::NotJson(refused.to_string()))?;
            foreign(&data, names, &now.to_iso())
        }
    }
}

fn foreign(data: &Value, names: Names<'_>, now: &str) -> Result<Vec<String>, ImportError> {
    let chats = if data.get("savedsettings").is_some() {
        vec![kobold_lite(data, now)?]
    } else if data.get("histories").is_some() {
        cai_tools(data, names, now)
    } else if let Some(pairs) = data.get("data_visible").and_then(Value::as_array) {
        vec![ooba(pairs, names, now)]
    } else if let Some(messages) = data.get("messages").and_then(Value::as_array) {
        vec![agnai(messages, names, now)]
    } else if data.get("type").and_then(Value::as_str) == Some("risuChat") {
        vec![risu(data, names, now)]
    } else {
        return Err(ImportError::Unknown);
    };
    Ok(chats.iter().map(|lines| render(lines)).collect())
}

/// The header every converted chat opens with.
fn header() -> Value {
    json!({"chat_metadata": {}, "user_name": "unused", "character_name": "unused"})
}

/// A message in the key order the converters write, leaving out a text that
/// JavaScript's `undefined` would drop.
fn message(name: &str, is_user: bool, send_date: &str, text: Option<&Value>) -> Value {
    let mut fields = Map::new();
    fields.insert("name".to_owned(), name.into());
    fields.insert("is_user".to_owned(), is_user.into());
    fields.insert("send_date".to_owned(), send_date.into());
    if let Some(text) = text.filter(|text| !text.is_null()) {
        fields.insert("mes".to_owned(), text.clone());
    }
    fields.insert("extra".to_owned(), Value::Object(Map::new()));
    Value::Object(fields)
}

/// `importOobaChat`: each pair of `data_visible` is the user's text and the
/// character's, either left out when empty.
fn ooba(pairs: &[Value], names: Names<'_>, now: &str) -> Vec<Value> {
    let mut lines = vec![header()];
    for pair in pairs {
        for (place, (name, is_user)) in [(names.user, true), (names.character, false)]
            .into_iter()
            .enumerate()
        {
            if let Some(text) = pair.get(place).filter(|text| truthy(text)) {
                lines.push(message(name, is_user, now, Some(text)));
            }
        }
    }
    lines
}

/// `importAgnaiChat`: a message with a `userId` is the user's.
fn agnai(messages: &[Value], names: Names<'_>, now: &str) -> Vec<Value> {
    let mut lines = vec![header()];
    for said in messages {
        let is_user = said.get("userId").is_some_and(truthy);
        let name = if is_user { names.user } else { names.character };
        lines.push(message(name, is_user, now, said.get("msg")));
    }
    lines
}

/// `importCAIChat`: one chat per history. SillyTavern 1.19.0 fails on every
/// file with a history, as its `map` reads the list it is still making; this
/// converts each history as that function means to.
fn cai_tools(data: &Value, names: Names<'_>, now: &str) -> Vec<Vec<Value>> {
    let histories = data
        .pointer("/histories/histories")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    histories
        .iter()
        .map(|history| {
            let mut lines = vec![header()];
            let said = history.get("msgs").and_then(Value::as_array);
            for msg in said.map(Vec::as_slice).unwrap_or_default() {
                let human = msg.pointer("/src/is_human").cloned().unwrap_or(Value::Null);
                let name = if truthy(&human) {
                    names.user
                } else {
                    names.character
                };
                let mut line = message(name, false, now, msg.get("text"));
                line["is_user"] = human;
                lines.push(line);
            }
            lines
        })
        .collect()
}

/// `importKoboldLiteChat`: the names come from the file's `savedsettings`,
/// and a text holding `{{[INPUT]}}` is the user's. The prompt, when there is
/// one, opens the chat.
fn kobold_lite(data: &Value, now: &str) -> Result<Vec<Value>, ImportError> {
    const INPUT: &str = "{{[INPUT]}}";
    const OUTPUT: &str = "{{[OUTPUT]}}";
    const PER_LINE_OVERHEAD: usize = 64;
    let settings = &data["savedsettings"];
    let user = settings
        .get("chatname")
        .map_or_else(|| "undefined".to_owned(), js_string);
    let opponent = settings
        .get("chatopponent")
        .map_or_else(|| "undefined".to_owned(), js_string);
    let character = opponent.split("||$||").next().unwrap_or_default();
    let prompt = data.get("prompt").filter(|prompt| truthy(prompt));
    let actions = data
        .get("actions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let total_messages = actions.len().saturating_add(usize::from(prompt.is_some()));
    if total_messages > MAX_KOBOLD_MESSAGES {
        return Err(ImportError::TooLarge);
    }
    let mut total_bytes = 0usize;
    let mut push_line = |lines: &mut Vec<Value>, text: &str| -> Result<(), ImportError> {
        let is_user = text.contains(INPUT);
        let speaker = if is_user { user.as_str() } else { character };
        let cleaned = text.replace(INPUT, "").replace(OUTPUT, "");
        let mes = cleaned.trim();
        total_bytes = total_bytes
            .saturating_add(speaker.len())
            .saturating_add(mes.len())
            .saturating_add(now.len())
            .saturating_add(PER_LINE_OVERHEAD);
        if total_bytes > MAX_KOBOLD_OUTPUT_BYTES {
            return Err(ImportError::TooLarge);
        }
        lines.push(json!({
            "name": speaker,
            "is_user": is_user,
            "mes": mes,
            "send_date": now,
            "extra": {},
        }));
        Ok(())
    };
    let mut lines = Vec::with_capacity(total_messages + 1);
    lines.push(header());
    if let Some(prompt) = prompt {
        push_line(&mut lines, &js_string(prompt))?;
    }
    for action in actions {
        push_line(&mut lines, &js_string(action))?;
    }
    Ok(lines)
}

/// `importRisuChat`: `role` tells the user's messages, `time` is when each
/// was sent, in milliseconds.
fn risu(data: &Value, names: Names<'_>, now: &str) -> Vec<Value> {
    let mut lines = vec![header()];
    let said = data.pointer("/data/message").and_then(Value::as_array);
    for msg in said.map(Vec::as_slice).unwrap_or_default() {
        let is_user = msg.get("role").and_then(Value::as_str) == Some("user");
        let fallback = if is_user { names.user } else { names.character };
        let name = msg
            .get("name")
            .filter(|name| !name.is_null())
            .cloned()
            .unwrap_or_else(|| fallback.into());
        let sent = msg.get("time").and_then(js_number).map_or_else(
            || now.to_owned(),
            |millis| Timestamp::from_unix_millis(millis).to_iso(),
        );
        let text = msg
            .get("data")
            .filter(|text| !text.is_null())
            .cloned()
            .unwrap_or_else(|| "".into());
        let mut line = message("", is_user, &sent, Some(&text));
        line["name"] = name;
        lines.push(line);
    }
    lines
}

/// The checks of the `jsonl` branch of `/api/chats/import`, then
/// `flattenChubChat`: every line that reads as JSON is written again, with a
/// `mes` or swipe that is an object holding `message` replaced by that
/// message. A line that does not read stays as it is.
fn flatten_chub(text: &str) -> Result<String, ImportError> {
    let first = text.split('\n').next().unwrap_or_default();
    let header: Value = serde_json::from_str(&mark(first))
        .map_err(|refused| ImportError::NotJson(refused.to_string()))?;
    if !["user_name", "name", "chat_metadata"]
        .iter()
        .any(|key| header.get(key).is_some())
    {
        return Err(ImportError::Unknown);
    }
    Ok(text
        .split('\n')
        .map(|line| match serde_json::from_str::<Value>(&mark(line)) {
            Ok(mut value) if truthy(&value) => {
                unwrap_texts(&mut value);
                unmark(&value.to_string()).into_owned()
            }
            _ => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn unwrap_texts(line: &mut Value) {
    let Some(fields) = line.as_object_mut() else {
        return;
    };
    if let Some(inner) = fields
        .get("mes")
        .and_then(|text| text.get("message"))
        .filter(|inner| truthy(inner))
        .cloned()
    {
        fields.insert("mes".to_owned(), inner);
    }
    if let Some(Value::Array(swipes)) = fields.get_mut("swipes") {
        for swipe in swipes {
            if let Some(inner) = swipe.get("message").filter(|inner| truthy(inner)) {
                *swipe = inner.clone();
            }
        }
    }
}

/// `String(value)` for the values a JSON file holds.
fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "null".to_owned(),
        other => other.to_string(),
    }
}

/// `Number(value)` as a whole number of milliseconds, for a number or a
/// string of digits.
fn js_number(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}
