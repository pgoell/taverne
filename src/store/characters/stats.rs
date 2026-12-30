use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::format::chat::{self, is_truthy};
use crate::store::data_dir::{DataDir, DataDirError, Kind};

/// `new Date('9999-12-31T23:59:59.999Z').getTime()`, where SillyTavern starts
/// the search for a character's first chat.
const NO_CHAT_YET: i64 = 253_402_300_799_999;

/// The largest time a JavaScript `Date` holds, in milliseconds either side of
/// the epoch (<https://tc39.es/ecma262/#sec-time-values-and-time-range>).
const LARGEST_DATE: f64 = 8.64e15;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The patterns of `parseTimestamp` in SillyTavern's `src/endpoints/stats.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/stats.js>),
/// with JavaScript's ASCII `\d` and `\w` spelled out.
static ISO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?Z$")
        .expect("the pattern compiles")
});
static MERIDIEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([A-Za-z0-9_]+)\s([0-9]{1,2}),\s([0-9]{4})\s([0-9]{1,2}):([0-9]{1,2})(am|pm)")
        .expect("the pattern compiles")
});
static HUMANIZED: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        r"([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})@([0-9]{1,2})h([0-9]{1,2})m([0-9]{1,2})s([0-9]{1,3})ms",
        r"([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})@([0-9]{1,2})h([0-9]{1,2})m([0-9]{1,2})s",
        r"([0-9]{4})-([0-9]{1,2})-([0-9]{1,2}) @([0-9]{1,2})h ([0-9]{1,2})m ([0-9]{1,2})s ([0-9]{1,3})ms",
    ]
    .map(|pattern| Regex::new(pattern).expect("the pattern compiles"))
});

/// Why the stats could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum StatsError {
    #[error(transparent)]
    Data(#[from] DataDirError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// One character's usage, as SillyTavern keeps it in `stats.json`. A field
/// is `None` where the file holds no number, which is what JavaScript writes
/// for a `NaN`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Milliseconds spent generating the character's messages and swipes.
    #[serde(default, deserialize_with = "number")]
    pub total_gen_time: Option<i64>,
    #[serde(default, deserialize_with = "number")]
    pub user_word_count: Option<i64>,
    #[serde(default, deserialize_with = "number")]
    pub non_user_word_count: Option<i64>,
    /// The user's messages, each swipe of one counted as a message.
    #[serde(default, deserialize_with = "number")]
    pub user_msg_count: Option<i64>,
    /// The other messages, each swipe counted as a message.
    #[serde(default, deserialize_with = "number")]
    pub non_user_msg_count: Option<i64>,
    #[serde(default, deserialize_with = "number")]
    pub total_swipe_count: Option<i64>,
    /// The bytes of every chat file together.
    #[serde(default, deserialize_with = "number")]
    pub chat_size: Option<i64>,
    /// The last change of the newest chat file, in milliseconds since the
    /// Unix epoch; `0` without chats.
    #[serde(default, deserialize_with = "number")]
    pub date_last_chat: Option<i64>,
    /// When the user first wrote to the character, in milliseconds since the
    /// Unix epoch; 9999-12-31 without a message from the user.
    #[serde(default, deserialize_with = "number")]
    pub date_first_chat: Option<i64>,
}

/// The `stats.json` of the user folder: the usage of each character, by its
/// PNG's file name such as `Ada.png`, and when it was last written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub characters: Vec<(String, Usage)>,
    /// Milliseconds since the Unix epoch.
    pub timestamp: Option<i64>,
}

impl Stats {
    /// The stats the user folder holds. When there is no `stats.json`, or it
    /// holds no JSON object, they are worked out from the chats and written,
    /// as SillyTavern does at start.
    pub fn read(data: &DataDir) -> Result<Self, StatsError> {
        let path = data.stats();
        let text = match fs::read_to_string(&path) {
            Err(source) if source.kind() == io::ErrorKind::NotFound => None,
            Err(source) => return Err(StatsError::Io { path, source }),
            Ok(text) => Some(text),
        };
        match text.and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok()) {
            Some(keys) => Ok(Self::of(keys)),
            None => Self::recalculate(data, Timestamp::now().as_millisecond()),
        }
    }

    /// Works the stats out again from every chat of every character, as
    /// SillyTavern's `recreateStats` does, writes them over `stats.json` with
    /// `now` as their timestamp, and answers them.
    pub fn recalculate(data: &DataDir, now: i64) -> Result<Self, StatsError> {
        let mut characters = Vec::new();
        for card in data.cards()? {
            let Some(file) = card.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !file.ends_with(".png") {
                continue;
            }
            let folder = data.path(Kind::Chats).join(file.replacen(".png", "", 1));
            characters.push((file.to_owned(), usage(&folder)?));
        }
        let stats = Self {
            characters,
            timestamp: Some(now),
        };
        data.write(&data.stats(), &mut stats.render().as_bytes())?;
        Ok(stats)
    }

    /// The stats as SillyTavern writes them, `JSON.stringify(stats)`.
    pub fn render(&self) -> String {
        let mut keys = Map::new();
        for (file, usage) in &self.characters {
            keys.insert(
                file.clone(),
                serde_json::to_value(usage).expect("usage serializes"),
            );
        }
        keys.insert("timestamp".to_owned(), self.timestamp.into());
        Value::Object(keys).to_string()
    }

    fn of(mut keys: Map<String, Value>) -> Self {
        let timestamp = keys
            .shift_remove("timestamp")
            .and_then(|value| number(value).ok().flatten());
        let characters = keys
            .into_iter()
            .filter_map(|(file, value)| Some((file, serde_json::from_value(value).ok()?)))
            .collect();
        Self {
            characters,
            timestamp,
        }
    }
}

/// What one chat adds to its character's usage. `None` stands for
/// JavaScript's `NaN`, which spreads through every sum it enters.
struct Tally {
    gen_time: Option<i64>,
    user_words: i64,
    other_words: i64,
    user_messages: i64,
    other_messages: i64,
    swipes: i64,
    first: Option<i64>,
}

/// The usage of the chats in `folder`, as `calculateStats` works it out: the
/// files in name order, as Node's `readdirSync` lists them, and a message
/// whose text an earlier one of the character's chats held already counted
/// once.
fn usage(folder: &Path) -> Result<Usage, StatsError> {
    let mut usage = Usage {
        total_gen_time: Some(0),
        user_word_count: Some(0),
        non_user_word_count: Some(0),
        user_msg_count: Some(0),
        non_user_msg_count: Some(0),
        total_swipe_count: Some(0),
        chat_size: Some(0),
        date_last_chat: Some(0),
        date_first_chat: Some(NO_CHAT_YET),
    };
    let entries = match fs::read_dir(folder) {
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(usage),
        Err(source) => {
            return Err(StatsError::Io {
                path: folder.to_path_buf(),
                source,
            });
        }
        Ok(entries) => entries,
    };
    let mut files: Vec<PathBuf> = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(|source| StatsError::Io {
            path: folder.to_path_buf(),
            source,
        })?;
    files.sort();
    let mut seen = HashSet::new();
    let add = |field: &mut Option<i64>, by: Option<i64>| {
        *field = field.zip(by).map(|(sum, by)| sum + by);
    };
    for file in files {
        let text = fs::read(&file)
            .map(|raw| String::from_utf8_lossy(&raw).into_owned())
            .unwrap_or_default();
        let tally = tally(&text, &mut seen);
        add(&mut usage.total_gen_time, Some(tally.gen_time.unwrap_or(0)));
        add(&mut usage.user_word_count, Some(tally.user_words));
        add(&mut usage.non_user_word_count, Some(tally.other_words));
        add(&mut usage.user_msg_count, Some(tally.user_messages));
        add(&mut usage.non_user_msg_count, Some(tally.other_messages));
        add(&mut usage.total_swipe_count, Some(tally.swipes));
        let found = fs::metadata(&file).map_err(|source| StatsError::Io {
            path: file.clone(),
            source,
        })?;
        add(
            &mut usage.chat_size,
            Some(i64::try_from(found.len()).unwrap_or(i64::MAX)),
        );
        let changed = found
            .modified()
            .ok()
            .and_then(|when| when.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            });
        usage.date_last_chat = usage.date_last_chat.map(|last| last.max(changed));
        usage.date_first_chat = usage
            .date_first_chat
            .zip(tally.first)
            .map(|(one, other)| one.min(other));
    }
    Ok(usage)
}

/// `calculateTotalGenTimeAndWordCount` over the text of one chat file.
fn tally(text: &str, seen: &mut HashSet<[u8; 32]>) -> Tally {
    let mut tally = Tally {
        gen_time: Some(0),
        user_words: 0,
        other_words: 0,
        user_messages: 0,
        other_messages: 0,
        swipes: 0,
        first: Some(NO_CHAT_YET),
    };
    for line in chat::parse(text) {
        if let Value::Object(fields) = line {
            count(&fields, seen, &mut tally);
        }
    }
    tally
}

/// What one line adds. Returns early where the JavaScript throws, which its
/// `try` turns into skipping the rest of the line.
/// `seen` holds the SHA-256 of each message text counted so far.
fn count(line: &Map<String, Value>, seen: &mut HashSet<[u8; 32]>, tally: &mut Tally) -> Option<()> {
    let truthy = |key: &str| line.get(key).is_some_and(is_truthy);
    let mes = if truthy("mes") {
        let text = line.get("mes")?.as_str()?;
        if !seen.insert(Sha256::digest(text.as_bytes()).into()) {
            return Some(());
        }
        Some(text)
    } else {
        None
    };
    let swipes = line.get("swipes").and_then(Value::as_array);
    if truthy("gen_started") && truthy("gen_finished") {
        let spent = gen_time(line.get("gen_started")?, line.get("gen_finished")?);
        tally.gen_time = sum(tally.gen_time, spent);
        if let Some(swipes) = swipes.filter(|_| !truthy("swipe_info")) {
            let estimate = spent.map(|spent| spent * i64::try_from(swipes.len()).unwrap_or(0));
            tally.gen_time = sum(tally.gen_time, estimate);
        }
    }
    let user = truthy("is_user");
    let mut said = |words: i64| {
        if user {
            tally.user_words += words;
            tally.user_messages += 1;
        } else {
            tally.other_words += words;
            tally.other_messages += 1;
        }
    };
    if let Some(text) = mes {
        said(words(text));
    }
    if let Some(swipes) = swipes.filter(|swipes| swipes.len() > 1) {
        tally.swipes += i64::try_from(swipes.len() - 1).unwrap_or(0);
        for swipe in &swipes[1..] {
            said(words(swipe.as_str()?));
        }
    }
    let info = line.get("swipe_info").and_then(Value::as_array);
    if let Some(info) = info.filter(|info| info.len() > 1) {
        for swipe in &info[1..] {
            if swipe.is_null() {
                return None;
            }
            let at = |key: &str| swipe.get(key).filter(|value| is_truthy(value));
            if let (Some(started), Some(finished)) = (at("gen_started"), at("gen_finished")) {
                tally.gen_time = sum(tally.gen_time, gen_time(started, finished));
            }
        }
    }
    if user {
        let sent = parse_timestamp(line.get("send_date").unwrap_or(&Value::Null))?;
        tally.first = tally.first.zip(sent).map(|(one, other)| one.min(other));
    }
    Some(())
}

fn sum(one: Option<i64>, other: Option<i64>) -> Option<i64> {
    one.zip(other).map(|(one, other)| one + other)
}

/// `str.match(/\b\w+\b/g).length`: the runs of ASCII letters, digits and
/// underscores, which is all JavaScript's `\w` takes without the `u` flag.
fn words(text: &str) -> i64 {
    let runs = text
        .split(|letter: char| !(letter.is_ascii_alphanumeric() || letter == '_'))
        .filter(|run| !run.is_empty())
        .count();
    i64::try_from(runs).unwrap_or(i64::MAX)
}

/// `new Date(finished) - new Date(started)`.
fn gen_time(started: &Value, finished: &Value) -> Option<i64> {
    Some(date(finished)? - date(started)?)
}

/// `new Date(value).getTime()` for the values a chat holds there: a number of
/// milliseconds or an ISO string. Anything else reads as `NaN`.
fn date(value: &Value) -> Option<i64> {
    match value {
        Value::Number(millis) => clip(millis.as_f64()?),
        Value::String(text) => Some(text.parse::<Timestamp>().ok()?.as_millisecond()),
        _ => None,
    }
}

/// JavaScript's `TimeClip`: whole milliseconds, `NaN` outside a `Date`'s range.
fn clip(millis: f64) -> Option<i64> {
    (millis.is_finite() && millis.abs() <= LARGEST_DATE).then(|| millis.trunc() as i64)
}

/// `parseTimestamp` of SillyTavern's `src/endpoints/stats.js`. The outer
/// `None` is where it throws, for a value neither text nor a number; the inner
/// one is its `NaN`.
fn parse_timestamp(value: &Value) -> Option<Option<i64>> {
    if !is_truthy(value) {
        return Some(Some(0));
    }
    let text = match value {
        Value::Number(number) => return Some(unix(number.as_f64()?)),
        Value::String(text) => text,
        _ => return None,
    };
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(unix(text.parse().ok()?));
    }
    if ISO.is_match(text) {
        return Some(text.parse::<Timestamp>().ok().map(|at| at.as_millisecond()));
    }
    if let Some(found) = MERIDIEM.captures(text) {
        return Some(meridiem(&found));
    }
    for pattern in HUMANIZED.iter() {
        if let Some(found) = pattern.captures(text) {
            return Some(humanized(&found));
        }
    }
    Some(Some(0))
}

fn unix(millis: f64) -> Option<i64> {
    if millis.is_finite() && millis >= 0.0 {
        clip(millis)
    } else {
        Some(0)
    }
}

/// `June 19, 2023 2:20pm`, which SillyTavern turns into `2023-6-19T14:20:00`.
/// Node reads that in the server's local time when the month has two digits,
/// and as `NaN` when it has one, since only the padded form is the date time
/// string format (<https://tc39.es/ecma262/#sec-date-time-string-format>).
fn meridiem(found: &regex::Captures<'_>) -> Option<i64> {
    let field = |at: usize| found.get(at).map_or("", |part| part.as_str());
    let month = MONTHS.iter().position(|name| *name == field(1))? + 1;
    if month < 10 {
        return None;
    }
    let hour = field(4).parse::<i8>().ok()? % 12
        + if field(6).eq_ignore_ascii_case("pm") {
            12
        } else {
            0
        };
    let civil = DateTime::new(
        field(3).parse().ok()?,
        i8::try_from(month).ok()?,
        field(2).parse().ok()?,
        hour,
        field(5).parse().ok()?,
        0,
        0,
    )
    .ok()?;
    Some(
        TimeZone::system()
            .to_timestamp(civil)
            .ok()?
            .as_millisecond(),
    )
}

/// SillyTavern's humanized `2024-07-12@01h31m37s123ms` and its older forms,
/// read as UTC.
fn humanized(found: &regex::Captures<'_>) -> Option<i64> {
    let field = |at: usize| found.get(at).map_or("", |part| part.as_str());
    let millis = found
        .get(7)
        .map_or(Some(0), |part| part.as_str().parse::<i32>().ok())?;
    let civil = DateTime::new(
        field(1).parse().ok()?,
        field(2).parse().ok()?,
        field(3).parse().ok()?,
        field(4).parse().ok()?,
        field(5).parse().ok()?,
        field(6).parse().ok()?,
        millis * 1_000_000,
    )
    .ok()?;
    Some(TimeZone::UTC.to_timestamp(civil).ok()?.as_millisecond())
}

fn number<'de, D: Deserializer<'de>>(raw: D) -> Result<Option<i64>, D::Error> {
    let value = Option::<Value>::deserialize(raw)?;
    Ok(value.and_then(|value| value.as_i64().or_else(|| clip(value.as_f64()?))))
}
