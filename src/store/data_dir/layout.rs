use sha2::{Digest, Sha256};

/// A folder of the user folder, with the name SillyTavern gives it. The list
/// follows `USER_DIRECTORY_TEMPLATE` in SillyTavern's `src/users.js`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/src/users.js>).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Kind {
    Thumbnails,
    ThumbnailsBg,
    ThumbnailsAvatar,
    ThumbnailsPersona,
    Worlds,
    User,
    UserAvatars,
    UserImages,
    Groups,
    GroupChats,
    Chats,
    Characters,
    Backgrounds,
    NovelAiSettings,
    KoboldAiSettings,
    OpenAiSettings,
    TextGenSettings,
    Themes,
    MovingUi,
    Extensions,
    Instruct,
    Context,
    QuickReplies,
    Assets,
    UserWorkflows,
    UserFiles,
    Vectors,
    Backups,
    Sysprompt,
    Reasoning,
}

impl Kind {
    /// Every kind, in the order SillyTavern lists them.
    pub const ALL: [Self; 30] = [
        Self::Thumbnails,
        Self::ThumbnailsBg,
        Self::ThumbnailsAvatar,
        Self::ThumbnailsPersona,
        Self::Worlds,
        Self::User,
        Self::UserAvatars,
        Self::UserImages,
        Self::Groups,
        Self::GroupChats,
        Self::Chats,
        Self::Characters,
        Self::Backgrounds,
        Self::NovelAiSettings,
        Self::KoboldAiSettings,
        Self::OpenAiSettings,
        Self::TextGenSettings,
        Self::Themes,
        Self::MovingUi,
        Self::Extensions,
        Self::Instruct,
        Self::Context,
        Self::QuickReplies,
        Self::Assets,
        Self::UserWorkflows,
        Self::UserFiles,
        Self::Vectors,
        Self::Backups,
        Self::Sysprompt,
        Self::Reasoning,
    ];

    /// The kind's folder, relative to the user folder.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Thumbnails => "thumbnails",
            Self::ThumbnailsBg => "thumbnails/bg",
            Self::ThumbnailsAvatar => "thumbnails/avatar",
            Self::ThumbnailsPersona => "thumbnails/persona",
            Self::Worlds => "worlds",
            Self::User => "user",
            Self::UserAvatars => "User Avatars",
            Self::UserImages => "user/images",
            Self::Groups => "groups",
            Self::GroupChats => "group chats",
            Self::Chats => "chats",
            Self::Characters => "characters",
            Self::Backgrounds => "backgrounds",
            Self::NovelAiSettings => "NovelAI Settings",
            Self::KoboldAiSettings => "KoboldAI Settings",
            Self::OpenAiSettings => "OpenAI Settings",
            Self::TextGenSettings => "TextGen Settings",
            Self::Themes => "themes",
            Self::MovingUi => "movingUI",
            Self::Extensions => "extensions",
            Self::Instruct => "instruct",
            Self::Context => "context",
            Self::QuickReplies => "QuickReplies",
            Self::Assets => "assets",
            Self::UserWorkflows => "user/workflows",
            Self::UserFiles => "user/files",
            Self::Vectors => "vectors",
            Self::Backups => "backups",
            Self::Sysprompt => "sysprompt",
            Self::Reasoning => "reasoning",
        }
    }
}

const ILLEGAL: [char; 9] = ['/', '?', '<', '>', '\\', ':', '*', '|', '"'];

const RESERVED: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

const NAME_BYTES: usize = 255;

const MAX_EXTENSION_BYTES: usize = 16;

pub(crate) fn safe_name(name: &str) -> Option<String> {
    let kept: String = name
        .chars()
        .filter(|letter| !ILLEGAL.contains(letter))
        .filter(|letter| !matches!(letter, '\0'..='\u{1f}' | '\u{80}'..='\u{9f}'))
        .collect();
    if kept.chars().all(|letter| letter == '.') {
        return None;
    }
    let stem = kept.split('.').next().unwrap_or_default();
    if RESERVED
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return None;
    }
    let trimmed = kept.trim_end_matches(['.', ' ']);
    (!trimmed.is_empty()).then(|| fitted(trimmed))
}

fn fitted(name: &str) -> String {
    if name.len() <= NAME_BYTES {
        return name.to_owned();
    }
    let Some((stem, extension)) = name.rsplit_once('.').filter(|(_, extension)| {
        extension.len() <= MAX_EXTENSION_BYTES
            && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) else {
        return name[..boundary(name, NAME_BYTES)].to_owned();
    };
    let digest = Sha256::digest(name.as_bytes());
    let mark: String = digest
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let tail = format!("~{mark}.{extension}");
    let kept = boundary(stem, NAME_BYTES - tail.len());
    format!("{}{tail}", &stem[..kept])
}

fn boundary(text: &str, limit: usize) -> usize {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}
