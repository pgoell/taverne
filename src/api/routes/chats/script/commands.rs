use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::state::Shared;
use crate::extensions::script::commands::{self, Arg, Command};

/// A `key=value` argument a command reads.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Named)]
pub struct Named {
    /// The argument's name, which a command input completes with its `=`.
    pub name: String,
    /// What it takes: `text`, `number`, `bool`, `list`, `dictionary`,
    /// `var_name` or `closure`.
    pub kind: String,
    /// Whether a call has to write it.
    pub required: bool,
    /// The values it takes, for an argument that takes a fixed set, and empty
    /// for one that takes any value.
    pub values: Vec<String>,
}

/// One name a script can call, and what the command under it reads.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = script::Listed)]
pub struct Listed {
    /// The name as a script writes it, without its `/`.
    pub name: String,
    /// The name the command is registered under, which is `name` itself
    /// unless this one is an alias of it.
    pub command: String,
    /// Whether the command reads an unnamed argument of its own.
    pub takes_text: bool,
    /// Its `key=value` arguments, in the order the command declares them.
    pub named: Vec<Named>,
}

fn named_of(arg: &Arg) -> Named {
    Named {
        name: arg.name.to_owned(),
        kind: arg.kind.name().to_owned(),
        required: arg.required,
        values: arg.values.iter().map(|&value| value.to_owned()).collect(),
    }
}

fn listed(name: &str, command: &Command) -> Listed {
    Listed {
        name: name.to_owned(),
        command: command.name().to_owned(),
        takes_text: command.shape.takes_unnamed,
        named: command.named.iter().map(named_of).collect(),
    }
}

/// Every name a script can call, sorted, each with the arguments its command
/// reads.
///
/// This is what a command input completes against, so the server holds the
/// one registry rather than the frontend keeping a copy of it: `/sen`
/// completes to `/send`, and `/sendas ` offers `name=`. An alias is a name of
/// its own here, with `command` naming what it calls. Commands such as
/// `/run` that forward arbitrary arguments list only fixed names.
#[utoipa::path(
    get,
    path = "/script/commands",
    operation_id = "listScriptCommands",
    tag = "scripts",
    responses((status = OK, description = "Every command a script can call.", body = Vec<Listed>)),
)]
async fn list() -> axum::Json<Vec<Listed>> {
    let registry = commands::registry();
    axum::Json(
        registry
            .names()
            .into_iter()
            .filter_map(|name| registry.look_up(name).map(|command| listed(name, command)))
            .collect(),
    )
}

/// The route that serves the command registry.
pub fn routes() -> OpenApiRouter<Shared> {
    OpenApiRouter::new().routes(routes!(list))
}
