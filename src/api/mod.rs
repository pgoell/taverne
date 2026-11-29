/// The routes, the layers every answer passes through, and the OpenAPI
/// document generated from them.
pub mod app;
/// The one shape every failed answer takes.
pub mod error;
/// The checks that keep other sites' pages from reaching taverne: the host
/// names it answers to, and that a write comes from its own pages.
pub mod guard;
/// The routes themselves, a module per thing a chat is set up with.
pub mod routes;
/// The server's settings, read from the environment, and serving until a
/// signal stops it.
pub mod serve;
/// What every route works on, which the router is built with.
pub mod state;
