use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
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
/// retagging.
pub fn build_retag_messages(batch: &[&CardProfile], max_card_chars: usize) -> Vec<Message> {
    let taxonomy = CANONICAL_TAGS.join(", ");
    let system = format!(
        "You tag roleplay character cards into a clean, consistent taxonomy.\n\
         Preferred canonical tags: {taxonomy}\n\
         Rules:\n\
         - Return strict JSON only, no markdown fences or extra prose: \
         {{\"cards\":[{{\"stem\":\"...\",\"tags\":[\"...\"],\"summary\":\"...\"}}]}}\n\
         - Pick 4 to 8 lowercase kebab-case tags per card. Prefer tags from the canonical list; \
         add at most 2 specific domain tags if truly needed.\n\
         - Keep summary to one crisp spoiler-free hook sentence under 140 characters.\n\
         - Preserve each card's exact stem."
    );
    let cap = max_card_chars.max(500);
    let mut user = String::from("Tag these character cards:\n\n");
    for card in batch {
        user.push_str("=== CARD stem=");
        user.push_str(&card.stem);
        user.push_str(" ===\n");
        user.push_str(truncate_utf8(&card.profile, cap));
        user.push_str("\n\n");
    }
    vec![
        Message::text(Role::System, system),
        Message::text(Role::User, user),
    ]
}

#[derive(Deserialize)]
struct Envelope {
    cards: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    stem: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    summary: String,
}

/// Extracts normalized tag records from a model's JSON answer.
pub fn parse_retag_response(raw: &str) -> Result<Vec<ParsedTagging>, String> {
    let trimmed = strip_fences(raw.trim());
    let items: Vec<RawItem> = serde_json::from_str::<Envelope>(trimmed)
        .map(|env| env.cards)
        .or_else(|_| serde_json::from_str::<Vec<RawItem>>(trimmed))
        .or_else(|_| extract_json_object(trimmed))
        .map_err(|err| format!("model returned invalid tag JSON: {err}"))?;
    Ok(items
        .into_iter()
        .filter(|item| !item.stem.trim().is_empty())
        .map(|item| ParsedTagging {
            stem: item.stem.trim().to_owned(),
            tags: clean_tags(item.tags),
            summary: truncate_utf8(item.summary.trim(), 180).to_owned(),
        })
        .collect())
}

fn strip_fences(text: &str) -> &str {
    let stripped = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text);
    stripped.strip_suffix("```").unwrap_or(stripped).trim()
}

fn extract_json_object(text: &str) -> Result<Vec<RawItem>, serde_json::Error> {
    let start = text.find('{');
    let end = text.rfind('}');
    if let (Some(start), Some(end)) = (start, end)
        && start < end
    {
        return serde_json::from_str::<Envelope>(&text[start..=end]).map(|env| env.cards);
    }
    serde_json::from_str::<Envelope>(text).map(|env| env.cards)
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
