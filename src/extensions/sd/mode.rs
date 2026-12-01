//! The generation modes of SillyTavern's `stable-diffusion` extension: what
//! each one draws, the trigger word `/sd` takes, and the number the settings
//! and a message's `generation_type` key them by
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/stable-diffusion/index.js>).

/// What a picture is of.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Mode {
    /// The text the request carries is the prompt, prefixes aside.
    Free,
    /// The character, head to foot.
    Character,
    /// The user's persona.
    User,
    /// The story so far.
    Scenario,
    /// The last message's own text as the prompt, with no model asked.
    RawLast,
    /// What the last message describes.
    Now,
    /// The character's face.
    Face,
    /// The character's surroundings, which becomes the chat's background.
    Background,
}

impl Mode {
    /// Every mode, in the order the composer menu shows them.
    pub const ALL: [Self; 8] = [
        Self::Free,
        Self::Character,
        Self::Face,
        Self::User,
        Self::Scenario,
        Self::Now,
        Self::RawLast,
        Self::Background,
    ];

    /// The word `/sd` takes and the API's `mode` carries, SillyTavern's
    /// `triggerWords`. Free text has none of its own: SillyTavern reads
    /// anything that is no trigger word as the prompt.
    #[must_use]
    pub fn trigger(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Character => "you",
            Self::User => "me",
            Self::Scenario => "scene",
            Self::RawLast => "raw_last",
            Self::Now => "last",
            Self::Face => "face",
            Self::Background => "background",
        }
    }

    /// The mode `word` names, or nothing when it is no trigger word and so is
    /// a free prompt.
    #[must_use]
    pub fn of_trigger(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.trigger().eq_ignore_ascii_case(word))
    }

    /// The number SillyTavern's `generationMode` gives this mode, which keys
    /// its template in `extension_settings.sd.prompts` and is written to a
    /// generated message's `generation_type`.
    #[must_use]
    pub fn number(self) -> i64 {
        match self {
            Self::Character => 0,
            Self::User => 1,
            Self::Scenario => 2,
            Self::RawLast => 3,
            Self::Now => 4,
            Self::Face => 5,
            Self::Free => 6,
            Self::Background => 7,
        }
    }

    /// Whether the prompt comes from the model rather than from the request or
    /// the chat. Free text and the raw last message are the two that do not.
    #[must_use]
    pub fn asks_model(self) -> bool {
        !matches!(self, Self::Free | Self::RawLast)
    }

    /// Whether the character's own prefix is left off, SillyTavern's
    /// `noCharPrefix` in `sendGenerationRequest`: a picture that is not of the
    /// character takes the shared prefix alone.
    #[must_use]
    pub fn skips_character_prefix(self) -> bool {
        matches!(self, Self::Free | Self::Background | Self::User)
    }

    /// What to show a person, SillyTavern's `modeLabels`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free prompt",
            Self::Character => "Character (\"yourself\")",
            Self::Face => "Portrait (\"your face\")",
            Self::User => "User (\"me\")",
            Self::Scenario => "Scenario (\"the whole story\")",
            Self::Now => "Last message",
            Self::RawLast => "Raw last message",
            Self::Background => "Background",
        }
    }
}
