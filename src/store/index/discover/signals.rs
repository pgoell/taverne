use std::collections::{HashMap, HashSet};

use super::rank::RankInput;
use super::store::{Action, AiTagRecord, EventRecord};
use super::tfidf::{SparseVec, build_corpus};
use crate::store::index::{CardProfile, ChatEngagement};

const DAY_MS: f64 = 86_400_000.0;
const PASS_HALF_LIFE_DAYS: f64 = 7.0;
const CHAT_HALF_LIFE_DAYS: f64 = 60.0;
const MAX_POSITIVE_ANCHORS: usize = 32;
const MAX_NEGATIVE_ANCHORS: usize = 16;
const SESSION_WINDOW: usize = 8;

/// Weighted anchor card used for multi-interest similarity scoring.
pub(crate) type Anchor<'a> = (&'a CardProfile, f32);

/// Precomputed per-card sparse and dense feature lookup tables.
pub(crate) struct Features<'a> {
    pub by_stem: HashMap<&'a str, &'a CardProfile>,
    pub tfidf: HashMap<String, SparseVec>,
    pub tags: HashMap<&'a str, Vec<(String, f32)>>,
    /// Each card's embedding scaled to length one, or all zeros when it has
    /// none, so that a dot product of two is their cosine.
    pub embeddings: HashMap<&'a str, Vec<f32>>,
}

impl<'a> Features<'a> {
    pub fn build(input: &'a RankInput<'a>) -> Self {
        let docs: Vec<(String, &str)> = input
            .cards
            .iter()
            .map(|card| (card.stem.clone(), card.profile.as_str()))
            .collect();
        let tfidf = build_corpus(&docs);
        let mut by_stem = HashMap::with_capacity(input.cards.len());
        let mut tags = HashMap::with_capacity(input.cards.len());
        for card in input.cards {
            by_stem.insert(card.stem.as_str(), card);
            tags.insert(
                card.stem.as_str(),
                merged_tags(card, input.ui_tags, input.ai_tags),
            );
        }
        let embeddings = input
            .embeddings
            .iter()
            .map(|(stem, vector)| (stem.as_str(), unit(vector)))
            .collect();
        Self {
            by_stem,
            tfidf,
            tags,
            embeddings,
        }
    }

    pub fn similarity(&self, a: &str, b: &str) -> f32 {
        let sparse = match (self.tfidf.get(a), self.tfidf.get(b)) {
            (Some(va), Some(vb)) => va.cosine(vb),
            _ => 0.0,
        };
        let dense = self
            .embeddings
            .get(a)
            .zip(self.embeddings.get(b))
            .map(|(ea, eb)| dot(ea, eb).max(0.0));
        match dense {
            Some(emb) => 0.68 * emb + 0.32 * sparse,
            None => sparse,
        }
    }
}

fn unit(vector: &[f32]) -> Vec<f32> {
    let norm = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm == 0.0 {
        return vec![0.0; vector.len()];
    }
    vector.iter().map(|x| x / norm).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Aggregated user taste signals derived from chat history, favourites, and
/// persisted Discover swipe events.
pub(crate) struct UserSignals<'a> {
    pub positives: Vec<Anchor<'a>>,
    pub negatives: Vec<Anchor<'a>>,
    pub session: Vec<(&'a str, f32)>,
    pub tag_weights: HashMap<String, f32>,
    pub creator_weights: HashMap<String, f32>,
    pub cooldowns: HashMap<&'a str, f32>,
    pub seen: HashSet<&'a str>,
}

impl<'a> UserSignals<'a> {
    pub fn build(input: &'a RankInput<'a>, features: &Features<'a>) -> Self {
        let affinities = compute_affinities(input);
        let (positives, negatives) = build_anchors(&affinities, &features.by_stem);
        let session = session_signals(input.events, input.session_id);
        let (tag_weights, creator_weights) = build_meta_weights(&affinities, features);
        let cooldowns = compute_cooldowns(input.events, input.now_ms);
        let seen = input
            .events
            .iter()
            .map(|event| event.stem.as_str())
            .collect();
        Self {
            positives,
            negatives,
            session,
            tag_weights,
            creator_weights,
            cooldowns,
            seen,
        }
    }
}

fn compute_affinities(input: &RankInput<'_>) -> HashMap<String, f32> {
    let mut scores: HashMap<String, f32> = HashMap::new();
    for card in input.cards {
        let mut score = if card.fav { 2.0_f32 } else { 0.0 };
        if let Some(eng) = input.engagement.get(&card.stem) {
            score += engagement_signal(*eng, input.now_ms);
        }
        if score != 0.0 {
            scores.insert(card.stem.clone(), score);
        }
    }
    for event in input.events {
        let delta = event_affinity(event, input.now_ms);
        *scores.entry(event.stem.clone()).or_insert(0.0) += delta;
    }
    scores
}

fn engagement_signal(eng: ChatEngagement, now_ms: i64) -> f32 {
    if eng.total_messages == 0 {
        return 0.0;
    }
    if eng.total_messages <= 3 {
        return -0.15;
    }
    let depth = (1.0 + eng.total_messages as f32).ln() * 0.55;
    let recency = 0.55 + 0.45 * decay(now_ms, eng.last_modified_ms, CHAT_HALF_LIFE_DAYS);
    depth * recency
}

fn event_affinity(event: &EventRecord, now_ms: i64) -> f32 {
    match event.action {
        Action::Chat => 2.2 * (0.5 + 0.5 * decay(now_ms, event.ts_ms, 30.0)),
        Action::Fav => 2.0,
        Action::Delete => -2.5,
        Action::Pass => {
            let quick = !event.scrolled && event.dwell_ms.is_some_and(|ms| ms < 2_000);
            let base = if quick { -1.0 } else { -0.65 };
            base * decay(now_ms, event.ts_ms, PASS_HALF_LIFE_DAYS)
        }
    }
}

fn build_anchors<'a>(
    affinities: &HashMap<String, f32>,
    by_stem: &HashMap<&'a str, &'a CardProfile>,
) -> (Vec<Anchor<'a>>, Vec<Anchor<'a>>) {
    let mut pos = Vec::new();
    let mut neg = Vec::new();
    for (stem, &weight) in affinities {
        let Some(&card) = by_stem.get(stem.as_str()) else {
            continue;
        };
        if weight > 0.35 {
            pos.push((card, weight));
        } else if weight < -0.45 {
            neg.push((card, weight.abs()));
        }
    }
    pos.sort_by(|a, b| b.1.total_cmp(&a.1));
    pos.truncate(MAX_POSITIVE_ANCHORS);
    neg.sort_by(|a, b| b.1.total_cmp(&a.1));
    neg.truncate(MAX_NEGATIVE_ANCHORS);
    (pos, neg)
}

fn session_signals<'a>(events: &'a [EventRecord], session_id: &str) -> Vec<(&'a str, f32)> {
    if session_id.is_empty() {
        return Vec::new();
    }
    events
        .iter()
        .rev()
        .filter(|event| event.session_id == session_id)
        .take(SESSION_WINDOW)
        .enumerate()
        .map(|(age, event)| {
            let sign = match event.action {
                Action::Chat | Action::Fav => 1.0_f32,
                Action::Pass => -0.85,
                Action::Delete => -1.3,
            };
            let weight = sign * 0.8_f32.powi(i32::try_from(age).unwrap_or(8));
            (event.stem.as_str(), weight)
        })
        .collect()
}

fn build_meta_weights(
    affinities: &HashMap<String, f32>,
    features: &Features<'_>,
) -> (HashMap<String, f32>, HashMap<String, f32>) {
    let total_cards = features.by_stem.len().max(1) as f32;
    let mut tag_df: HashMap<&str, u32> = HashMap::new();
    for list in features.tags.values() {
        for (tag, _) in list {
            *tag_df.entry(tag.as_str()).or_insert(0) += 1;
        }
    }

    let mut tag_sum: HashMap<String, (f32, f32)> = HashMap::new();
    let mut creator_sum: HashMap<String, (f32, f32)> = HashMap::new();
    for (stem, &aff) in affinities {
        let clamped = aff.clamp(-3.0, 4.0);
        if let Some(list) = features.tags.get(stem.as_str()) {
            for (tag, boost) in list {
                let entry = tag_sum.entry(tag.clone()).or_insert((0.0, 0.0));
                entry.0 += clamped * boost;
                entry.1 += *boost;
            }
        }
        if let Some(card) = features.by_stem.get(stem.as_str()) {
            let creator = card.creator.trim().to_lowercase();
            if !creator.is_empty() {
                let entry = creator_sum.entry(creator).or_insert((0.0, 0.0));
                entry.0 += clamped;
                entry.1 += 1.0;
            }
        }
    }

    let tag_weights = tag_sum
        .into_iter()
        .map(|(tag, (sum, count))| {
            let df = tag_df.get(tag.as_str()).copied().unwrap_or(1) as f32;
            let idf = ((total_cards + 1.0) / (df + 1.0)).ln().clamp(0.25, 3.0);
            (tag, (sum / (count + 3.0)) * (idf / 2.0))
        })
        .collect();
    let creator_weights = creator_sum
        .into_iter()
        .map(|(creator, (sum, count))| (creator, sum / (count + 2.0)))
        .collect();
    (tag_weights, creator_weights)
}

fn compute_cooldowns(events: &[EventRecord], now_ms: i64) -> HashMap<&str, f32> {
    let mut penalties: HashMap<&str, f32> = HashMap::new();
    for event in events {
        if event.action != Action::Pass {
            continue;
        }
        let penalty = 2.4 * decay(now_ms, event.ts_ms, PASS_HALF_LIFE_DAYS);
        let slot = penalties.entry(event.stem.as_str()).or_insert(0.0);
        *slot = slot.max(penalty);
    }
    penalties
}

fn merged_tags(
    card: &CardProfile,
    ui_tags: &HashMap<String, Vec<String>>,
    ai_tags: &HashMap<String, AiTagRecord>,
) -> Vec<(String, f32)> {
    let mut map: HashMap<String, f32> = HashMap::new();
    for tag in &card.tags {
        insert_tag(&mut map, tag, 1.0);
    }
    if let Some(list) = ui_tags.get(&card.stem) {
        for tag in list {
            insert_tag(&mut map, tag, 1.2);
        }
    }
    if let Some(record) = ai_tags.get(&card.stem) {
        for tag in &record.tags {
            insert_tag(&mut map, tag, 1.6);
        }
    }
    map.into_iter().collect()
}

fn insert_tag(map: &mut HashMap<String, f32>, raw: &str, weight: f32) {
    let norm = raw.trim().to_lowercase();
    if norm.is_empty() {
        return;
    }
    let entry = map.entry(norm).or_insert(0.0);
    *entry = entry.max(weight);
}

fn decay(now_ms: i64, then_ms: i64, half_life_days: f64) -> f32 {
    let age_days = ((now_ms - then_ms).max(0) as f64) / DAY_MS;
    (0.5_f64.powf(age_days / half_life_days)) as f32
}
