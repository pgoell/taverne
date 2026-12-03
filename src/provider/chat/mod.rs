/// Anthropic's Messages API.
pub mod claude;
/// The OpenAI-style chat completion APIs: OpenAI's own, Mistral, Groq,
/// DeepSeek, xAI, Perplexity, Cohere, SubQ and a server of the user's choosing.
pub mod compatible;
/// One client for whichever chat provider the connection names.
pub mod connect;
/// Google AI Studio's Gemini API.
pub mod gemini;
/// OpenRouter's chat completions API.
pub mod openrouter;
