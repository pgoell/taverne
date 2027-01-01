use serde_json::{Map, Value as Json};

use super::{RETURN, returned};
use crate::extensions::script::commands::{AS_TYPE, Act, Answer, Arg, Call, Command, Kind};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::scope::convert;
use crate::extensions::script::run::value::{Value, from_json};
use crate::prompt::macros::context::variables::Store;

const KEY: Arg = Arg::text("key").of(Kind::VarName);
const NAME: Arg = Arg::text("name").of(Kind::VarName);

/// The chat's own variables and the ones every chat shares: the two stores
/// `public/scripts/variables.js` keeps, which the `{{setvar}}` family of
/// macros reads and writes through the same [`Variables`] the run borrows
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/variables.js#L22>).
/// The route saves them when the run ends, so a prompt built during the run
/// and the script cannot disagree.
///
/// [`Variables`]: crate::prompt::macros::context::variables::Variables
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["setvar", "setchatvar"],
        shape: Shape::WHOLE,
        named: &[KEY, NAME, Arg::text("index"), AS_TYPE],
        act: Act::Now(|call| set(call, Store::Chat)),
    },
    Command {
        names: &["setglobalvar"],
        shape: Shape::WHOLE,
        named: &[KEY, NAME, Arg::text("index"), AS_TYPE],
        act: Act::Now(|call| set(call, Store::Global)),
    },
    Command {
        names: &["getvar", "getchatvar"],
        shape: Shape::WHOLE,
        named: &[KEY, Arg::text("index")],
        act: Act::Now(|call| get(call, Store::Chat)),
    },
    Command {
        names: &["getglobalvar"],
        shape: Shape::WHOLE,
        named: &[KEY, Arg::text("index")],
        act: Act::Now(|call| get(call, Store::Global)),
    },
    Command {
        names: &["addvar", "addchatvar"],
        shape: Shape::WHOLE,
        named: &[KEY, NAME],
        act: Act::Now(|call| add(call, Store::Chat)),
    },
    Command {
        names: &["addglobalvar"],
        shape: Shape::WHOLE,
        named: &[KEY, NAME],
        act: Act::Now(|call| add(call, Store::Global)),
    },
    Command {
        names: &["incvar", "incchatvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| step(call, Store::Chat, 1)),
    },
    Command {
        names: &["incglobalvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| step(call, Store::Global, 1)),
    },
    Command {
        names: &["decvar", "decchatvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| step(call, Store::Chat, -1)),
    },
    Command {
        names: &["decglobalvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| step(call, Store::Global, -1)),
    },
    Command {
        names: &["flushvar", "flushchatvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| flush(call, Store::Chat)),
    },
    Command {
        names: &["flushglobalvar"],
        shape: Shape::WHOLE,
        named: &[],
        act: Act::Now(|call| flush(call, Store::Global)),
    },
    Command {
        names: &["listvar", "listchatvar"],
        shape: Shape::NONE,
        named: &[
            Arg::text("scope").among(&["all", "local", "global"]),
            RETURN,
        ],
        act: Act::Later(list),
    },
];

/// `/setvar key=color green`: stores the value and hands it on. With `index=`
/// the value goes into the list or the dictionary the name holds, as the JSON
/// type `as=` names.
fn set(call: &mut Call<'_, '_>, store: Store) -> Result<Value, Error> {
    let name = written_name(call)?;
    let value = call.text();
    let index = call.named.text("index");
    let variables = call.run.variables();
    match index {
        Some(index) => {
            let typed = convert(&value, call.named.text("as").as_deref());
            variables.write_at(store, &name, &index, typed);
        }
        None => variables.write(store, &name, Json::String(value.clone())),
    }
    Ok(Value::Text(value))
}

/// `/getvar height` and `/getvar key=height`: the stored value, read the way
/// JavaScript reads it, so a name holding nothing reads as the empty string.
fn get(call: &mut Call<'_, '_>, store: Store) -> Result<Value, Error> {
    let name = call
        .named
        .text("key")
        .unwrap_or_else(|| call.first().text());
    let index = call.named.text("index");
    let variables = call.run.variables();
    Ok(Value::Text(match index {
        Some(index) => variables.read_at(store, &name, &index),
        None => variables.read(store, &name),
    }))
}

/// `/addvar key=score 10`: one more item where the name holds a list, the sum
/// where both sides read as numbers, and the two of them joined otherwise.
fn add(call: &mut Call<'_, '_>, store: Store) -> Result<Value, Error> {
    let name = written_name(call)?;
    let value = Json::String(call.text());
    Ok(Value::Text(call.run.variables().add(store, &name, &value)))
}

/// `/incvar score` and `/decvar score`: SillyTavern adds the number `by` to
/// the name through the same path `/addvar` takes, so a name holding a list
/// gets the number appended
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/variables.js#L196>).
fn step(call: &mut Call<'_, '_>, store: Store, by: i64) -> Result<Value, Error> {
    let name = call.first().text();
    let value = Json::from(by);
    Ok(Value::Text(call.run.variables().add(store, &name, &value)))
}

/// `/flushvar score`: takes the name out of the store, and leaves a name it
/// does not carry alone.
fn flush(call: &mut Call<'_, '_>, store: Store) -> Result<Value, Error> {
    let name = call.first().text();
    call.run.variables().delete(store, &name);
    Ok(Value::default())
}

/// `/listvar`: both stores, filtered by `scope=`, as text or as the list of
/// `{key, value, scope}` objects `return=object` hands on. SillyTavern shows
/// the text in a popup when nothing asks otherwise.
fn list<'f, 'c, 'r>(call: &'f mut Call<'c, 'r>) -> Answer<'f> {
    Box::pin(async move {
        let scope = call
            .named
            .text("scope")
            .map(|scope| scope.trim().to_lowercase())
            .filter(|scope| !scope.is_empty())
            .unwrap_or_else(|| "all".to_owned());
        let (chat, global) = (
            scope == "all" || scope == "local",
            scope == "all" || scope == "global",
        );
        let text = shown(call, chat, global);
        let object = listed(call);
        returned(call, "popup-html", text, &object).await
    })
}

/// What `/listvar` shows: a heading per store it was asked for, with one
/// `name: value` line per variable, as `listVariablesCallback` builds it.
fn shown(call: &mut Call<'_, '_>, chat: bool, global: bool) -> String {
    let named = call.run.site().chat.clone();
    let variables = call.run.variables();
    let mut parts: Vec<String> = Vec::new();
    if chat {
        let held = lines(variables.store(Store::Chat));
        let shown = held.unwrap_or_else(|| "No local variables".to_owned());
        parts.push(format!("### Local variables ({named}):\n{shown}"));
    }
    if global {
        let held = lines(variables.store(Store::Global));
        let shown = held.unwrap_or_else(|| "No global variables".to_owned());
        parts.push(format!("### Global variables:\n{shown}"));
    }
    parts.join("\n\n")
}

/// One store's variables as the lines the popup shows, or nothing where it
/// holds none.
fn lines(store: &Map<String, Json>) -> Option<String> {
    if store.is_empty() {
        return None;
    }
    Some(
        store
            .iter()
            .map(|(name, value)| format!("{name}: {}", from_json(value)))
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// Both stores as the `{key, value, scope}` objects `return=object` hands on,
/// which SillyTavern builds from both whatever `scope=` said.
fn listed(call: &mut Call<'_, '_>) -> Json {
    let variables = call.run.variables();
    let mut found = Vec::new();
    for (store, named) in [(Store::Chat, "local"), (Store::Global, "global")] {
        for (key, value) in variables.store(store) {
            found.push(serde_json::json!({ "key": key, "value": value, "scope": named }));
        }
    }
    Json::Array(found)
}

/// The name `/setvar` and `/addvar` write to, which `key=` or `name=` gives
/// and which SillyTavern refuses to leave empty
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/variables.js#L48>).
fn written_name(call: &Call<'_, '_>) -> Result<String, Error> {
    call.named
        .any(&["key", "name"])
        .map(Value::text)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| Error::refused("variable name cannot be empty or undefined"))
}
