//! The commands over the two set lists a script can change: the global one
//! and the chat's own.

use super::{missing, site, store, switch, unnamed_set};
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::settings::quick_replies::{Config, SetLink};

/// The six commands that turn a set on and off, for every chat and for this
/// one.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["qr-set"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(toggle_global),
    },
    Command {
        names: &["qr-set-on"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(add_global),
    },
    Command {
        names: &["qr-set-off"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(remove_global),
    },
    Command {
        names: &["qr-chat-set"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(toggle_chat),
    },
    Command {
        names: &["qr-chat-set-on"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(add_chat),
    },
    Command {
        names: &["qr-chat-set-off"],
        shape: Shape::WHOLE,
        named: SHOWN,
        act: Act::Now(remove_chat),
    },
];

/// Whether the set's buttons are shown where a call adds it.
const SHOWN: &[Arg] = &[switch("visible")];

/// What a call does to a set list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Change {
    /// Takes the set out when the list has it, and adds it otherwise.
    Toggle,
    Add,
    Remove,
}

impl Change {
    /// The list with the set `name` as this change leaves it.
    fn made(self, config: &mut Config, name: &str, visible: bool) {
        let held = config.set_list.iter().position(|link| link.set == name);
        match (self, held) {
            (Self::Toggle | Self::Remove, Some(at)) => {
                config.set_list.remove(at);
            }
            (Self::Toggle | Self::Add, None) => {
                config.set_list.push(SetLink::new(name, visible));
            }
            (Self::Add, Some(_)) | (Self::Remove, None) => {}
        }
    }
}

/// `/qr-set MySet`: takes the set out of the list every chat shows, or adds
/// it when it is not in it. `visible=false` adds it with its buttons hidden.
fn toggle_global(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    global(call, Change::Toggle)
}

/// `/qr-set-on MySet`: adds the set to the list every chat shows.
fn add_global(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    global(call, Change::Add)
}

/// `/qr-set-off MySet`: takes the set out of the list every chat shows.
fn remove_global(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    global(call, Change::Remove)
}

/// `/qr-chat-set MySet`: the same for the list this chat alone shows, which
/// lives in its own `chat_metadata`.
fn toggle_chat(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    chat(call, Change::Toggle)
}

/// `/qr-chat-set-on MySet`: adds the set to the list this chat shows.
fn add_chat(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    chat(call, Change::Add)
}

/// `/qr-chat-set-off MySet`: takes the set out of the list this chat shows.
fn remove_chat(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    chat(call, Change::Remove)
}

fn global(call: &mut Call<'_, '_>, change: Change) -> Result<Value, Error> {
    let Some((name, visible)) = asked(call)? else {
        return Ok(missing());
    };
    store::change_global(call.run.state(), |config| {
        change.made(config, &name, visible);
    })?;
    Ok(Value::default())
}

fn chat(call: &mut Call<'_, '_>, change: Change) -> Result<Value, Error> {
    let Some((name, visible)) = asked(call)? else {
        return Ok(missing());
    };
    let site = site(call);
    store::change_chat(call.run.state(), &site, |config| {
        change.made(config, &name, visible);
    })?;
    Ok(Value::default())
}

/// The set a call names and whether its buttons are shown, or `None` when no
/// file carries that name: SillyTavern refuses a set it cannot find, and a
/// list that named one would hide its buttons anyway.
fn asked(call: &Call<'_, '_>) -> Result<Option<(String, bool)>, Error> {
    let Some(set) = unnamed_set(call)? else {
        return Ok(None);
    };
    let visible = !call.named.is_off("visible");
    Ok(Some((set.name, visible)))
}
