use std::collections::{HashMap, HashSet};

use super::rank::RankInput;
use super::store::{Action, AiTagRecord, EventRecord};
use super::tfidf::{SparseVec, build_corpus};
use crate::store::index::{CardProfile, ChatEngagement};

const DAY_MS: f64 = 86_400_000.0;
const PASS_COOLDOWN: f32 = 6.0;
const PASS_HALF_LIFE_DAYS: f64 = 21.0;
const CHAT_HALF_LIFE_DAYS: f64 = 60.0;
const CHAT_COOLDOWN: f32 = 5.0;
const CHAT_COOLDOWN_HALF_LIFE_DAYS: f64 = 4.0;
const LEAVE_OUT_EPSILON: f32 = 1e-6;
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
    pub unit_embeddings: HashMap<&'a str, Vec<f32>>,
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
            unit_embeddings: embeddings,
        }
    }

    pub fn similarity(&self, a: &str, b: &str) -> f32 {
        let sparse = match (self.tfidf.get(a), self.tfidf.get(b)) {
            (Some(va), Some(vb)) => va.cosine(vb),
            _ => 0.0,
        };
        let dense = self
            .unit_embeddings
            .get(a)
            .zip(self.unit_embeddings.get(b))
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
    pub meta: MetaAffinityTotals,
    pub cooldowns: HashMap<&'a str, f32>,
    pub seen: HashSet<&'a str>,
}

impl<'a> UserSignals<'a> {
    pub fn build(input: &'a RankInput<'a>, features: &Features<'a>) -> Self {
        let affinities = compute_affinities(input);
        let (positives, negatives) = build_anchors(&affinities, &features.by_stem);
        let session = session_signals(input.events, input.session_id);
        let meta = build_meta_weights(&affinities, features);
        let cooldowns = compute_cooldowns(input);
        let seen = input
            .events
            .iter()
            .map(|event| event.stem.as_str())
            .collect();
        Self {
            positives,
            negatives,
            session,
            meta,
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

#[derive(Clone, Copy)]
struct TagTotal {
    sum: f32,
    count: f32,
    idf_factor: f32,
}

#[derive(Clone, Copy)]
struct CreatorTotal {
    sum: f32,
    count: f32,
}

pub(crate) struct MetaAffinityTotals {
    tags: HashMap<String, TagTotal>,
    creators: HashMap<String, CreatorTotal>,
    clamped_affinities: HashMap<String, f32>,
}

impl MetaAffinityTotals {
    pub fn tag_weight_excluding(&self, stem: &str, tag: &str, card_boost: f32) -> Option<f32> {
        let mut total = *self.tags.get(tag)?;
        if let Some(&self_aff) = self.clamped_affinities.get(stem) {
            total.sum -= self_aff * card_boost;
            total.count -= card_boost;
        }
        (total.count > LEAVE_OUT_EPSILON)
            .then(|| (total.sum / (total.count + 3.0)) * total.idf_factor)
    }

    pub fn creator_weight_excluding(&self, stem: &str, creator_key: &str) -> f32 {
        let Some(mut total) = self.creators.get(creator_key).copied() else {
            return 0.0;
        };
        if let Some(&self_aff) = self.clamped_affinities.get(stem) {
            total.sum -= self_aff;
            total.count -= 1.0;
        }
        if total.count <= LEAVE_OUT_EPSILON {
            return 0.0;
        }
        total.sum / (total.count + 2.0)
    }
}

fn build_meta_weights(
    affinities: &HashMap<String, f32>,
    features: &Features<'_>,
) -> MetaAffinityTotals {
    let total_cards = features.by_stem.len().max(1) as f32;
    let mut tag_df: HashMap<&str, u32> = HashMap::new();
    for list in features.tags.values() {
        for (tag, _) in list {
            *tag_df.entry(tag.as_str()).or_insert(0) += 1;
        }
    }

    let mut tag_sums: HashMap<String, (f32, f32)> = HashMap::new();
    let mut creators: HashMap<String, CreatorTotal> = HashMap::new();
    let mut clamped_affinities: HashMap<String, f32> = HashMap::new();
    for (stem, &aff) in affinities {
        let clamped = aff.clamp(-3.0, 4.0);
        let mut contributed = false;
        if let Some(list) = features.tags.get(stem.as_str()) {
            for (tag, boost) in list {
                let entry = tag_sums.entry(tag.clone()).or_insert((0.0, 0.0));
                entry.0 += clamped * boost;
                entry.1 += *boost;
                contributed = true;
            }
        }
        if let Some(card) = features.by_stem.get(stem.as_str()) {
            let creator = card.creator.trim().to_lowercase();
            if !creator.is_empty() {
                let entry = creators.entry(creator).or_insert(CreatorTotal {
                    sum: 0.0,
                    count: 0.0,
                });
                entry.sum += clamped;
                entry.count += 1.0;
                contributed = true;
            }
        }
        if contributed {
            clamped_affinities.insert(stem.clone(), clamped);
        }
    }

    let tags = tag_sums
        .into_iter()
        .map(|(tag, (sum, count))| {
            let df = tag_df.get(tag.as_str()).copied().unwrap_or(1) as f32;
            let idf = ((total_cards + 1.0) / (df + 1.0)).ln().clamp(0.25, 3.0);
            (
                tag,
                TagTotal {
                    sum,
                    count,
                    idf_factor: idf / 2.0,
                },
            )
        })
        .collect();
    MetaAffinityTotals {
        tags,
        creators,
        clamped_affinities,
    }
}

fn compute_cooldowns<'a>(input: &RankInput<'a>) -> HashMap<&'a str, f32> {
    let mut pass_penalties: HashMap<&'a str, f32> = HashMap::new();
    let mut chat_penalties: HashMap<&'a str, f32> = HashMap::new();
    let mut record_chat = |stem: &'a str, penalty: f32| {
        let slot = chat_penalties.entry(stem).or_insert(0.0);
        *slot = slot.max(penalty);
    };
    for event in input.events {
        match event.action {
            Action::Pass => {
                let penalty = PASS_COOLDOWN * decay(input.now_ms, event.ts_ms, PASS_HALF_LIFE_DAYS);
                *pass_penalties.entry(event.stem.as_str()).or_insert(0.0) += penalty;
            }
            Action::Chat => record_chat(
                event.stem.as_str(),
                CHAT_COOLDOWN * decay(input.now_ms, event.ts_ms, CHAT_COOLDOWN_HALF_LIFE_DAYS),
            ),
            Action::Fav | Action::Delete => {}
        }
    }
    for (stem, eng) in input.engagement {
        if eng.chat_count > 0 && eng.last_modified_ms > 0 {
            record_chat(
                stem.as_str(),
                CHAT_COOLDOWN
                    * decay(
                        input.now_ms,
                        eng.last_modified_ms,
                        CHAT_COOLDOWN_HALF_LIFE_DAYS,
                    ),
            );
        }
    }
    for (stem, penalty) in chat_penalties {
        *pass_penalties.entry(stem).or_insert(0.0) += penalty;
    }
    pass_penalties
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
