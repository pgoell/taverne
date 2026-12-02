//! The commands over the sets a quick reply offers under its own button.

use super::{ID, LABEL, SET, missing, named_set, place, store, switch, written};
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::quick_reply::ContextLink;

/// The three commands over a quick reply's context menu.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["qr-contextadd"],
        shape: Shape::WHOLE,
        named: &[SET, LABEL, ID, switch("chain")],
        act: Act::Now(add),
    },
    Command {
        names: &["qr-contextdel"],
        shape: Shape::WHOLE,
        named: WHICH,
        act: Act::Now(remove),
    },
    Command {
        names: &["qr-contextclear"],
        shape: Shape::WHOLE,
        named: WHICH,
        act: Act::Now(clear),
    },
];

/// Which quick reply's context menu the call works on.
const WHICH: &[Arg] = &[SET, LABEL, ID];

/// `/qr-contextadd set=MySet label=Greet chain=true OtherSet`: offers the
/// other set under the reply's button. `chain=true` sends the reply that was
/// pressed before the one picked from the menu.
fn add(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let offered = call.text().trim().to_owned();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(other) = store::read(call.run.state(), &offered)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, None) else {
        return Ok(missing());
    };
    let chained = call.named.is_on("chain");
    set.replies[at]
        .context_list
        .push(ContextLink::new(other.name, chained));
    written(call, &set)
}

/// `/qr-contextdel set=MySet label=Greet OtherSet`: takes the other set out
/// of the reply's context menu.
fn remove(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let offered = call.text().trim().to_owned();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(other) = store::read(call.run.state(), &offered)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, None) else {
        return Ok(missing());
    };
    let links = &mut set.replies[at].context_list;
    if let Some(held) = links.iter().position(|link| link.set == other.name) {
        links.remove(held);
    }
    written(call, &set)
}

/// `/qr-contextclear set=MySet Greet`: empties the reply's context menu.
fn clear(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let label = call.text();
    let Some(mut set) = named_set(call)? else {
        return Ok(missing());
    };
    let Some(at) = place(call, &set, Some(label.trim())) else {
        return Ok(missing());
    };
    set.replies[at].context_list.clear();
    written(call, &set)
}
