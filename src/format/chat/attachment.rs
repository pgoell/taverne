use serde_json::{Map, Value, json};

/// What kind of media a message carries: `MEDIA_TYPE` of SillyTavern's
/// `public/scripts/constants.js`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

impl MediaKind {
    /// The `type` a media entry carries.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
        }
    }

    fn of_name(name: &str) -> Option<Self> {
        match name {
            "image" => Some(Self::Image),
            "video" => Some(Self::Video),
            "audio" => Some(Self::Audio),
            _ => None,
        }
    }
}

/// A picture, video or sound a message carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Media {
    /// Where the file is served, `/user/images/<folder>/<file>` for an upload.
    pub url: String,
    pub kind: MediaKind,
}

/// A file a message carries, whose text goes into the prompt ahead of the
/// message's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Where the file is served, `/user/files/<file>` for an upload.
    pub url: String,
    /// The name the file had where it came from, which is what is shown.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// When it was attached, in milliseconds since the Unix epoch.
    pub created: i64,
    /// The text SillyTavern kept beside the file, which stands in for the
    /// file's own when it is there.
    pub text: Option<String>,
}

/// The media and files of a message.
///
/// Reads the keys SillyTavern 1.19.0 writes, `extra.media` and `extra.files`,
/// and the single-file keys older releases wrote, `extra.image`,
/// `extra.video` and `extra.file`, where the array is missing. Media whose
/// `extra.inline_image` is `false` was captioned instead and is not sent to
/// the model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attachments {
    pub media: Vec<Media>,
    pub files: Vec<File>,
    /// Whether the media goes to the model, which `inline_image` decides.
    pub inline: bool,
}

impl Attachments {
    /// What `extra` holds.
    #[must_use]
    pub fn read(extra: &Map<String, Value>) -> Self {
        let media = match extra.get("media") {
            Some(Value::Array(entries)) => entries.iter().filter_map(media).collect(),
            _ => [("image", MediaKind::Image), ("video", MediaKind::Video)]
                .into_iter()
                .filter_map(|(key, kind)| {
                    let url = extra.get(key)?.as_str().filter(|url| !url.is_empty())?;
                    Some(Media {
                        url: url.to_owned(),
                        kind,
                    })
                })
                .collect(),
        };
        let files = match extra.get("files") {
            Some(Value::Array(entries)) => entries.iter().filter_map(file).collect(),
            _ => extra.get("file").and_then(file).into_iter().collect(),
        };
        Self {
            media,
            files,
            inline: extra.get("inline_image") != Some(&Value::Bool(false)),
        }
    }

    /// Whether the message carries nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.media.is_empty() && self.files.is_empty()
    }

    /// Writes the attachments into `extra` as SillyTavern 1.19.0's
    /// `public/scripts/chats.js` does: each medium as `{url, type}` in
    /// `media` with `inline_image` set, each file as `{url, size, name,
    /// created}` in `files`.
    pub fn write(&self, extra: &mut Map<String, Value>) {
        if !self.media.is_empty() {
            let entries = self
                .media
                .iter()
                .map(|media| json!({"url": media.url, "type": media.kind.as_str()}))
                .collect();
            extra.insert("media".to_owned(), Value::Array(entries));
            extra.insert("inline_image".to_owned(), Value::Bool(self.inline));
        }
        if !self.files.is_empty() {
            let entries = self
                .files
                .iter()
                .map(|file| {
                    json!({
                        "url": file.url,
                        "size": file.size,
                        "name": file.name,
                        "created": file.created,
                    })
                })
                .collect();
            extra.insert("files".to_owned(), Value::Array(entries));
        }
    }
}

/// A media entry. One with no `type` is a picture, as SillyTavern reads it.
fn media(entry: &Value) -> Option<Media> {
    let url = entry.get("url")?.as_str().filter(|url| !url.is_empty())?;
    let kind = match entry.get("type").and_then(Value::as_str) {
        None => MediaKind::Image,
        Some(name) => MediaKind::of_name(name)?,
    };
    Some(Media {
        url: url.to_owned(),
        kind,
    })
}

fn file(entry: &Value) -> Option<File> {
    let url = entry.get("url")?.as_str().filter(|url| !url.is_empty())?;
    let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    Some(File {
        url: url.to_owned(),
        name: text("name").unwrap_or_default(),
        size: entry
            .get("size")
            .and_then(Value::as_u64)
            .unwrap_or_default(),
        created: entry
            .get("created")
            .and_then(Value::as_i64)
            .unwrap_or_default(),
        text: text("text").filter(|text| !text.is_empty()),
    })
}
