use serde_json::Value as Json;

use super::super::{Command, change, given, refused, settings};
use super::{SOURCE, Shelf, every, found, store, url_of};
use crate::extensions::script::commands::{Act, Arg, Call};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value;
use crate::format::chat::Timestamp;
use crate::prompt::injection::vectors::bank::{disabled, set_disabled};
use crate::store::data_dir::attachments::Attachments;

/// The files of the Data Bank: listing them, reading one, putting one in,
/// writing over one, taking one out, and switching one off.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["db-list", "databank-list", "data-bank-list"],
        shape: Shape::NONE,
        named: &[SOURCE, Arg::text("field").among(&["url", "name"])],
        act: Act::Now(list),
    },
    Command {
        names: &["db-get", "databank-get", "data-bank-get"],
        shape: Shape::WHOLE,
        named: &[SOURCE],
        act: Act::Now(get),
    },
    Command {
        names: &["db-add", "databank-add", "data-bank-add"],
        shape: Shape::WHOLE,
        named: &[SOURCE, Arg::text("name")],
        act: Act::Now(add),
    },
    Command {
        names: &["db-update", "databank-update", "data-bank-update"],
        shape: Shape::WHOLE,
        named: &[SOURCE, Arg::text("url"), Arg::text("name")],
        act: Act::Later(|call| Box::pin(update(call))),
    },
    Command {
        names: &["db-delete", "databank-delete", "data-bank-delete"],
        shape: Shape::WHOLE,
        named: &[SOURCE],
        act: Act::Later(|call| Box::pin(delete(call))),
    },
    Command {
        names: &["db-disable", "databank-disable", "data-bank-disable"],
        shape: Shape::WHOLE,
        named: &[SOURCE],
        act: Act::Now(disable),
    },
    Command {
        names: &["db-enable", "databank-enable", "data-bank-enable"],
        shape: Shape::WHOLE,
        named: &[SOURCE],
        act: Act::Now(enable),
    },
];

/// `/db-list` answers the URL of every file of the Data Bank as a JSON
/// array. `source=` lists one shelf alone, and `field=name` answers the
/// names rather than the URLs. A switched-off file is listed too.
fn list(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let entries = match Shelf::asked(call) {
        Some(shelf) => shelf.entries(call)?,
        None => every(call)?,
    };
    let field = match call.named.text("field").unwrap_or_default().as_str() {
        "name" => "name",
        _ => "url",
    };
    let listed: Vec<Json> = entries
        .iter()
        .map(|entry| entry[field].clone())
        .map(|held| match held {
            Json::Null => Json::String(String::new()),
            held => held,
        })
        .collect();
    Ok(Value::Text(Json::Array(listed).to_string()))
}

/// `/db-get notes.txt` answers the text of that file, by its name or its URL.
/// A file the Data Bank does not hold answers nothing, as SillyTavern's does
/// after its warning.
fn get(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        return Err(Error::refused("/db-get needs a file's name or URL"));
    };
    let Some(entry) = on_shelves(call, &wanted)? else {
        return Ok(Value::default());
    };
    let text = Attachments::new(call.run.state().data().clone())
        .text(&url_of(&entry))
        .map_err(refused)?;
    Ok(Value::Text(text))
}

/// `/db-add name=notes.txt source=global <text>` keeps the text as a file of
/// the Data Bank and answers its URL. Without `source=` it goes on the
/// chat's own shelf, and without `name=` it is named for this moment, as
/// SillyTavern names one.
fn add(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let name = call
        .named
        .text("name")
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| moment(call));
    let entry = store(call, &name, &text)?;
    let url = url_of(&entry);
    Shelf::written(call).add(call, entry)?;
    Ok(Value::Text(url))
}

/// `/db-update name=notes.txt <text>` writes the text over that file of the
/// Data Bank, under the name it already carries, and answers the URL it now
/// has. `url=` names it by URL instead. A file the shelf does not hold
/// answers nothing.
async fn update(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let text = call.text();
    let shelf = Shelf::written(call);
    let entries = shelf.entries(call)?;
    let named = ["url", "name"]
        .iter()
        .filter_map(|key| call.named.text(key))
        .find_map(|wanted| found(&entries, &wanted));
    let Some(entry) = named else {
        return Ok(Value::default());
    };
    let old = url_of(&entry);
    let name = entry["name"].as_str().unwrap_or_default().to_owned();
    let written = store(call, &name, &text)?;
    let url = url_of(&written);
    shelf.add(call, written)?;
    let gone = shelf.remove(call, &old)?;
    if gone {
        forget(call, &old).await;
    }
    Ok(Value::Text(url))
}

/// `/db-delete notes.txt` takes that file off the shelf and deletes it and
/// its chunks. It answers nothing, as SillyTavern's does.
async fn delete(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        return Err(Error::refused("/db-delete needs a file's name or URL"));
    };
    let shelf = Shelf::written(call);
    let entries = shelf.entries(call)?;
    let Some(entry) = found(&entries, &wanted) else {
        return Ok(Value::default());
    };
    let url = url_of(&entry);
    if shelf.remove(call, &url)? {
        forget(call, &url).await;
    }
    Ok(Value::default())
}

/// `/db-disable notes.txt` switches that file off, so no chat draws on it.
/// It answers nothing.
fn disable(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    switch(call, "/db-disable", true)
}

/// `/db-enable notes.txt` switches that file back on. It answers nothing.
fn enable(call: &mut Call<'_, '_>) -> Result<Value, Error> {
    switch(call, "/db-enable", false)
}

/// Puts the file `given` names on `extension_settings.disabled_attachments`
/// or takes it off, which is the one list both switches write.
fn switch(call: &mut Call<'_, '_>, name: &str, off: bool) -> Result<Value, Error> {
    let Some(wanted) = given(call) else {
        return Err(Error::refused(format!("{name} needs a file's name or URL")));
    };
    let Some(entry) = on_shelves(call, &wanted)? else {
        return Ok(Value::default());
    };
    let url = url_of(&entry);
    let held = disabled(&settings(call)?);
    if held.contains(&url) != off {
        change(call, |settings| {
            set_disabled(settings, &url, off);
            Ok(())
        })?;
    }
    Ok(Value::default())
}

/// The file `wanted` names, on the shelf `source=` says or on all three.
fn on_shelves(call: &Call<'_, '_>, wanted: &str) -> Result<Option<Json>, Error> {
    let entries = match Shelf::asked(call) {
        Some(shelf) => shelf.entries(call)?,
        None => every(call)?,
    };
    Ok(found(&entries, wanted))
}

/// Deletes the file and its chunks, as `deleteAttachment` does. The entry is
/// already gone, so nothing names what is left and a failure is logged rather
/// than answered.
async fn forget(call: &Call<'_, '_>, url: &str) {
    let data = call.run.state().data();
    if let Err(error) = Attachments::new(data.clone()).delete(url) {
        tracing::warn!(%url, %error, "a Data Bank file was not deleted");
    }
    super::vectors::forget(call, url).await;
}

/// The name a file added without one carries: the moment it was added.
///
/// SillyTavern names it `new Date().toLocaleString()`, which reads
/// differently in every locale the browser runs in, so taverne writes the one
/// form its own messages carry.
fn moment(call: &Call<'_, '_>) -> String {
    Timestamp::from_unix_millis(call.run.context().clock.now).to_iso()
}
