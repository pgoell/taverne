//! The commands over the tags of `settings.json`, as SillyTavern's
//! `registerTagsSlashCommands` of `public/scripts/tags.js` registers them
//! (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/tags.js#L2327>).

use std::slice;

use super::site;
use crate::extensions::script::commands::{Act, Arg, Call, Command};
use crate::extensions::script::parse::Shape;
use crate::extensions::script::run::error::Error;
use crate::extensions::script::run::value::Value as Piped;
use crate::store::settings::file::Settings;
use crate::store::settings::tags::{self, Tag};

/// The tags a card carries that SillyTavern never imports,
/// `IMPORT_EXLCUDED_TAGS`.
const NEVER_IMPORTED: [&str; 2] = ["ROOT", "TAVERN"];

/// How many tags one import may bring in, `ANTI_TROLL_MAX_TAGS`.
const MOST_IMPORTED: usize = 50;

/// `power_user.tag_import_setting`, which `/tag-import` follows when it is
/// given no `mode=`.
const IMPORT_SETTING: [&str; 2] = ["power_user", "tag_import_setting"];

/// Which of a card's own tags an import brings in, `tag_import_setting`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    /// SillyTavern asks the user which ones. Nobody can answer a server, so
    /// none are brought in, as a cancelled dialog brings in none.
    Ask,
    /// None.
    None,
    /// Every one, making a tag that is not there yet.
    All,
    /// Only the ones that are tags already.
    OnlyExisting,
}

impl Mode {
    /// The mode `mode=` names, or `None` when it names none.
    fn named(name: &str) -> Option<Self> {
        match name.trim() {
            "ask" => Some(Self::Ask),
            "none" => Some(Self::None),
            "all" => Some(Self::All),
            "existing" => Some(Self::OnlyExisting),
            _ => None,
        }
    }

    /// The mode the settings remember, by the numbers `tag_import_setting`
    /// gives them. An unset or unknown setting is `Ask`, as SillyTavern's
    /// fallback is.
    fn stored(settings: &Settings) -> Self {
        match settings
            .at(&IMPORT_SETTING)
            .and_then(serde_json::Value::as_i64)
        {
            Some(2) => Self::None,
            Some(3) => Self::All,
            Some(4) => Self::OnlyExisting,
            _ => Self::Ask,
        }
    }
}

/// The five commands over the tags.
pub const COMMANDS: &[Command] = &[
    Command {
        names: &["tag-add"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name")],
        act: Act::Now(add),
    },
    Command {
        names: &["tag-remove"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name")],
        act: Act::Now(remove),
    },
    Command {
        names: &["tag-exists"],
        shape: Shape::WHOLE,
        named: &[Arg::text("name")],
        act: Act::Now(exists),
    },
    Command {
        names: &["tag-list"],
        shape: Shape::NONE,
        named: &[Arg::text("name")],
        act: Act::Now(list),
    },
    Command {
        names: &["tag-import"],
        shape: Shape::NONE,
        named: &[
            Arg::text("char"),
            Arg::text("name"),
            Arg::text("mode").among(&["ask", "none", "all", "existing"]),
        ],
        act: Act::Now(import),
    },
];

/// `/tag-add name=Ada friend`: gives the character the tag, making the tag
/// when there is none of that name. Answers whether it was not on the
/// character already.
fn add(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(key) = carrier(call)? else {
        return Ok(no());
    };
    let name = call.text();
    if name.trim().is_empty() {
        return Err(Error::refused("/tag-add needs a tag name"));
    }
    let now = jiff::Timestamp::now().as_millisecond();
    let added = site::change_settings(call, |settings| {
        let tag =
            site::tag(settings, &name).unwrap_or_else(|| tags::create(settings, name.trim(), now));
        let held = tags::of(&tags::map(settings), &key);
        tags::assign(settings, &tag.id, slice::from_ref(&key));
        !held.contains(&tag.id)
    })?;
    Ok(said(added))
}

/// `/tag-remove name=Ada friend`: takes the tag off the character. Answers
/// whether it was on it.
fn remove(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(key) = carrier(call)? else {
        return Ok(no());
    };
    let name = call.text();
    let Some(tag) = site::tag(&site::settings(call)?, &name) else {
        return Ok(no());
    };
    let removed = site::change_settings(call, |settings| {
        let held = tags::of(&tags::map(settings), &key);
        tags::unassign(settings, &tag.id, slice::from_ref(&key));
        held.contains(&tag.id)
    })?;
    Ok(said(removed))
}

/// `/tag-exists name=Ada friend`: whether the character carries the tag.
fn exists(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(key) = carrier(call)? else {
        return Ok(no());
    };
    let settings = site::settings(call)?;
    let name = call.text();
    let Some(tag) = site::tag(&settings, &name) else {
        return Ok(no());
    };
    Ok(said(
        tags::of(&tags::map(&settings), &key).contains(&tag.id),
    ))
}

/// `/tag-list name=Ada`: the character's tags, by name, joined by `, ` as
/// SillyTavern joins them, commas in a tag name and all.
fn list(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let Some(key) = carrier(call)? else {
        return Ok(Piped::default());
    };
    let names = site::tag_names(&site::settings(call)?, &key);
    Ok(Piped::Text(names.join(", ")))
}

/// `/tag-import name=Ada mode=all`: the tags the card itself carries become
/// tags of the settings and go on the character. Answers whether any did.
fn import(call: &mut Call<'_, '_>) -> Result<Piped, Error> {
    let named = call.named.text("char").or_else(|| call.named.text("name"));
    let Some(found) = site::character(call, named.as_deref(), &[])? else {
        return Ok(no());
    };
    let key = tags::character_key(&found.stem);
    let settings = site::settings(call)?;
    let mode = match call.named.text("mode") {
        Some(name) => Mode::named(&name)
            .ok_or_else(|| Error::refused(format!("unknown tag import mode \"{name}\"")))?,
        None => Mode::stored(&settings),
    };
    let wanted = imported(&settings, &key, &found.card.tags, mode);
    if wanted.is_empty() {
        return Ok(no());
    }
    let now = jiff::Timestamp::now().as_millisecond();
    let added = site::change_settings(call, |settings| {
        let mut added = false;
        for name in &wanted {
            let tag =
                site::tag(settings, name).unwrap_or_else(|| tags::create(settings, name, now));
            added = !tags::of(&tags::map(settings), &key).contains(&tag.id) || added;
            tags::assign(settings, &tag.id, slice::from_ref(&key));
        }
        added
    })?;
    Ok(said(added))
}

/// The card's own tags an import brings in, `handleTagImport`: trimmed, the
/// empty ones and SillyTavern's two excluded names left out, the ones the
/// character already carries left out, at most fifty, and then as many as the
/// mode allows.
fn imported(settings: &Settings, key: &str, carried: &[String], mode: Mode) -> Vec<String> {
    let held = tags::of(&tags::map(settings), key);
    let wanted: Vec<String> = carried
        .iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .filter(|name| !NEVER_IMPORTED.contains(&name.as_str()))
        .filter(|name| site::tag(settings, name).is_none_or(|tag: Tag| !held.contains(&tag.id)))
        .take(MOST_IMPORTED)
        .collect();
    match mode {
        Mode::Ask | Mode::None => Vec::new(),
        Mode::All => wanted,
        Mode::OnlyExisting => wanted
            .into_iter()
            .filter(|name| site::tag(settings, name).is_some())
            .collect(),
    }
}

/// What carries the tags: the character a `name=` names, else the chat's own,
/// and a group of that name or id when no character has it, as
/// `searchCharByName` reads the same argument.
fn carrier(call: &Call<'_, '_>) -> Result<Option<String>, Error> {
    let named = call.named.text("name");
    if let Some(found) = site::character(call, named.as_deref(), &[])? {
        return Ok(Some(tags::character_key(&found.stem)));
    }
    let Some(named) = named else {
        return Ok(None);
    };
    Ok(site::group(call, &named)?.map(|group| group.id().to_owned()))
}

fn said(yes: bool) -> Piped {
    Piped::Text(yes.to_string())
}

fn no() -> Piped {
    Piped::Text("false".to_owned())
}
