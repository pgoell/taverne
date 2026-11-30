use std::sync::Arc;

use crate::extensions::script::parse::Closure;

/// What a command is given and what it hands down the pipe.
///
/// SillyTavern allows a string and a closure there and nothing else: whatever
/// a command returns that is neither is written as JSON before it goes on
/// (`SlashCommandClosure.js#lintPipe`), so this type carries the two cases and
/// a command that works on a list or a dictionary writes the JSON itself.
#[derive(Clone, Debug)]
pub enum Value {
    /// Text, with every macro in it already resolved.
    Text(String),
    /// A closure passed as a value, which the command decides whether to call.
    Closure(Arc<Closure>),
}

impl Default for Value {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl Value {
    /// The value as SillyTavern's `String(value)` writes it: the text itself,
    /// or `[Closure]` for a closure, with `()` when it runs where it stands.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Closure(closure) => {
                let now = if closure.execute_now { "()" } else { "" };
                format!("[Closure]{now}")
            }
        }
    }

    /// The text, or `None` for a closure.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Closure(_) => None,
        }
    }

    /// The closure, or `None` for text.
    #[must_use]
    pub fn as_closure(&self) -> Option<&Arc<Closure>> {
        match self {
            Self::Text(_) => None,
            Self::Closure(closure) => Some(closure),
        }
    }

    /// Whether the value is text that reads as a number, which decides
    /// whether `/if` compares its operands as numbers.
    #[must_use]
    pub fn is_numeric(&self) -> bool {
        self.as_text()
            .is_some_and(|text| !text.trim().is_empty() && number(text).is_some())
    }
}

/// JavaScript's `Number(text)`, with `None` for the `NaN` it answers for text
/// that is no number. Space around a number is ignored and nothing at all
/// counts as zero, which is what makes `/add` take an empty argument as 0.
#[must_use]
pub fn number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(0.0);
    }
    if let Some(digits) = radix_digits(trimmed) {
        return digits;
    }
    let (sign, body) = match trimmed.as_bytes()[0] {
        b'-' => (-1.0, &trimmed[1..]),
        b'+' => (1.0, &trimmed[1..]),
        _ => (1.0, trimmed),
    };
    if body == "Infinity" {
        return Some(sign * f64::INFINITY);
    }
    if body
        .chars()
        .any(|char| char.is_ascii_alphabetic() && !matches!(char, 'e' | 'E'))
    {
        return None;
    }
    body.parse::<f64>().ok().map(|value| sign * value)
}

/// `0x`, `0o` and `0b` literals, which `Number` reads and which carry no sign.
fn radix_digits(text: &str) -> Option<Option<f64>> {
    let (digits, radix) = match text.get(..2)?.to_ascii_lowercase().as_str() {
        "0x" => (&text[2..], 16),
        "0o" => (&text[2..], 8),
        "0b" => (&text[2..], 2),
        _ => return None,
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "JavaScript's Number holds every value as a f64, so a long literal loses the same digits there"
    )]
    Some(
        u128::from_str_radix(digits, radix)
            .ok()
            .map(|whole| whole as f64),
    )
}

/// JavaScript's `String(value)` for a number: a whole number without a
/// fraction, `NaN` and `Infinity` spelled as JavaScript spells them, and the
/// exponent form past the magnitudes JavaScript writes in full.
#[must_use]
pub fn written(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let size = value.abs();
    if !(1e-6..1e21).contains(&size) {
        let written = format!("{value:e}");
        let (mantissa, exponent) = written.split_once('e').unwrap_or((&written, "0"));
        let sign = if exponent.starts_with('-') { "" } else { "+" };
        return format!("{mantissa}e{sign}{exponent}");
    }
    format!("{value}")
}

/// A stored value as SillyTavern's variable readers answer it: text that reads
/// as a number comes back as JavaScript writes that number, so `1.50` arrives
/// as `1.5`, and everything else comes back as it was.
#[must_use]
pub fn as_read(text: &str) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    number(text).map_or_else(|| text.to_owned(), written)
}

/// The text a JSON value stands for where a string is wanted: the string
/// itself, and anything else the way `JSON.stringify` writes it.
#[must_use]
pub fn from_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}
