//! Turning what the model wrote, or what the user typed, into the prompt the
//! image model is sent: the cleanup of SillyTavern's `processReply`, the
//! prefix joining of its `combinePrefixes`, and the pair of prompts its
//! `sendGenerationRequest` builds
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/extensions/stable-diffusion/index.js>).

/// The macro a prefix may hold to say where the prompt goes inside it, rather
/// than after it.
const PROMPT: &str = "{prompt}";

/// The characters the cleanup keeps besides letters and digits, which carry
/// weight and grouping in a picture prompt.
const KEPT: &str = ".,:_(){}<>[]/-'|#";

/// What the model wrote, as a comma-separated prompt.
///
/// Quotation marks go, each line break becomes a comma, anything that is
/// neither a letter, a digit nor one of [`KEPT`] becomes a space, runs of
/// space collapse, and the entries are trimmed and rejoined with `", "`, as
/// SillyTavern's `processReply` does. `minimal` keeps everything but collapses
/// the space, which is its `minimal_prompt_processing`.
///
/// SillyTavern normalises to NFD first, so that an accented letter keeps its
/// base letter; taverne does not, so such a letter goes with the rest of the
/// non-ASCII text.
///
/// ```
/// use taverne::extensions::sd::prompt::clean;
/// assert_eq!(
///     clean("\"a tall woman\"\nred coat,  , smiling!", false),
///     "a tall woman, red coat, smiling",
/// );
/// assert_eq!(clean("full body portrait, (blue:1.2)", false), "full body portrait, (blue:1.2)");
/// assert_eq!(clean("  keep\n  it  \"as is\" ", true), "keep it \"as is\"");
/// ```
#[must_use]
pub fn clean(text: &str, minimal: bool) -> String {
    if minimal {
        return collapsed(text);
    }
    let swapped: String = text
        .chars()
        .map(|letter| match letter {
            '"' | '\u{201c}' => ' ',
            '\n' => ',',
            letter if letter.is_ascii_alphanumeric() || KEPT.contains(letter) => letter,
            _ => ' ',
        })
        .collect();
    collapsed(&swapped)
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `text` with every run of whitespace one space, trimmed.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` trimmed, with a leading and a trailing comma taken off, trimmed
/// again: SillyTavern's `process` inside `combinePrefixes`, whose
/// `replace(/^,|,$/g, '')` takes off one comma at each end.
fn trimmed(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix(',').unwrap_or(text);
    text.strip_suffix(',').unwrap_or(text).trim().to_owned()
}

/// `base` and `extra` as one prompt, SillyTavern's `combinePrefixes`.
///
/// An empty `extra` leaves `base` as it is, untrimmed. Otherwise both are
/// trimmed, and `extra` either replaces the first `macro_` in `base` or
/// follows it after a comma, and the result is trimmed again.
///
/// ```
/// use taverne::extensions::sd::prompt::combine;
/// assert_eq!(combine("best quality,", "a tall woman", ""), "best quality, a tall woman");
/// assert_eq!(combine("photo of {prompt}, grainy", "a cat", "{prompt}"), "photo of a cat, grainy");
/// assert_eq!(combine("  best quality  ", "", ""), "  best quality  ");
/// ```
#[must_use]
pub fn combine(base: &str, extra: &str, macro_: &str) -> String {
    if extra.is_empty() {
        return base.to_owned();
    }
    let base = trimmed(base);
    let extra = trimmed(extra);
    let joined = if !macro_.is_empty() && base.contains(macro_) {
        base.replacen(macro_, &extra, 1)
    } else {
        format!("{base}, {extra},")
    };
    trimmed(&joined)
}

/// The prompt the raw last message draws, SillyTavern's `getRawLastMessage`:
/// the message itself weighted up, the card's scenario and description
/// weighted down. A chat whose last usable message belongs to no card is the
/// cleaned message alone.
#[must_use]
pub fn raw_last(message: &str, card: Option<(&str, &str)>, minimal: bool) -> String {
    let message = clean(message, minimal);
    match card {
        None => message,
        Some((scenario, description)) => format!(
            "(({message})), ({}:0.7), ({}:0.5)",
            clean(scenario, minimal),
            clean(description, minimal),
        ),
    }
}

/// The prefixes a picture is drawn with: the shared ones from the settings and
/// the character's own, which some modes leave off.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Prefixes {
    /// `prompt_prefix`.
    pub prompt: String,
    /// `negative_prompt`.
    pub negative: String,
    /// `character_prompts[<card>]`, empty where the mode leaves it off.
    pub character: String,
    /// `character_negative_prompts[<card>]`, empty where the mode leaves it
    /// off.
    pub character_negative: String,
}

/// The two prompts one request carries.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Prompts {
    /// What to draw, prefixes and all.
    pub positive: String,
    /// What to keep out. OpenRouter's image generation takes no negative
    /// prompt, so this is kept beside the picture rather than sent.
    pub negative: String,
}

impl Prompts {
    /// The prompts for `subject`, the cleaned prompt of the mode, under
    /// `prefixes`, with `extra_negative` ahead of the negative prefix as
    /// SillyTavern's `additionalNegativePrefix` goes.
    #[must_use]
    pub fn build(subject: &str, prefixes: &Prefixes, extra_negative: &str) -> Self {
        let prefix = combine(&prefixes.prompt, &prefixes.character, "");
        let negative_prefix = combine(&prefixes.negative, &prefixes.character_negative, "");
        Self {
            positive: combine(&prefix, subject, PROMPT),
            negative: combine(extra_negative, &negative_prefix, ""),
        }
    }
}
