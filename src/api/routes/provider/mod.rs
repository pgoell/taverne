/// Where replies come from: the chosen provider, its keys and models, and
/// the connection profiles.
pub mod connection;
/// The Data Bank: the files chats draw on, global, per character and per
/// chat.
pub mod data_bank;
/// Discover recommender ranking, persisted swipe events, card embeddings, and
/// GLM-5.2 library retagging.
pub mod discover;
/// The built-in extensions: what each keeps in `extension_settings`.
pub mod extensions;
/// The vector storage settings: who embeds, and what is brought back.
pub mod vectors;
