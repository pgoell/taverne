/// The cards: the list from the index, reading, creating from fields or a PNG,
/// changing, renaming and deleting.
pub mod cards;
/// The groups of characters, their chats, and turning a character's chat into
/// a group chat.
pub mod groups;
/// Importing from any card file or a card site's URL, copying, and saving
/// the lorebook a card embeds.
pub mod imports;
/// The pictures: in full, as a thumbnail, replaced, and exported as a PNG or JSON card.
pub mod pictures;
/// How much each character was chatted with, and working it out again.
pub mod stats;
/// The tags of the character list, which characters and groups carry them,
/// and which tags are folders.
pub mod tags;
