use axum::response::sse::Event;
use serde::Serialize;
use utoipa::openapi::schema::{OneOfBuilder, Schema};
use utoipa::openapi::{Ref, RefOr};
use utoipa::{PartialSchema, ToSchema};

use super::super::{Streamed, event};
use super::{Round, Speaker};
use crate::api::error::Error;

/// An event only a group's reply stream sends, as the event's data. Its
/// `type` is the event's name.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = reply::GroupEvent)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GroupEvent {
    Speaker(Speaker),
    Round(Round),
    /// The reply could not go on, and the stream ends.
    Failed(Error),
}

impl GroupEvent {
    pub(super) fn event(&self) -> Event {
        let name = match self {
            Self::Speaker(_) => "speaker",
            Self::Round(_) => "round",
            Self::Failed(_) => "failed",
        };
        event(name, self)
    }
}

/// The data of one event of a group's reply stream, for the API document: a
/// character's reply events, which the group's members send through the
/// same code, or one of the group's own. No value of it is built, since each
/// half sends its own events.
pub struct GroupStreamed;

impl PartialSchema for GroupStreamed {
    fn schema() -> RefOr<Schema> {
        OneOfBuilder::new()
            .description(Some(
                "One event of a group's reply stream, as the event's data. Its `type` is the event's name.",
            ))
            .item(Ref::from_schema_name(Streamed::name()))
            .item(Ref::from_schema_name(GroupEvent::name()))
            .into()
    }
}

impl ToSchema for GroupStreamed {
    fn name() -> std::borrow::Cow<'static, str> {
        "reply.GroupStreamed".into()
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        for (name, schema, more) in [
            (
                Streamed::name(),
                Streamed::schema(),
                Streamed::schemas as fn(&mut _),
            ),
            (
                GroupEvent::name(),
                GroupEvent::schema(),
                GroupEvent::schemas,
            ),
        ] {
            schemas.push((name.into_owned(), schema));
            more(schemas);
        }
    }
}
