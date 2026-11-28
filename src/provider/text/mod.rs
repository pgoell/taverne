/// The client for one text completions endpoint.
pub mod client;
/// The sampler preset, and which server takes which setting.
pub mod samplers;
/// Cutting a completion at its first stop string.
pub(crate) mod stops;
