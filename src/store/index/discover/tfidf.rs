use std::collections::{HashMap, HashSet};

const MAX_TERMS: usize = 64;

const STOP_WORDS: &[&str] = &[
    "the",
    "and",
    "for",
    "that",
    "with",
    "this",
    "from",
    "are",
    "was",
    "were",
    "have",
    "has",
    "had",
    "not",
    "but",
    "you",
    "your",
    "yours",
    "she",
    "her",
    "hers",
    "him",
    "his",
    "they",
    "them",
    "their",
    "theirs",
    "its",
    "our",
    "ours",
    "who",
    "whom",
    "whose",
    "which",
    "what",
    "when",
    "where",
    "why",
    "how",
    "all",
    "any",
    "both",
    "each",
    "few",
    "more",
    "most",
    "other",
    "some",
    "such",
    "only",
    "own",
    "same",
    "than",
    "too",
    "very",
    "can",
    "will",
    "just",
    "should",
    "now",
    "into",
    "over",
    "after",
    "before",
    "between",
    "under",
    "again",
    "further",
    "then",
    "once",
    "here",
    "there",
    "about",
    "above",
    "below",
    "through",
    "during",
    "while",
    "because",
    "against",
    "until",
    "out",
    "off",
    "down",
    "back",
    "still",
    "even",
    "also",
    "well",
    "like",
    "make",
    "made",
    "take",
    "takes",
    "get",
    "gets",
    "one",
    "two",
    "first",
    "would",
    "could",
    "been",
    "being",
    "does",
    "did",
    "doing",
    "char",
    "user",
    "name",
    "tags",
    "creator",
    "description",
    "personality",
    "scenario",
    "greeting",
];

/// L2-normalized sparse TF-IDF vector, sorted by term id for linear-time dot
/// products.
#[derive(Clone, Debug, Default)]
pub struct SparseVec {
    entries: Vec<(u32, f32)>,
}

impl SparseVec {
    /// Cosine similarity between two L2-normalized sparse vectors.
    pub fn cosine(&self, other: &Self) -> f32 {
        let mut i = 0;
        let mut j = 0;
        let mut dot = 0.0_f32;
        while i < self.entries.len() && j < other.entries.len() {
            let (ta, wa) = self.entries[i];
            let (tb, wb) = other.entries[j];
            if ta == tb {
                dot += wa * wb;
                i += 1;
                j += 1;
            } else if ta < tb {
                i += 1;
            } else {
                j += 1;
            }
        }
        dot
    }
}

/// Builds normalized sparse TF-IDF vectors for every `(stem, text)` document.
pub fn build_corpus(docs: &[(String, &str)]) -> HashMap<String, SparseVec> {
    if docs.is_empty() {
        return HashMap::new();
    }
    let stops: HashSet<&str> = STOP_WORDS.iter().copied().collect();
    let mut vocab: HashMap<String, u32> = HashMap::new();
    let mut df: Vec<u32> = Vec::new();
    let mut term_counts: Vec<(&str, HashMap<u32, u32>)> = Vec::with_capacity(docs.len());

    for (stem, text) in docs {
        let counts = count_terms(text, &stops, &mut vocab, &mut df);
        term_counts.push((stem.as_str(), counts));
    }

    let n = docs.len() as f32;
    let idf: Vec<f32> = df
        .into_iter()
        .map(|freq| ((n + 1.0) / (freq as f32 + 1.0)).ln() + 1.0)
        .collect();

    term_counts
        .into_iter()
        .map(|(stem, counts)| (stem.to_owned(), to_sparse(counts, &idf)))
        .collect()
}

fn count_terms(
    text: &str,
    stops: &HashSet<&str>,
    vocab: &mut HashMap<String, u32>,
    df: &mut Vec<u32>,
) -> HashMap<u32, u32> {
    let mut counts: HashMap<u32, u32> = HashMap::new();
    for token in tokenize(text) {
        if stops.contains(token.as_str()) {
            continue;
        }
        let id = match vocab.get(&token) {
            Some(&id) => id,
            None => {
                let id = u32::try_from(df.len()).unwrap_or(u32::MAX);
                vocab.insert(token, id);
                df.push(0);
                id
            }
        };
        let entry = counts.entry(id).or_insert(0);
        if *entry == 0
            && let Some(slot) = df.get_mut(id as usize)
        {
            *slot += 1;
        }
        *entry += 1;
    }
    counts
}

fn to_sparse(counts: HashMap<u32, u32>, idf: &[f32]) -> SparseVec {
    let mut weighted: Vec<(u32, f32)> = counts
        .into_iter()
        .filter_map(|(id, tf)| {
            let weight = (1.0 + (tf as f32).ln()) * *idf.get(id as usize)?;
            Some((id, weight))
        })
        .collect();
    weighted.sort_by(|a, b| b.1.total_cmp(&a.1));
    weighted.truncate(MAX_TERMS);
    let norm = weighted
        .iter()
        .map(|(_, weight)| weight * weight)
        .sum::<f32>()
        .sqrt();
    if norm > 0.0 {
        for (_, weight) in &mut weighted {
            *weight /= norm;
        }
    }
    weighted.sort_by_key(|(id, _)| *id);
    SparseVec { entries: weighted }
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                current.push(lower);
            }
        } else if !current.is_empty() {
            push_valid(&mut tokens, std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        push_valid(&mut tokens, current);
    }
    tokens
}

fn push_valid(tokens: &mut Vec<String>, token: String) {
    let len = token.chars().count();
    if (3..=24).contains(&len) && !token.chars().all(|c| c.is_ascii_digit()) {
        tokens.push(token);
    }
}
