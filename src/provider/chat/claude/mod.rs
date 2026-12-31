/// The client for Anthropic's Messages API.
pub mod client;
/// The stream of a reply, read from its events.
mod events;
/// A request as the Messages API takes it.
pub(crate) mod wire;
