//! Reasoning: split out of a streamed reply, kept on the message, and put
//! back into the prompt, as SillyTavern 1.19.0's `reasoning.js` does it.

mod prompt;
mod split;
mod stored;
