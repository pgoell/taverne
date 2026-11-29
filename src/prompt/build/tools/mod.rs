/// The tool built in, which rolls dice.
pub mod dice;
/// The tools the model may call, and running a call.
pub mod set;
/// How a chat keeps the calls: SillyTavern's `extra.tool_invocations` and the
/// message that holds them.
pub mod stored;
