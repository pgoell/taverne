/// The builder: story string, examples, chat and reply prefix in one string.
pub mod build;
/// The chat history as the prompt writes it.
pub mod chat;
/// The example dialogue, split into blocks and wrapped for instruct mode.
pub mod examples;
/// The chat history cut to fit the context, and what opens the reply.
pub mod history;
/// The settings a text completion prompt is built with.
pub mod options;
/// The strings a reply stops at, and what it goes through before it reaches
/// the chat.
pub mod reply;
