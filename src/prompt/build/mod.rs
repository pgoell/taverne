/// The messages a chat completion request carries.
pub mod chat_completion;
/// The macro context a prompt is built with, read from the card, the persona
/// and the chat.
pub mod context;
/// What a group chat adds to a turn: who speaks, and the group's cards.
pub mod group;
/// The one string a text completion model takes.
pub mod text_completion;
