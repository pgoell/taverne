use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use super::archive::{Archive, normalize};
use super::{Card, CardError};

/// A BYAF archive as SillyTavern's `ByafParser` reads it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/byaf.js>): the
/// first character of its manifest made a V2 card, that character's pictures,
/// its scenarios, and the scenarios' backgrounds.
#[derive(Debug)]
pub struct Byaf {
    pub card: Card,
    /// The character's `displayName`, which SillyTavern names the file after
    /// when it has one.
    pub display_name: Option<String>,
    /// The character's pictures, the first of them the card's own; empty when
    /// the archive holds none.
    pub images: Vec<Image>,
    /// The scenarios as their files hold them, one chat each.
    pub scenarios: Vec<Value>,
    /// The scenarios' background pictures, each one once.
    pub backgrounds: Vec<Background>,
}

/// One of the character's pictures.
#[derive(Debug)]
pub struct Image {
    pub file_name: String,
    pub label: String,
    pub bytes: Vec<u8>,
}

/// A background picture, and the archive paths of every scenario that shows
/// it.
#[derive(Debug)]
pub struct Background {
    pub bytes: Vec<u8>,
    pub paths: Vec<String>,
}

/// Reads a BYAF archive. Fails when it holds no manifest, the manifest names
/// no character, or a path in it climbs out of the archive.
pub fn read(bytes: &[u8]) -> Result<Byaf, CardError> {
    let mut archive = Archive::open(bytes)?;
    let manifest =
        json_file(&mut archive, "manifest.json")?.ok_or(CardError::Lacks("manifest.json"))?;
    let character_path = manifest
        .get("characters")
        .and_then(Value::as_array)
        .and_then(|listed| listed.first())
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .ok_or(CardError::Invalid("the BYAF manifest names no character"))?
        .to_owned();
    let character =
        json_file(&mut archive, &character_path)?.ok_or(CardError::Lacks("character file"))?;
    let scenarios = scenarios(&mut archive, &manifest)?;
    let images = images(&mut archive, &character, &character_path)?;
    let backgrounds = backgrounds(&mut archive, &scenarios)?;
    let display_name = text(&character, "displayName");
    Ok(Byaf {
        card: card(&manifest, &character, &scenarios),
        display_name: (!display_name.is_empty()).then_some(display_name),
        images,
        scenarios,
        backgrounds,
    })
}

impl Byaf {
    /// Which of [`Self::backgrounds`] `scenario` shows.
    pub fn background_of(&self, scenario: &Value) -> Option<usize> {
        let path = text(scenario, "backgroundImage");
        self.backgrounds
            .iter()
            .position(|background| background.paths.contains(&path))
    }
}

fn json_file(archive: &mut Archive<'_>, path: &str) -> Result<Option<Value>, CardError> {
    archive
        .ending(path)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(CardError::from))
        .transpose()
}

fn scenarios(archive: &mut Archive<'_>, manifest: &Value) -> Result<Vec<Value>, CardError> {
    let mut found = Vec::new();
    for path in strings(manifest.get("scenarios")) {
        let Some(bytes) = archive.ending(&path)? else {
            continue;
        };
        if let Ok(scenario) = serde_json::from_slice(&bytes) {
            found.push(scenario);
        }
    }
    if found.is_empty() {
        found.push(json!({}));
    }
    Ok(found)
}

fn images(
    archive: &mut Archive<'_>,
    character: &Value,
    character_path: &str,
) -> Result<Vec<Image>, CardError> {
    let folder = character_path
        .rsplit_once('/')
        .map_or("", |(folder, _)| folder);
    let mut found = Vec::new();
    for image in character
        .get("images")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let path = text(image, "path");
        if path.is_empty() {
            continue;
        }
        let joined = normalize(&format!("{folder}/{path}"))?;
        let Some(bytes) = archive.ending(&joined)? else {
            continue;
        };
        found.push(Image {
            file_name: path.rsplit('/').next().unwrap_or_default().to_owned(),
            label: text(image, "label"),
            bytes,
        });
    }
    Ok(found)
}

fn backgrounds(
    archive: &mut Archive<'_>,
    scenarios: &[Value],
) -> Result<Vec<Background>, CardError> {
    let mut found: Vec<Background> = Vec::new();
    for scenario in scenarios {
        let path = text(scenario, "backgroundImage");
        if path.is_empty() {
            continue;
        }
        let Some(bytes) = archive.ending(&path)? else {
            continue;
        };
        match found.iter_mut().find(|known| known.bytes == bytes) {
            Some(known) => known.paths.push(path),
            None => found.push(Background {
                bytes,
                paths: vec![path],
            }),
        }
    }
    Ok(found)
}

/// The V2 card `getCharacterCard` builds, read as SillyTavern's `readFromV2`
/// reads it.
fn card(manifest: &Value, character: &Value, scenarios: &[Value]) -> Card {
    let first = scenarios.first().unwrap_or(&Value::Null);
    let name = Some(text(character, "name"))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| text(character, "displayName"));
    let display_name = text(character, "displayName");
    let mut extensions = Map::new();
    if !display_name.is_empty() {
        extensions.insert("display_name".to_owned(), display_name.into());
    }
    let nsfw = character.get("isNSFW").is_some_and(truthy);
    let raw = json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "data": {
            "name": name,
            "description": macros(character.get("persona")),
            "personality": "",
            "scenario": macros(first.get("narrative")),
            "first_mes": macros(first_message(first)),
            "mes_example": examples(first.get("exampleMessages")),
            "creator_notes": text(manifest.get("author").unwrap_or(&Value::Null), "backyardURL"),
            "system_prompt": macros(first.get("formattingInstructions")),
            "post_history_instructions": "",
            "alternate_greetings": greetings(scenarios),
            "character_book": book(character.get("loreItems")),
            "tags": if nsfw { vec!["nsfw"] } else { Vec::new() },
            "creator": text(manifest.get("author").unwrap_or(&Value::Null), "name"),
            "character_version": "",
            "extensions": extensions,
        },
    });
    Card::from_value(&raw)
}

fn first_message(scenario: &Value) -> Option<&Value> {
    scenario.pointer("/firstMessages/0/text")
}

fn greetings(scenarios: &[Value]) -> Vec<String> {
    let opening = scenarios.first().and_then(first_message);
    let mut found: Vec<String> = Vec::new();
    for scenario in scenarios.iter().skip(1) {
        let Some(message) = first_message(scenario).filter(|message| truthy(message)) else {
            continue;
        };
        if Some(message) == opening {
            continue;
        }
        let greeting = macros(Some(message));
        if !found.contains(&greeting) {
            found.push(greeting);
        }
    }
    found
}

fn book(items: Option<&Value>) -> Value {
    let Some(items) = items
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
    else {
        return Value::Null;
    };
    let entries: Vec<Value> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| truthy(item))
        .map(|(order, item)| {
            let keys: Vec<String> = macros(item.get("key"))
                .split(',')
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
                .collect();
            json!({
                "keys": keys,
                "content": macros(item.get("value")),
                "extensions": {},
                "enabled": true,
                "insertion_order": order,
            })
        })
        .collect();
    json!({"entries": entries, "extensions": {}})
}

/// The example messages, each behind a `<START>` line, as
/// `formatExampleMessages` joins them.
fn examples(listed: Option<&Value>) -> String {
    let mut out = String::new();
    for example in listed.and_then(Value::as_array).into_iter().flatten() {
        let Some(said) = example.get("text").filter(|said| truthy(said)) else {
            continue;
        };
        out.push_str("<START>\n");
        out.push_str(&macros(Some(said)));
        out.push('\n');
    }
    out.trim_end().to_owned()
}

/// BYAF's `#{user}:`, `#{character}:`, `{character}` and `{user}` as
/// SillyTavern's macros, as `ByafParser.replaceMacros` turns them.
pub fn macros(value: Option<&Value>) -> String {
    static SPEAKERS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)#\{(user|character)\}:").expect("a valid pattern"));
    static NAMES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\{(user|character)\}(\}?)").expect("a valid pattern"));
    let text = value
        .filter(|value| truthy(value))
        .map_or_else(String::new, js_string);
    let spoken = SPEAKERS.replace_all(&text, |found: &Captures<'_>| {
        format!("{}:", macro_for(&found[1]))
    });
    NAMES
        .replace_all(&spoken, |found: &Captures<'_>| {
            if found[2].is_empty() {
                macro_for(&found[1]).to_owned()
            } else {
                found[0].to_owned()
            }
        })
        .into_owned()
}

fn macro_for(speaker: &str) -> &'static str {
    if speaker.eq_ignore_ascii_case("user") {
        "{{user}}"
    } else {
        "{{char}}"
    }
}

fn js_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Whether JavaScript takes `value` for true.
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|found| found != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// What a chat is opened with when the archive sets nothing, as
/// `getChatFromScenario` fills `byaf_model_settings`.
fn model_settings(scenario: &Value) -> Value {
    let or = |key: &str, default: Value| {
        scenario
            .get(key)
            .filter(|value| !value.is_null())
            .cloned()
            .unwrap_or(default)
    };
    json!({
        "model": or("model", json!("")),
        "temperature": or("temperature", json!(1.2)),
        "top_k": or("topK", json!(40)),
        "top_p": or("topP", json!(0.9)),
        "min_p": or("minP", json!(0.1)),
        "min_p_enabled": or("minPEnabled", json!(true)),
        "repeat_penalty": or("repeatPenalty", json!(1.05)),
        "repeat_penalty_tokens": or("repeatLastN", json!(256)),
        "by_prompt_template": or("promptTemplate", json!("general")),
        "grammar": or("grammar", Value::Null),
    })
}

/// The chat file SillyTavern's `getChatFromScenario` writes for `scenario`:
/// its header, the scenario's first message, then its messages, an AI
/// message with every output as a swipe. `background` is the path the
/// scenario's background was saved under, empty for none, and `now` the time
/// a scenario without messages starts at.
pub fn chat(scenario: &Value, user: &str, character: &str, background: &str, now: &str) -> String {
    let messages = scenario
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let started = messages
        .iter()
        .find_map(|message| message.get("createdAt").cloned())
        .unwrap_or_else(|| now.into());
    let mut metadata = json!({
        "scenario": scenario.get("narrative").and_then(Value::as_str).unwrap_or_default(),
        "mes_example": examples(scenario.get("exampleMessages")),
        "system_prompt": macros(scenario.get("formattingInstructions")),
        "mes_examples_optional": scenario.get("canDeleteExampleMessages").cloned().unwrap_or(false.into()),
        "byaf_model_settings": model_settings(scenario),
        "chat_backgrounds": [],
        "custom_background": "",
    });
    if !background.is_empty() {
        metadata["chat_backgrounds"] = json!([background]);
        metadata["custom_background"] =
            format!("url(\"{}\")", crate::format::card::encode_uri(background)).into();
    }
    let mut lines = vec![json!({
        "user_name": "unused",
        "character_name": "unused",
        "chat_metadata": metadata,
    })];
    if let Some(first) = first_message(scenario).filter(|first| truthy(first)) {
        lines
            .push(json!({"name": character, "is_user": false, "send_date": started, "mes": first}));
    }
    lines.extend(turns(&messages, user, character));
    lines
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn turns(messages: &[Value], user: &str, character: &str) -> Vec<Value> {
    let (people, ai): (Vec<&Value>, Vec<&Value>) = messages
        .iter()
        .partition(|message| message.get("type").and_then(Value::as_str) == Some("human"));
    let ai: Vec<&Value> = ai
        .into_iter()
        .filter(|message| message.get("type").and_then(Value::as_str) == Some("ai"))
        .collect();
    if people.len() == ai.len() {
        return people
            .iter()
            .zip(&ai)
            .flat_map(|(said, answer)| [spoken(said, user), answered(answer, character)])
            .collect();
    }
    messages
        .iter()
        .map(|message| {
            if message.get("type").and_then(Value::as_str) == Some("human") {
                spoken(message, user)
            } else {
                answered(message, character)
            }
        })
        .collect()
}

fn spoken(message: &Value, user: &str) -> Value {
    json!({
        "name": user,
        "is_user": true,
        "send_date": js_number(message.get("createdAt")),
        "mes": message.get("text"),
    })
}

fn answered(message: &Value, character: &str) -> Value {
    let outputs = message
        .get("outputs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let newest = outputs
        .iter()
        .reduce(|newest, output| {
            if stamp(newest) >= stamp(output) {
                newest
            } else {
                output
            }
        })
        .cloned()
        .unwrap_or(Value::Null);
    let swipes: Vec<Value> = outputs
        .iter()
        .map(|output| output.get("text").cloned().unwrap_or(Value::Null))
        .collect();
    let text = newest.get("text").cloned().unwrap_or(Value::Null);
    let chosen = swipes
        .iter()
        .position(|swipe| *swipe == text)
        .map_or(-1, |index| i64::try_from(index).unwrap_or(-1));
    json!({
        "name": character,
        "is_user": false,
        "send_date": js_number(newest.get("createdAt")),
        "mes": text,
        "swipes": swipes,
        "swipe_id": chosen,
    })
}

fn stamp(output: &Value) -> Option<jiff::Timestamp> {
    output
        .get("activeTimestamp")
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
}

/// JavaScript's `Number(value)` as `JSON.stringify` writes it: a number, or
/// `null` where JavaScript gets `NaN`, as it does for an ISO time.
fn js_number(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Number(number)) => Value::Number(number.clone()),
        Some(Value::String(text)) if text.trim().is_empty() => 0.into(),
        Some(Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map_or(Value::Null, Value::Number),
        Some(Value::Bool(flag)) => u8::from(*flag).into(),
        Some(Value::Null) => 0.into(),
        _ => Value::Null,
    }
}
