use std::fs::{self, File, Metadata};
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value};

use crate::format::chat::{self, Timestamp, is_truthy};

/// What `getChatInfo` shows for a file of no length at all.
const EMPTY_CHAT: &str = "[The chat is empty]";
/// What it shows for a last line that carries no text, or none it can read.
const EMPTY_MESSAGE: &str = "[The message is empty]";

/// The keys whose presence tells `getChatInfo` that a last line is a chat line
/// rather than the tail of a broken write.
const KNOWN: [&str; 3] = ["name", "character_name", "chat_metadata"];

/// What SillyTavern tells its UI about one chat file, as `getChatInfo` fills
/// its `ChatInfo`
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L387>).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatInfo {
    /// The file name without `.jsonl`, which is what every other operation
    /// here names the chat by.
    pub file_id: String,
    /// The file name, `.jsonl` and all.
    pub file_name: String,
    /// The file's length, as the `bytes` package formats it: `1.21KB`.
    pub file_size: String,
    /// How many lines the file holds beyond the header.
    pub chat_items: usize,
    /// The text of the last message, or one of SillyTavern's own stand-ins for
    /// a chat that holds no message or whose last line it cannot read.
    ///
    /// A chat that held a lone surrogate escape carries it in the private form
    /// [`chat::parse`] gave it, as [`crate::format::chat::Message::text`] does.
    pub mes: String,
    /// The `send_date` of the last message, in whichever form the file holds
    /// it, or the file's own last change as an ISO string when the message
    /// names no date. A last change before 1970 reads as the Unix epoch.
    pub last_mes: Value,
}

impl ChatInfo {
    /// Reads the chat file at `path` the way `getChatInfo` reads it.
    pub fn read(path: &Path) -> io::Result<Self> {
        let found = fs::metadata(path)?;
        let raw = if found.len() == 0 {
            Vec::new()
        } else {
            fs::read(path)?
        };
        Ok(Self::of(path, &found, &String::from_utf8_lossy(&raw)))
    }

    /// What [`Self::read`] gives for the file at `path` that `found` describes
    /// and that holds `text`, for a caller that has read the file already.
    pub fn of(path: &Path, found: &Metadata, text: &str) -> Self {
        let mut info = Self {
            file_id: part(path.file_stem()),
            file_name: part(path.file_name()),
            file_size: format_bytes(found.len()),
            chat_items: 0,
            mes: EMPTY_CHAT.to_owned(),
            last_mes: Value::String(changed(found).to_iso()),
        };
        let read = lines(text);
        if let Some(last) = read.last().filter(|line| !line.is_empty()) {
            fill(&mut info, read.len(), last);
        }
        info
    }
}

/// Takes the counts and the preview off the last line. A line that is no chat
/// line leaves out both the header and itself, so that an otherwise sound chat
/// still shows up in the list.
fn fill(info: &mut ChatInfo, items: usize, last: &str) {
    let line = chat::parse(last).into_iter().next();
    let known = line.as_ref().and_then(Value::as_object).filter(|fields| {
        KNOWN
            .iter()
            .any(|key| fields.get(*key).is_some_and(is_truthy))
    });
    let Some(fields) = known else {
        info.chat_items = items.saturating_sub(2);
        info.mes = EMPTY_MESSAGE.to_owned();
        return;
    };
    info.chat_items = items - 1;
    info.mes = text_of(fields).unwrap_or(EMPTY_MESSAGE).to_owned();
    if let Some(sent) = fields.get("send_date").filter(|value| is_truthy(value)) {
        info.last_mes = sent.clone();
    }
}

fn text_of(fields: &Map<String, Value>) -> Option<&str> {
    fields
        .get("mes")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// Whether the file at `path` still holds the chat that `slug` was read from,
/// as SillyTavern's `checkChatIntegrity` decides it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/endpoints/chats.js#L321>).
///
/// A file that is not there or holds nothing is intact, since a save loses
/// nothing. A first line that is no JSON object is not, so that overwriting a
/// broken or half-written file takes [`super::Overwrite::Forced`]. A header
/// that names no integrity is intact, which is how a chat written before
/// SillyTavern had the check still saves.
pub(super) fn intact(path: &Path, slug: &Value) -> io::Result<bool> {
    let found = match fs::metadata(path) {
        Ok(found) => found,
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(source) => return Err(source),
    };
    if found.len() == 0 {
        return Ok(true);
    }
    let first = first_line(path)?;
    let line = chat::parse(first.trim_start_matches('\u{feff}'))
        .into_iter()
        .next();
    let Some(header) = line.as_ref().and_then(Value::as_object) else {
        return Ok(false);
    };
    let stored = header
        .get("chat_metadata")
        .and_then(Value::as_object)
        .and_then(|metadata| metadata.get("integrity"))
        .filter(|value| is_truthy(value));
    Ok(stored.is_none_or(|stored| stored == slug))
}

/// The first line of `path`, as `readFirstLine` reads it: up to the first
/// newline, with a CR before it dropped. Bytes that are no UTF-8 read as the
/// replacement character, which is what Node's utf8 decoder gives them.
fn first_line(path: &Path) -> io::Result<String> {
    let mut read = BufReader::new(File::open(path)?);
    let mut raw = Vec::new();
    read.read_until(b'\n', &mut raw)?;
    if raw.last() == Some(&b'\n') {
        raw.pop();
    }
    if raw.last() == Some(&b'\r') {
        raw.pop();
    }
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// The lines Node's `readline` emits for `text` with `crlfDelay: Infinity`: a
/// CR before a newline belongs to the break, and one newline at the end closes
/// the last line rather than opening an empty one.
fn lines(text: &str) -> Vec<&str> {
    let mut read: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if text.ends_with('\n') {
        read.pop();
    }
    read
}

fn part(name: Option<&std::ffi::OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// The file's last change, as `stats.mtimeMs` rounded to whole milliseconds.
fn changed(found: &Metadata) -> Timestamp {
    let millis = found
        .modified()
        .ok()
        .and_then(|when| when.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from((since.as_nanos() + 500_000) / 1_000_000).ok());
    Timestamp::from_unix_millis(millis.unwrap_or_default())
}

const KB: u64 = 1 << 10;
const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;
const TB: u64 = 1 << 40;
const PB: u64 = 1 << 50;

/// A length as SillyTavern's `formatBytes` writes it, which is `bytes.format`
/// with its defaults (<https://www.npmjs.com/package/bytes>): the largest
/// binary unit the length reaches, two decimals rounded half up, the trailing
/// zeros of the fraction dropped, and no space before the unit.
fn format_bytes(size: u64) -> String {
    let (unit, scale) = match size {
        _ if size >= PB => ("PB", PB),
        _ if size >= TB => ("TB", TB),
        _ if size >= GB => ("GB", GB),
        _ if size >= MB => ("MB", MB),
        _ if size >= KB => ("KB", KB),
        _ => ("B", 1),
    };
    let hundredths = (u128::from(size) * 100 + u128::from(scale) / 2) / u128::from(scale);
    let whole = hundredths / 100;
    let fraction = format!("{:02}", hundredths % 100);
    match fraction.trim_end_matches('0') {
        "" => format!("{whole}{unit}"),
        kept => format!("{whole}.{kept}{unit}"),
    }
}
