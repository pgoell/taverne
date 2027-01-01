use super::super::{Command, template};
use crate::extensions::script::commands::{Act, Arg, Call, Kind as ArgKind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::data_dir::Kind;

/// The three templates a text completion prompt is built from, each selected
/// by name and each answering the name in force.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["instruct"],
        shape: Shape::WHOLE,
        named: &[Arg::text("forceGet").of(ArgKind::Bool)],
        act: Act::Now(instruct),
    },
    Command {
        names: &["context"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(context),
    },
    Command {
        names: &["sysprompt", "system-prompt"],
        shape: Shape::WHOLE,
        named: &[Arg::text("forceGet").of(ArgKind::Bool)],
        act: Act::Now(sysprompt),
    },
];

/// `/instruct` answers the instruct template in force, `/instruct name`
/// selects one and turns instruct mode on. With instruct mode off it answers
/// nothing unless `forceGet=on`.
fn instruct(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    template(call, Kind::Instruct, "instruct", true)
}

/// `/context` answers the context template in force, `/context name` selects
/// one. A context template is always in force, so none of it is switched.
fn context(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    template(call, Kind::Context, "context", false)
}

/// `/sysprompt` answers the system prompt in force, `/sysprompt name`
/// selects one and turns the system prompt on. With it off it answers nothing
/// unless `forceGet=on`.
fn sysprompt(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    template(call, Kind::Sysprompt, "sysprompt", true)
}
