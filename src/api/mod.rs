/// The routes, the layers every answer passes through, and the OpenAPI
/// document generated from them.
pub mod app;
/// The one shape every failed answer takes.
pub mod error;
/// The server's settings, read from the environment, and serving until a
/// signal stops it.
pub mod serve;
