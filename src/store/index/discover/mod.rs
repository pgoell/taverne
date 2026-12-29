//! Durable Discover recommender storage, local TF-IDF features, and hybrid
//! multi-interest ranking.

pub mod rank;
mod signals;
pub mod store;
pub mod tfidf;

pub use rank::{DeckFilter, DeckMode, RankInput, RankedCard, rank_deck};
pub use store::{Action, AiTagRecord, DiscoverStore, EventRecord, NewEvent};
