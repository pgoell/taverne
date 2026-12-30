use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::signals::{Anchor, Features, UserSignals};
use super::store::{AiTagRecord, EventRecord};
use crate::store::index::{CardProfile, ChatEngagement};

const DAY_MS: f64 = 86_400_000.0;

/// Which subset of cards enters the Discover deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::DeckFilter)]
pub enum DeckFilter {
    #[default]
    All,
    Unchatted,
    Favourites,
}

/// How the Discover deck orders eligible cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = discover::DeckMode)]
pub enum DeckMode {
    #[default]
    ForYou,
    Shuffle,
}

/// Inputs to [`rank_deck`], assembled from the index, vectors, settings, and
/// durable Discover store.
pub struct RankInput<'a> {
    pub cards: &'a [CardProfile],
    pub engagement: &'a HashMap<String, ChatEngagement>,
    pub ui_tags: &'a HashMap<String, Vec<String>>,
    pub ai_tags: &'a HashMap<String, AiTagRecord>,
    pub embeddings: &'a HashMap<String, Vec<f32>>,
    pub events: &'a [EventRecord],
    pub filter: DeckFilter,
    pub mode: DeckMode,
    pub session_id: &'a str,
    pub seed: u32,
    pub excluded: &'a HashSet<String>,
    pub limit: usize,
    pub now_ms: i64,
}

/// One ranked Discover candidate with its score and human-readable reason.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedCard {
    pub stem: String,
    pub score: f32,
    pub reason: String,
    pub ai_tags: Vec<String>,
    pub summary: String,
}

/// Output of [`rank_deck`]: the ordered batch plus total eligible pool size.
#[derive(Clone, Debug)]
pub struct RankedDeck {
    pub cards: Vec<RankedCard>,
    pub total: usize,
}

/// Ranks eligible Discover cards using either deterministic shuffle or the
/// hybrid multi-interest + session-mood + exploration model.
pub fn rank_deck(input: &RankInput<'_>) -> RankedDeck {
    let pool: Vec<&CardProfile> = input
        .cards
        .iter()
        .filter(|card| matches_filter(card, input.filter, input.engagement))
        .collect();
    let total = pool.len();
    let candidates: Vec<&CardProfile> = pool
        .into_iter()
        .filter(|card| !input.excluded.contains(&card.stem))
        .collect();
    if candidates.is_empty() || input.limit == 0 {
        return RankedDeck {
            cards: Vec::new(),
            total,
        };
    }
    if input.mode == DeckMode::Shuffle {
        return RankedDeck {
            cards: shuffle_cards(&candidates, input.ai_tags, input.seed, input.limit),
            total,
        };
    }
    RankedDeck {
        cards: score_for_you(input, &candidates),
        total,
    }
}

fn matches_filter(
    card: &CardProfile,
    filter: DeckFilter,
    engagement: &HashMap<String, ChatEngagement>,
) -> bool {
    match filter {
        DeckFilter::All => true,
        DeckFilter::Unchatted => !engagement.contains_key(&card.stem),
        DeckFilter::Favourites => card.fav,
    }
}

fn shuffle_cards(
    candidates: &[&CardProfile],
    ai_tags: &HashMap<String, AiTagRecord>,
    seed: u32,
    limit: usize,
) -> Vec<RankedCard> {
    let mut ordered: Vec<&CardProfile> = candidates.to_vec();
    ordered.sort_by(|a, b| {
        card_hash(seed, &a.stem)
            .cmp(&card_hash(seed, &b.stem))
            .then_with(|| a.stem.cmp(&b.stem))
    });
    ordered
        .into_iter()
        .take(limit)
        .map(|card| {
            let ai = ai_tags.get(&card.stem);
            RankedCard {
                stem: card.stem.clone(),
                score: 0.0,
                reason: String::new(),
                ai_tags: ai.map(|rec| rec.tags.clone()).unwrap_or_default(),
                summary: ai.map(|rec| rec.summary.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

struct ScoredCandidate<'a> {
    card: &'a CardProfile,
    base_score: f32,
    reason: String,
}

fn score_for_you(input: &RankInput<'_>, candidates: &[&CardProfile]) -> Vec<RankedCard> {
    let features = Features::build(input);
    let signals = UserSignals::build(input, &features);

    let mut scored: Vec<ScoredCandidate<'_>> = candidates
        .iter()
        .map(|card| {
            let (multi, best_anchor) =
                multi_interest_score(card, &signals.positives, &signals.negatives, &features);
            let mood = session_score(card, &signals.session, &features);
            let (meta, best_tag) = meta_score(
                card,
                &features,
                &signals.tag_weights,
                &signals.creator_weights,
            );
            let cooldown = signals
                .cooldowns
                .get(card.stem.as_str())
                .copied()
                .unwrap_or(0.0);
            let explore = exploration_bonus(card, input, &signals.seen);
            let rediscover = rediscovery_bonus(card, input.engagement, input.now_ms);
            let base_score =
                1.45 * multi + 0.85 * mood + 0.70 * meta + rediscover + explore - cooldown;
            let reason = build_reason(
                best_anchor,
                best_tag,
                card,
                &signals.creator_weights,
                input.engagement,
                &signals.seen,
            );
            ScoredCandidate {
                card,
                base_score,
                reason,
            }
        })
        .collect();

    scored.sort_by(|a, b| {
        b.base_score
            .total_cmp(&a.base_score)
            .then_with(|| a.card.stem.cmp(&b.card.stem))
    });
    mmr_select(scored, &features, input.ai_tags, input.limit)
}

fn multi_interest_score<'a>(
    card: &CardProfile,
    positives: &[Anchor<'a>],
    negatives: &[Anchor<'a>],
    features: &Features<'_>,
) -> (f32, Option<(&'a str, f32)>) {
    let top_pos = top::<_, 3>(
        positives
            .iter()
            .filter(|(anchor, _)| anchor.stem != card.stem)
            .map(|(anchor, weight)| {
                let sim = features.similarity(&card.stem, &anchor.stem);
                (anchor.name.as_str(), sim * weight.min(3.5).sqrt())
            }),
    );
    let best_anchor = top_pos.first().copied().filter(|(_, s)| *s > 0.22);
    let top_neg = top::<_, 2>(
        negatives
            .iter()
            .filter(|(anchor, _)| anchor.stem != card.stem)
            .map(|(anchor, weight)| {
                (
                    (),
                    features.similarity(&card.stem, &anchor.stem) * weight.min(3.0).sqrt(),
                )
            }),
    );
    (mean(&top_pos) - 0.55 * mean(&top_neg), best_anchor)
}

/// The `K` hits that score most, highest first, an earlier hit first among
/// those that score the same.
fn top<T, const K: usize>(hits: impl Iterator<Item = (T, f32)>) -> Vec<(T, f32)> {
    let mut best = Vec::with_capacity(K + 1);
    for hit in hits {
        let at = best.partition_point(|kept: &(T, f32)| kept.1.total_cmp(&hit.1).is_ge());
        if at < K {
            best.insert(at, hit);
            best.truncate(K);
        }
    }
    best
}

fn mean<T>(hits: &[(T, f32)]) -> f32 {
    if hits.is_empty() {
        return 0.0;
    }
    hits.iter().map(|(_, score)| *score).sum::<f32>() / hits.len() as f32
}

fn session_score(card: &CardProfile, session: &[(&str, f32)], features: &Features<'_>) -> f32 {
    if session.is_empty() {
        return 0.0;
    }
    let mut total = 0.0_f32;
    let mut norm = 0.0_f32;
    for &(other, weight) in session {
        if other == card.stem {
            continue;
        }
        total += features.similarity(&card.stem, other) * weight;
        norm += weight.abs();
    }
    if norm > 0.0 { total / norm } else { 0.0 }
}

fn meta_score(
    card: &CardProfile,
    features: &Features<'_>,
    tag_weights: &HashMap<String, f32>,
    creator_weights: &HashMap<String, f32>,
) -> (f32, Option<String>) {
    let mut best_tag: Option<(String, f32)> = None;
    let mut tag_sum = 0.0_f32;
    let mut tag_n = 0.0_f32;
    if let Some(list) = features.tags.get(card.stem.as_str()) {
        for (tag, boost) in list {
            if let Some(&weight) = tag_weights.get(tag) {
                tag_sum += weight * boost;
                tag_n += *boost;
                if weight > 0.18 && best_tag.as_ref().is_none_or(|(_, best)| weight > *best) {
                    best_tag = Some((tag.clone(), weight));
                }
            }
        }
    }
    let tag_score = if tag_n > 0.0 { tag_sum / tag_n } else { 0.0 };
    let creator_key = card.creator.trim().to_lowercase();
    let creator_score = creator_weights.get(&creator_key).copied().unwrap_or(0.0);
    (tag_score + 0.45 * creator_score, best_tag.map(|(t, _)| t))
}

fn exploration_bonus(card: &CardProfile, input: &RankInput<'_>, seen: &HashSet<&str>) -> f32 {
    let jitter = (card_hash(input.seed, &card.stem) as f32) / (u32::MAX as f32);
    let unseen = !seen.contains(card.stem.as_str());
    let unchatted = !input.engagement.contains_key(&card.stem);
    let scale = if unchatted {
        0.55
    } else if unseen {
        0.35
    } else {
        0.20
    };
    jitter * scale + if unchatted { 0.25 } else { 0.0 }
}

fn rediscovery_bonus(
    card: &CardProfile,
    engagement: &HashMap<String, ChatEngagement>,
    now_ms: i64,
) -> f32 {
    let Some(eng) = engagement.get(&card.stem) else {
        return 0.0;
    };
    let age_days = ((now_ms - eng.last_modified_ms).max(0) as f64) / DAY_MS;
    if eng.total_messages >= 20 && age_days >= 14.0 {
        0.25
    } else {
        0.0
    }
}

fn build_reason(
    best_anchor: Option<(&str, f32)>,
    best_tag: Option<String>,
    card: &CardProfile,
    creator_weights: &HashMap<String, f32>,
    engagement: &HashMap<String, ChatEngagement>,
    seen: &HashSet<&str>,
) -> String {
    let mut parts = Vec::new();
    if let Some((name, _)) = best_anchor {
        parts.push(format!("Similar to {name}"));
    } else if !card.creator.trim().is_empty()
        && creator_weights
            .get(&card.creator.trim().to_lowercase())
            .copied()
            .unwrap_or(0.0)
            > 0.55
    {
        parts.push(format!("By {}", card.creator.trim()));
    }
    if let Some(tag) = best_tag {
        parts.push(format!("#{tag}"));
    }
    if parts.is_empty() {
        if !engagement.contains_key(&card.stem) {
            return "Unchatted pick".to_owned();
        }
        if !seen.contains(card.stem.as_str()) {
            return "Fresh pick".to_owned();
        }
    }
    parts.join(" · ")
}

fn mmr_select(
    mut pool: Vec<ScoredCandidate<'_>>,
    features: &Features<'_>,
    ai_tags: &HashMap<String, AiTagRecord>,
    limit: usize,
) -> Vec<RankedCard> {
    let window = pool.len().min((limit * 4).max(40));
    pool.truncate(window);
    let mut picked: Vec<ScoredCandidate<'_>> = Vec::with_capacity(limit.min(pool.len()));
    let mut remaining = pool;

    while picked.len() < limit && !remaining.is_empty() {
        let best_idx = next_mmr_index(&remaining, &picked, features);
        picked.push(remaining.remove(best_idx));
    }

    picked
        .into_iter()
        .map(|item| {
            let ai = ai_tags.get(&item.card.stem);
            RankedCard {
                stem: item.card.stem.clone(),
                score: item.base_score,
                reason: item.reason,
                ai_tags: ai.map(|rec| rec.tags.clone()).unwrap_or_default(),
                summary: ai.map(|rec| rec.summary.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

fn next_mmr_index(
    remaining: &[ScoredCandidate<'_>],
    picked: &[ScoredCandidate<'_>],
    features: &Features<'_>,
) -> usize {
    if picked.is_empty() {
        return 0;
    }
    let last_creator = picked
        .last()
        .map(|item| item.card.creator.trim().to_lowercase())
        .unwrap_or_default();
    let mut best_idx = 0;
    let mut best_val = f32::NEG_INFINITY;
    for (idx, candidate) in remaining.iter().enumerate() {
        let max_sim = picked
            .iter()
            .rev()
            .take(5)
            .map(|chosen| features.similarity(&candidate.card.stem, &chosen.card.stem))
            .fold(0.0_f32, f32::max);
        let creator_pen = if !last_creator.is_empty()
            && candidate.card.creator.trim().to_lowercase() == last_creator
        {
            0.35
        } else {
            0.0
        };
        let mmr = candidate.base_score - 0.55 * max_sim - creator_pen;
        if mmr > best_val {
            best_val = mmr;
            best_idx = idx;
        }
    }
    best_idx
}

fn card_hash(seed: u32, stem: &str) -> u32 {
    let mut hash = seed ^ 0x811c_9dc5;
    for byte in stem.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}
