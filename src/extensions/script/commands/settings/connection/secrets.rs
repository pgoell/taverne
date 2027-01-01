use super::super::{Command, Refused, given, refused, settings};
use crate::extensions::script::commands::{Act, Arg, Call, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::store::settings::profiles::target::Target;
use crate::store::settings::secrets::{Entry, Secrets};

/// The provider keys: writing one, picking which is active, renaming one and
/// deleting one. None of them reads a key back out, which is why
/// `/secret-read` is not here.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["secret-write"],
        shape: Shape::WHOLE,
        named: &[
            Arg::text("key"),
            Arg::text("empty").of(Kind::Bool),
            Arg::text("label"),
        ],
        act: Act::Now(write),
    },
    Command {
        names: &["secret-id", "secret-rotate"],
        shape: Shape::WHOLE,
        named: &[Arg::text("key")],
        act: Act::Now(active),
    },
    Command {
        names: &["secret-rename"],
        shape: Shape::WHOLE,
        named: &[Arg::text("key"), Arg::text("id")],
        act: Act::Now(rename),
    },
    Command {
        names: &["secret-delete"],
        shape: Shape::WHOLE,
        named: &[Arg::text("key")],
        act: Act::Now(delete),
    },
];

/// `/secret-write sk-…` saves a key for the API in force, under the label
/// `label=` gives it, and answers the id it was saved under. `key=` names
/// another provider's key store, and `empty=on` saves the empty key.
fn write(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = store_of(call)?;
    let wanted = given(call).unwrap_or_default();
    let wanted = wanted.trim().to_owned();
    if wanted.is_empty() && !call.named.is_on("empty") {
        return Err(Error::refused("/secret-write needs a key to write"));
    }
    let label = call
        .named
        .text("label")
        .map(|label| label.trim().to_owned())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| "taverne".to_owned());
    changed(call, |secrets| {
        secrets.add(&name, &wanted, &label);
        Ok(secrets
            .list(&name)
            .into_iter()
            .find(|entry| entry.active)
            .map(|entry| entry.id)
            .unwrap_or_default())
    })
}

/// `/secret-id` answers which key of the API in force is active, and
/// `/secret-id <id>` makes that one active, by its id or by its label. It
/// answers the id either way.
fn active(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = store_of(call)?;
    let Some(wanted) = given(call) else {
        let held = Secrets::read(call.run.state().data()).map_err(refused)?;
        return Ok(Value::Text(
            held.list(&name)
                .into_iter()
                .find(|entry| entry.active)
                .map(|entry| entry.id)
                .unwrap_or_default(),
        ));
    };
    let wanted = wanted.trim().to_owned();
    changed(call, |secrets| {
        let Some(found) = by_id_or_label(secrets, &name, &wanted, false) else {
            return Ok(String::new());
        };
        secrets.select(&name, &found);
        Ok(found)
    })
}

/// `/secret-rename spare` gives the key `id=` names the label `spare`, and
/// answers its id. Without `id=` it renames the active key.
fn rename(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = store_of(call)?;
    let Some(label) = given(call) else {
        return Err(Error::refused("/secret-rename needs a new label"));
    };
    let label = label.trim().to_owned();
    let wanted = call.named.text("id").unwrap_or_default().trim().to_owned();
    changed(call, |secrets| {
        let Some(found) = by_id_or_label(secrets, &name, &wanted, true) else {
            return Ok(String::new());
        };
        secrets.rename(&name, &found, &label);
        Ok(found)
    })
}

/// `/secret-delete <id>` deletes the key of that id or label and answers its
/// id. The key left over becomes the active one.
fn delete(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let name = store_of(call)?;
    let wanted = given(call).unwrap_or_default().trim().to_owned();
    changed(call, |secrets| {
        let Some(found) = by_id_or_label(secrets, &name, &wanted, true) else {
            return Ok(String::new());
        };
        secrets.remove(&name, &found);
        Ok(found)
    })
}

/// The key the commands work on: the one `key=` names, else the one the API
/// in force sends, which is SillyTavern's `resolveSecretKey`.
fn store_of(call: &Call<'_, '_>) -> Result<String, Error> {
    if let Some(named) = call.named.text("key") {
        let named = named.trim();
        if !named.is_empty() {
            return Ok(named.to_owned());
        }
    }
    Target::in_force(&settings(call)?)
        .and_then(|target| target.service())
        .map(|service| service.name())
        .ok_or_else(|| {
            Error::refused("no key store is named, and the API in force keeps no key of its own")
        })
}

/// The id of the key `wanted` names: the entry of that id, else the one of
/// that label, else the active one when `fall_back` allows it, which is how
/// SillyTavern's `/secret-rename` and `/secret-delete` read an id they were
/// not given.
fn by_id_or_label(secrets: &Secrets, name: &str, wanted: &str, fall_back: bool) -> Option<String> {
    let held = secrets.list(name);
    let found = held
        .iter()
        .find(|entry| entry.id == wanted)
        .or_else(|| held.iter().find(|entry| entry.label == wanted))
        .or_else(|| fall_back.then(|| held.iter().find(|entry| entry.active))?);
    found.map(|entry: &Entry| entry.id.clone())
}

fn changed(
    call: &Call<'_, '_>,
    change: impl FnOnce(&mut Secrets) -> Result<String, Error>,
) -> Result<Value, Error> {
    Secrets::change(call.run.state().data(), |secrets| {
        change(secrets).map_err(Refused)
    })
    .map(Value::Text)
    .map_err(|Refused(error)| error)
}
