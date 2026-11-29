use utoipa::openapi::schema::{AllOfBuilder, ObjectBuilder, OneOfBuilder, Schema, Type};
use utoipa::openapi::{Ref, RefOr};
use utoipa::{PartialSchema, ToSchema};

use super::super::turn::tools::Called;
use super::super::{Done, Piece, Saved};
use super::{Round, Speaker};
use crate::api::error::Error;

/// The data of one event of a group's reply stream, for the API document. Its
/// `type` is the event's name. The events come from the reply code that a
/// character's chat shares, so no value of this type is ever built; it only
/// names their shapes in one place.
pub struct GroupStreamed;

impl PartialSchema for GroupStreamed {
    fn schema() -> RefOr<Schema> {
        OneOfBuilder::new()
            .description(Some(
                "One event of a group's reply stream, as the event's data. Its `type` is the event's name.",
            ))
            .item(tagged::<Saved>("saved"))
            .item(tagged::<Speaker>("speaker"))
            .item(tagged::<Piece>("text"))
            .item(tagged::<Piece>("reasoning"))
            .item(tagged::<Called>("tools"))
            .item(tagged::<Done>("done"))
            .item(tagged::<Round>("round"))
            .item(tagged::<Error>("failed"))
            .into()
    }
}

impl ToSchema for GroupStreamed {
    fn name() -> std::borrow::Cow<'static, str> {
        "reply.GroupStreamed".into()
    }

    fn schemas(schemas: &mut Vec<(String, RefOr<Schema>)>) {
        collect::<Saved>(schemas);
        collect::<Speaker>(schemas);
        collect::<Piece>(schemas);
        collect::<Called>(schemas);
        collect::<Done>(schemas);
        collect::<Round>(schemas);
        collect::<Error>(schemas);
    }
}

/// `T`'s schema with a `type` that holds only `name`, the shape serde's
/// internally tagged enums write.
fn tagged<T: ToSchema>(name: &str) -> Schema {
    AllOfBuilder::new()
        .item(Ref::from_schema_name(T::name()))
        .item(
            ObjectBuilder::new()
                .property(
                    "type",
                    ObjectBuilder::new()
                        .schema_type(Type::String)
                        .enum_values(Some([name])),
                )
                .required("type"),
        )
        .into()
}

fn collect<T: ToSchema>(schemas: &mut Vec<(String, RefOr<Schema>)>) {
    schemas.push((T::name().into_owned(), T::schema()));
    T::schemas(schemas);
}
