/// The Data Bank: the files a chat draws on, global, per character and per
/// chat.
pub mod bank;
/// Cutting messages and files into the chunks that are embedded.
pub mod chunks;
/// One turn's retrieval: chat memory, the Data Bank and vectorized world info.
pub mod recall;
/// The vector storage settings.
pub mod settings;
