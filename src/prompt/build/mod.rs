/// The messages a chat completion request carries.
pub mod chat_completion;
/// The macro context a prompt is built with, read from the card, the persona
/// and the chat.
pub mod context;
/// What a group chat adds to a turn: who speaks, and the group's cards.
pub mod group;
/// Reasoning: the template that marks it, splitting it out of a reply, how a
/// message keeps it, and putting it back into the prompt.
pub mod reasoning;
/// The one string a text completion model takes.
pub mod text_completion;
/// Tools: the ones the model may call, running a call, and how a chat keeps
/// the calls.
pub mod tools;
