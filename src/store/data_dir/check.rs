use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::format::card::{self, CardError};
use crate::format::chat;
use crate::store::data_dir::{DataDir, Kind};

/// What the files of a kind hold, and so what reading one proves.
#[derive(Clone, Copy)]
enum Shape {
    Card,
    Chat,
    Json,
}

impl Shape {
    fn extension(self) -> &'static str {
        match self {
            Self::Card => "png",
            Self::Chat => "jsonl",
            Self::Json => "json",
        }
    }
}

/// Every kind the code reads, in the order a report names them.
const KINDS: [(Kind, Shape); 12] = [
    (Kind::Characters, Shape::Card),
    (Kind::Chats, Shape::Chat),
    (Kind::GroupChats, Shape::Chat),
    (Kind::Worlds, Shape::Json),
    (Kind::NovelAiSettings, Shape::Json),
    (Kind::KoboldAiSettings, Shape::Json),
    (Kind::OpenAiSettings, Shape::Json),
    (Kind::TextGenSettings, Shape::Json),
    (Kind::Instruct, Shape::Json),
    (Kind::Context, Shape::Json),
    (Kind::Sysprompt, Shape::Json),
    (Kind::Reasoning, Shape::Json),
];

/// Why a file failed. Each one says what the file is not, never what it holds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Reason {
    Unreadable,
    NotPng,
    Truncated,
    Checksum,
    NoCard,
    NotBase64,
    NotCardJson,
    NotUtf8,
    NotJson,
    Changes,
}

impl Reason {
    fn said(self) -> &'static str {
        match self {
            Self::Unreadable => "cannot be read",
            Self::NotPng => "not a PNG file",
            Self::Truncated => "ends inside a PNG chunk",
            Self::Checksum => "fails a PNG checksum",
            Self::NoCard => "holds no character card",
            Self::NotBase64 => "the card is not base64",
            Self::NotCardJson => "the card is not JSON",
            Self::NotUtf8 => "not UTF-8",
            Self::NotJson => "not JSON",
            Self::Changes => "changes when written",
        }
    }
}

impl From<&CardError> for Reason {
    fn from(error: &CardError) -> Self {
        match error {
            CardError::NotPng => Self::NotPng,
            CardError::Truncated => Self::Truncated,
            CardError::Checksum => Self::Checksum,
            CardError::NoCard
            | CardError::Archive(_)
            | CardError::Outside(_)
            | CardError::TooLarge(_)
            | CardError::Lacks(_)
            | CardError::Invalid(_) => Self::NoCard,
            CardError::Base64(_) => Self::NotBase64,
            CardError::Json(_) => Self::NotCardJson,
        }
    }
}

struct Tally {
    kind: Kind,
    files: usize,
    failed: BTreeMap<Reason, Vec<String>>,
}

impl Tally {
    fn failures(&self) -> usize {
        self.failed.values().map(Vec::len).sum()
    }
}

/// What a run of [`check`] found: how many files of each kind it read, and how
/// many failed for each reason.
pub struct Report {
    kinds: Vec<Tally>,
}

impl Report {
    /// Whether a file failed its check.
    pub fn failed(&self) -> bool {
        self.kinds.iter().any(|tally| !tally.failed.is_empty())
    }

    /// The counts: a line per kind, a line per failure reason under it, and the
    /// totals last. With `names`, every failure also lists its files by their
    /// path under the user folder. Nothing a file holds is ever written.
    pub fn render(&self, names: bool) -> String {
        let mut lines = Vec::new();
        for tally in &self.kinds {
            lines.push(format!(
                "{}: {} checked, {} failed",
                tally.kind.folder(),
                tally.files,
                tally.failures()
            ));
            for (reason, paths) in &tally.failed {
                lines.push(format!("  {}: {}", reason.said(), paths.len()));
                if names {
                    lines.extend(paths.iter().map(|path| format!("    {path}")));
                }
            }
        }
        lines.push(format!(
            "{} checked, {} failed",
            self.kinds.iter().map(|tally| tally.files).sum::<usize>(),
            self.kinds.iter().map(Tally::failures).sum::<usize>()
        ));
        lines.join("\n") + "\n"
    }
}

/// Reads every card, chat, world and preset of `data` and answers what it
/// found. A file passes when the code reads it and gives it back unchanged: a
/// card when writing it back holds the same card, a chat when rendering what
/// was parsed is the stored text, a world or preset when it is JSON. A folder
/// that is not there holds no file and fails nothing. Opens no file for
/// writing.
pub fn check(data: &DataDir) -> Report {
    Report {
        kinds: KINDS
            .iter()
            .map(|&(kind, shape)| tally(data, kind, shape))
            .collect(),
    }
}

fn tally(data: &DataDir, kind: Kind, shape: Shape) -> Tally {
    let mut failed: BTreeMap<Reason, Vec<String>> = BTreeMap::new();
    let Ok(paths) = data.files(kind, shape.extension()) else {
        failed.insert(Reason::Unreadable, vec![kind.folder().to_owned()]);
        return Tally {
            kind,
            files: 0,
            failed,
        };
    };
    for path in &paths {
        if let Some(reason) = reason(path, shape) {
            failed.entry(reason).or_default().push(under(data, path));
        }
    }
    Tally {
        kind,
        files: paths.len(),
        failed,
    }
}

fn under(data: &DataDir, path: &Path) -> String {
    path.strip_prefix(data.user())
        .unwrap_or(path)
        .display()
        .to_string()
}

fn reason(path: &Path, shape: Shape) -> Option<Reason> {
    let Ok(bytes) = fs::read(path) else {
        return Some(Reason::Unreadable);
    };
    match shape {
        Shape::Card => card_reason(&bytes),
        Shape::Chat => chat_reason(&bytes),
        Shape::Json => serde_json::from_slice::<Value>(&bytes)
            .err()
            .map(|_| Reason::NotJson),
    }
}

fn card_reason(png: &[u8]) -> Option<Reason> {
    match kept(png) {
        Ok(same) => (!same).then_some(Reason::Changes),
        Err(error) => Some(Reason::from(&error)),
    }
}

/// Whether writing the card of `png` back into it and reading it again gives
/// the same card.
fn kept(png: &[u8]) -> Result<bool, CardError> {
    let card = card::read(png)?;
    let written = card::write(png, &card)?;
    Ok(card::read(&written)? == card)
}

fn chat_reason(jsonl: &[u8]) -> Option<Reason> {
    let Ok(stored) = str::from_utf8(jsonl) else {
        return Some(Reason::NotUtf8);
    };
    (chat::render(&chat::parse(stored)) != stored).then_some(Reason::Changes)
}
