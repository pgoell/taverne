use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use crate::provider::backend::{Message, Role};
use crate::store::index::CardProfile;
use crate::store::index::discover::AiTagRecord;

/// Default OpenRouter model used for full-library retagging.
pub const DEFAULT_RETAG_MODEL: &str = "z-ai/glm-5.2";

/// Default OpenRouter embedding model when vector storage has none configured.
pub const DEFAULT_EMBED_MODEL: &str = "openai/text-embedding-3-small";

/// Vector store collection holding per-card Discover embeddings.
pub const DISCOVER_COLLECTION: &str = "discover_cards";

/// Default per-card character cap sent to the retagging model (~1,500 tokens).
pub const DEFAULT_MAX_CARD_CHARS: usize = 6_000;

/// Canonical RP/character tag taxonomy used to normalize fragmented card tags.
pub const CANONICAL_TAGS: &[&str] = &[
    "fantasy",
    "dark-fantasy",
    "urban-fantasy",
    "sci-fi",
    "cyberpunk",
    "space-opera",
    "post-apocalyptic",
    "historical",
    "modern",
    "slice-of-life",
    "horror",
    "mystery",
    "noir",
    "thriller",
    "action",
    "adventure",
    "comedy",
    "drama",
    "romance",
    "slow-burn",
    "angst",
    "cozy",
    "wholesome",
    "psychological",
    "supernatural",
    "mythology",
    "steampunk",
    "isekai",
    "anime",
    "medieval",
    "school",
    "workplace",
    "royalty",
    "military",
    "villain",
    "anti-hero",
    "hero",
    "mentor",
    "rival",
    "enemies-to-lovers",
    "friends-to-lovers",
    "strangers",
    "forbidden",
    "arranged",
    "found-family",
    "protective",
    "tsundere",
    "yandere",
    "stoic",
    "chaotic",
    "flirty",
    "grumpy",
    "gentle",
    "dominant",
    "submissive",
    "non-human",
    "monster",
    "vampire",
    "demon",
    "elf",
    "android",
    "magic",
    "worldbuilding",
    "nsfw",
    "sfw",
    "female",
    "male",
    "non-binary",
    "multiple",
    "anypov",
    "rpg",
];

/// Parsed AI tagging result for one card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTagging {
    pub stem: String,
    pub tags: Vec<String>,
    pub summary: String,
}

/// Token and USD cost estimates for embedding and GLM-5.2 retagging.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[schema(as = discover::CostEstimate)]
pub struct CostEstimate {
    pub embed_pending_cards: usize,
    pub embed_estimated_tokens: u64,
    pub embed_estimated_usd: f64,
    pub retag_pending_cards: usize,
    pub retag_estimated_input_tokens: u64,
    pub retag_estimated_output_tokens: u64,
    pub retag_estimated_usd: f64,
    pub retag_all_estimated_usd: f64,
}

/// Estimates token usage and USD cost for pending embeddings and GLM-5.2
/// retagging on the current library.
pub fn estimate_costs(
    cards: &[CardProfile],
    embedded_hashes: &HashSet<i64>,
    ai_tags: &HashMap<String, AiTagRecord>,
    max_card_chars: usize,
) -> CostEstimate {
    let cap = max_card_chars.max(500);
    let mut embed_pending = 0usize;
    let mut embed_chars = 0u64;
    let mut retag_pending = 0usize;
    let mut retag_pending_chars = 0u64;
    let mut retag_all_chars = 0u64;

    for card in cards {
        let full_chars = card.profile.len() as u64;
        let capped_chars = card.profile.len().min(cap) as u64;
        retag_all_chars += capped_chars;
        if !embedded_hashes.contains(&card.profile_hash) {
            embed_pending += 1;
            embed_chars += full_chars;
        }
        let fresh = ai_tags
            .get(&card.stem)
            .is_some_and(|rec| rec.profile_hash == card.profile_hash);
        if !fresh {
            retag_pending += 1;
            retag_pending_chars += capped_chars;
        }
    }

    let embed_tokens = embed_chars / 4;
    let embed_usd = (embed_tokens as f64 / 1_000_000.0) * 0.02;

    let pending_in = retag_pending_chars / 4;
    let pending_out = (retag_pending as u64) * 80;
    let retag_usd = glm_usd(pending_in, pending_out, retag_pending);

    let all_in = retag_all_chars / 4;
    let all_out = (cards.len() as u64) * 80;
    let retag_all_usd = glm_usd(all_in, all_out, cards.len());

    CostEstimate {
        embed_pending_cards: embed_pending,
        embed_estimated_tokens: embed_tokens,
        embed_estimated_usd: round_cents(embed_usd),
        retag_pending_cards: retag_pending,
        retag_estimated_input_tokens: pending_in,
        retag_estimated_output_tokens: pending_out,
        retag_estimated_usd: round_cents(retag_usd),
        retag_all_estimated_usd: round_cents(retag_all_usd),
    }
}

fn glm_usd(input_tokens: u64, output_tokens: u64, card_count: usize) -> f64 {
    if card_count == 0 {
        return 0.0;
    }
    let batches = card_count.div_ceil(5) as f64;
    let cached_prompt_tokens = batches * 420.0;
    (input_tokens as f64 / 1_000_000.0) * 1.40
        + (cached_prompt_tokens / 1_000_000.0) * 0.26
        + (output_tokens as f64 / 1_000_000.0) * 4.40
}

fn round_cents(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// Builds the cached system prompt and batched user payload for GLM-5.2 card
/// retagging. Each card is addressed by a 1-based integer `id` so filenames
/// with trailing spaces, smart quotes, or Unicode cannot break matching.
pub fn build_retag_messages(batch: &[&CardProfile], max_card_chars: usize) -> Vec<Message> {
    let taxonomy = CANONICAL_TAGS.join(", ");
    let system = format!(
        "You tag roleplay character cards into a clean, consistent taxonomy.\n\
         Preferred canonical tags: {taxonomy}\n\
         Rules:\n\
         - Return strict JSON only, no markdown fences or extra prose: \
         {{\"cards\":[{{\"id\":1,\"tags\":[\"...\"],\"summary\":\"...\"}}]}}\n\
         - Include one object for every card id in the input.\n\
         - `tags` MUST be a JSON array of 4 to 8 lowercase kebab-case strings. Prefer tags from \
         the canonical list; add at most 2 specific domain tags if truly needed.\n\
         - Keep `summary` to one crisp spoiler-free hook sentence under 140 characters."
    );
    let cap = max_card_chars.max(500);
    let mut user = String::from("Tag these character cards:\n\n");
    for (index, card) in batch.iter().enumerate() {
        user.push_str("=== CARD id=");
        user.push_str(&(index + 1).to_string());
        user.push_str(" ===\n");
        user.push_str(truncate_utf8(&card.profile, cap));
        user.push_str("\n\n");
    }
    vec![
        Message::text(Role::System, system),
        Message::text(Role::User, user),
    ]
}

/// Extracts normalized tag records from a model's JSON answer, matching each
/// item by its 1-based `id` (or normalized `stem` fallback) against `stems`.
/// Parses items individually and tolerates string-typed `tags` or `null`
/// fields so one quirky entry does not sink the rest of the batch.
pub fn parse_retag_response(raw: &str, stems: &[&str]) -> Result<Vec<ParsedTagging>, String> {
    let trimmed = strip_fences(raw.trim());
    let value = parse_json_value(trimmed)
        .map_err(|err| format!("model returned invalid tag JSON: {err}"))?;
    let raw_items = extract_items(&value)
        .ok_or_else(|| "model returned JSON without a cards array".to_owned())?;
    if stems.len() > 1
        && raw_items
            .iter()
            .filter_map(|item| item.as_object().and_then(|obj| parse_id(obj.get("id"))))
            .any(|id| id == 0)
    {
        return Err("model returned 0-based card ids".to_owned());
    }
    let normalized_stems: HashMap<String, &str> = stems
        .iter()
        .map(|&stem| (normalize_stem_key(stem), stem))
        .collect();

    let mut out = Vec::new();
    let mut seen_stems = HashSet::new();
    for item in raw_items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(stem) = resolve_item_stem(obj, stems, &normalized_stems) else {
            continue;
        };
        let tags = clean_tags(extract_raw_tags(obj.get("tags")));
        if tags.is_empty() || !seen_stems.insert(stem.to_owned()) {
            continue;
        }
        let summary = obj
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        out.push(ParsedTagging {
            stem: stem.to_owned(),
            tags,
            summary: truncate_utf8(summary, 180).to_owned(),
        });
    }
    if out.is_empty() {
        return Err("model returned no usable card tags".to_owned());
    }
    Ok(out)
}

fn parse_json_value(text: &str) -> Result<Value, serde_json::Error> {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return Ok(value);
    }
    if let (Some(start), Some(end)) = (text.find('{'), text.rfind('}'))
        && start < end
        && let Ok(value) = serde_json::from_str::<Value>(&text[start..=end])
    {
        return Ok(value);
    }
    if let (Some(start), Some(end)) = (text.find('['), text.rfind(']'))
        && start < end
        && let Ok(value) = serde_json::from_str::<Value>(&text[start..=end])
    {
        return Ok(value);
    }
    serde_json::from_str::<Value>(text)
}

fn extract_items(value: &Value) -> Option<Vec<&Value>> {
    if let Some(arr) = value.get("cards").and_then(Value::as_array) {
        return Some(arr.iter().collect());
    }
    if let Some(arr) = value.as_array() {
        return Some(arr.iter().collect());
    }
    if value.is_object() && value.get("tags").is_some() {
        return Some(vec![value]);
    }
    None
}

fn resolve_item_stem<'a>(
    obj: &serde_json::Map<String, Value>,
    stems: &[&'a str],
    normalized: &HashMap<String, &'a str>,
) -> Option<&'a str> {
    if let Some(id) = parse_id(obj.get("id"))
        && id >= 1
        && id <= stems.len()
    {
        return Some(stems[id - 1]);
    }
    if let Some(raw_stem) = obj.get("stem").and_then(Value::as_str) {
        if let Some(&exact) = stems.iter().find(|&&s| s == raw_stem) {
            return Some(exact);
        }
        if let Some(&matched) = normalized.get(&normalize_stem_key(raw_stem)) {
            return Some(matched);
        }
    }
    if stems.len() == 1 {
        return Some(stems[0]);
    }
    None
}

fn parse_id(value: Option<&Value>) -> Option<usize> {
    match value? {
        Value::Number(num) => num.as_u64().and_then(|n| usize::try_from(n).ok()),
        Value::String(text) => text.trim().parse::<usize>().ok(),
        _ => None,
    }
}

fn extract_raw_tags(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        Some(Value::String(text)) => text.split([',', ';', '\n']).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

fn normalize_stem_key(text: &str) -> String {
    text.trim()
        .chars()
        .map(|ch| match ch {
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            other => other,
        })
        .collect::<String>()
        .to_lowercase()
}

fn strip_fences(text: &str) -> &str {
    let stripped = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text);
    stripped.strip_suffix("```").unwrap_or(stripped).trim()
}

fn clean_tags(raw: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tag in raw {
        let norm: String = tag
            .trim()
            .trim_start_matches('#')
            .to_lowercase()
            .chars()
            .map(|c| if c == ' ' || c == '_' { '-' } else { c })
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let norm = norm.trim_matches('-').to_owned();
        if !norm.is_empty() && norm.len() <= 32 && seen.insert(norm.clone()) {
            out.push(norm);
            if out.len() >= 10 {
                break;
            }
        }
    }
    out
}

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::parse_retag_response;

    #[test]
    fn parses_id_keyed_cards_preserving_trailing_space_and_unicode_stems() {
        let stems = ["Angelica Greetings ", "She\u{2019}s Trashing Your Marriage"];
        let raw = r#"{"cards":[{"id":1,"tags":["fantasy","comedy"],"summary":"A loud greeting."},{"id":"2","tags":"urban-fantasy, drama","summary":null}]}"#;
        let parsed = parse_retag_response(raw, &stems).expect("valid response");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].stem, "Angelica Greetings ");
        assert_eq!(parsed[0].tags, vec!["fantasy", "comedy"]);
        assert_eq!(parsed[1].stem, "She\u{2019}s Trashing Your Marriage");
        assert_eq!(parsed[1].tags, vec!["urban-fantasy", "drama"]);
        assert_eq!(parsed[1].summary, "");
    }

    #[test]
    fn keeps_good_cards_when_another_entry_in_the_batch_is_broken() {
        let stems = ["Card A", "Card B"];
        let raw = r#"Here is the JSON:
        {"cards":[{"id":1,"tags":"urban-fantasy","summary":"Hook A"},{"id":2,"tags":123,"summary":"bad"}]}"#;
        let parsed = parse_retag_response(raw, &stems).expect("keeps valid entry");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].stem, "Card A");
        assert_eq!(parsed[0].tags, vec!["urban-fantasy"]);
    }

    #[test]
    fn matches_single_card_response_without_id_or_stem() {
        let stems = ["Solo Card "];
        let raw = r#"{"tags":["romance","slow-burn"],"summary":"Quiet tension."}"#;
        let parsed = parse_retag_response(raw, &stems).expect("matches solo card");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].stem, "Solo Card ");
    }

    #[test]
    fn rejects_zero_based_ids_in_multi_card_batch() {
        let stems = ["Card A", "Card B"];
        let raw = r#"{"cards":[{"id":0,"tags":["fantasy"],"summary":"A"},{"id":1,"tags":["sci-fi"],"summary":"B"}]}"#;
        assert!(parse_retag_response(raw, &stems).is_err());
    }
}
