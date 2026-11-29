/// Character cards: in PNG files, JSON files, and CharX and BYAF archives.
pub mod card;
/// Chats stored as `.jsonl` files.
pub mod chat;
/// Chats from other programs, and from SillyTavern itself, turned into the
/// `.jsonl` SillyTavern's import writes.
pub mod import;
/// The lorebook file made of the lorebook a card embeds.
pub mod lorebook;
/// Pictures: cropping one on upload, cutting its thumbnail, and naming its
/// media type.
pub mod picture;
/// A set of quick replies, as a file of the `QuickReplies` folder holds it.
pub mod quick_reply;
