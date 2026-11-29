use serde_json::{Map, Value};

use crate::store::settings::file::Settings;

const TAGS: &str = "tags";
const TAG_MAP: &str = "tag_map";

/// What a tag does in the character list when it is a folder, as
/// `TAG_FOLDER_TYPES` of SillyTavern's `public/scripts/tags.js` names it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/scripts/tags.js#L316>).
/// A name SillyTavern does not know reads as [`Folder::None`], as its lookup
/// falls back to the default.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Folder {
    /// Not a folder: a plain tag.
    #[default]
    None,
    /// A folder that shows its characters in the list as well.
    Open,
    /// A folder that hides its characters until it is opened.
    Closed,
}

impl Folder {
    fn of(name: Option<&str>) -> Self {
        match name {
            Some("OPEN") => Self::Open,
            Some("CLOSED") => Self::Closed,
            _ => Self::None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Open => "OPEN",
            Self::Closed => "CLOSED",
        }
    }
}

/// A tag of the settings' `tags` list, as the `Tag` typedef of SillyTavern's
/// `public/scripts/tags.js` describes it. Keys taverne does not read stay in
/// the settings untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    /// The id the tag map names the tag by. Older settings hold numbers,
    /// which SillyTavern compares as text, so it is read as text.
    pub id: String,
    pub name: String,
    pub folder: Folder,
    /// The place in a sorted tag list; a tag without one goes after those with
    /// one.
    pub sort_order: Option<i64>,
    /// The background colour, as CSS; empty for the default.
    pub color: String,
    /// The text colour, as CSS; empty for the default.
    pub color2: String,
    pub hidden_on_card: bool,
    /// When the tag was made, in milliseconds since the Unix epoch.
    pub create_date: Option<i64>,
}

/// The changes to make to a tag; a field left `None` stays as it is.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub name: Option<String>,
    pub folder: Option<Folder>,
    pub sort_order: Option<i64>,
    pub color: Option<String>,
    pub color2: Option<String>,
    pub hidden_on_card: Option<bool>,
}

impl Tag {
    fn read(raw: &Value) -> Option<Self> {
        let id = match raw.get("id")? {
            Value::String(id) => id.clone(),
            Value::Number(id) => id.to_string(),
            _ => return None,
        };
        let text = |key: &str| raw.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            id,
            name: text("name").unwrap_or_default(),
            folder: Folder::of(raw.get("folder_type").and_then(Value::as_str)),
            sort_order: raw.get("sort_order").and_then(Value::as_i64),
            color: text("color").unwrap_or_default(),
            color2: text("color2").unwrap_or_default(),
            hidden_on_card: raw
                .get("is_hidden_on_character_card")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            create_date: raw.get("create_date").and_then(Value::as_i64),
        })
    }
}

/// Every tag of the settings, in the order the settings hold them. An entry
/// without an id is left out, since nothing can name it.
pub fn all(settings: &Settings) -> Vec<Tag> {
    list(settings).iter().filter_map(Tag::read).collect()
}

/// The tag map: for each character, by its PNG's file name such as
/// `Ada.png`, and each group, by its id, the ids of the tags it carries.
pub fn map(settings: &Settings) -> Map<String, Value> {
    settings
        .at(&[TAG_MAP])
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The key the tag map holds the character of the card `<stem>.png` under.
pub fn character_key(stem: &str) -> String {
    format!("{stem}.png")
}

/// Who carries the tag `id`: the stems of the characters, then the ids of the
/// groups, each in the order the tag map holds them.
pub fn carriers(map: &Map<String, Value>, id: &str) -> (Vec<String>, Vec<String>) {
    let mut characters = Vec::new();
    let mut groups = Vec::new();
    for key in map.keys() {
        if !of(map, key).iter().any(|tag| tag == id) {
            continue;
        }
        match key.strip_suffix(".png") {
            Some(stem) => characters.push(stem.to_owned()),
            None => groups.push(key.clone()),
        }
    }
    (characters, groups)
}

/// The ids of the tags the tag map gives `key`.
pub fn of(map: &Map<String, Value>, key: &str) -> Vec<String> {
    map.get(key).map(ids).unwrap_or_default()
}

/// Makes a tag called `name` with the defaults SillyTavern's `newTag` gives
/// it: a fresh id, no folder, the next sort order, no colours and the time
/// `now` in milliseconds. When a tag of that name is there already, without
/// regard to case, that tag is answered and nothing is made, as
/// `createNewTag` does.
pub fn create(settings: &mut Settings, name: &str, now: i64) -> Tag {
    let tags = all(settings);
    let wanted = name.to_lowercase();
    if let Some(found) = tags.iter().find(|tag| tag.name.to_lowercase() == wanted) {
        return found.clone();
    }
    let sort_order = tags
        .iter()
        .filter_map(|tag| tag.sort_order)
        .fold(0, i64::max)
        + 1;
    let raw = serde_json::json!({
        "id": uuid_v4(),
        "name": name,
        "folder_type": Folder::None.name(),
        "filter_state": "UNDEFINED",
        "sort_order": sort_order,
        "is_hidden_on_character_card": false,
        "color": "",
        "color2": "",
        "create_date": now,
    });
    let made = Tag::read(&raw).expect("a new tag has an id");
    let mut list = list(settings);
    list.push(raw);
    settings.set(&[TAGS], Value::Array(list));
    made
}

/// Changes the tag `id` and answers it as it now stands, or `None` when there
/// is no such tag.
pub fn change(settings: &mut Settings, id: &str, change: Change) -> Option<Tag> {
    let mut list = list(settings);
    let raw = list
        .iter_mut()
        .find(|raw| Tag::read(raw).is_some_and(|tag| tag.id == id))?;
    let fields = raw.as_object_mut()?;
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            fields.insert(key.to_owned(), value);
        }
    };
    put("name", change.name.map(Value::from));
    put(
        "folder_type",
        change.folder.map(|folder| folder.name().into()),
    );
    put("sort_order", change.sort_order.map(Value::from));
    put("color", change.color.map(Value::from));
    put("color2", change.color2.map(Value::from));
    put(
        "is_hidden_on_character_card",
        change.hidden_on_card.map(Value::from),
    );
    let changed = Tag::read(raw);
    settings.set(&[TAGS], Value::Array(list));
    changed
}

/// Deletes the tag `id` and takes it off everything that carries it, putting
/// `merge_into` there instead when it is given, as the delete dialog of
/// SillyTavern's tag manager does. Answers whether there was such a tag.
pub fn remove(settings: &mut Settings, id: &str, merge_into: Option<&str>) -> bool {
    let mut list = list(settings);
    let before = list.len();
    list.retain(|raw| Tag::read(raw).is_none_or(|tag| tag.id != id));
    if list.len() == before {
        return false;
    }
    settings.set(&[TAGS], Value::Array(list));
    let mut map = map(settings);
    for carried in map.values_mut() {
        let mut held = ids(carried);
        if held.iter().any(|tag| tag == id) {
            held.retain(|tag| tag != id);
            held.extend(merge_into.map(str::to_owned));
            *carried = held.into();
        }
    }
    settings.set(&[TAG_MAP], Value::Object(map));
    true
}

/// Gives the tag `id` to each of `keys`, once, as `addTagToMap` does.
pub fn assign(settings: &mut Settings, id: &str, keys: &[String]) {
    edit_map(settings, keys, |held| {
        if !held.iter().any(|tag| tag == id) {
            held.push(id.to_owned());
        }
    });
}

/// Takes the tag `id` off each of `keys`.
pub fn unassign(settings: &mut Settings, id: &str, keys: &[String]) {
    edit_map(settings, keys, |held| held.retain(|tag| tag != id));
}

/// Moves the tags of `old` to `new`, as `renameTagKey` does when a character
/// is renamed. Answers whether the tag map held `old`.
pub fn rename_key(settings: &mut Settings, old: &str, new: &str) -> bool {
    let mut map = map(settings);
    let Some(held) = map.shift_remove(old) else {
        return false;
    };
    map.insert(new.to_owned(), held);
    settings.set(&[TAG_MAP], Value::Object(map));
    true
}

/// Drops `key` from the tag map, as SillyTavern does when the character is
/// deleted. Answers whether the tag map held it.
pub fn forget_key(settings: &mut Settings, key: &str) -> bool {
    let mut map = map(settings);
    if map.shift_remove(key).is_none() {
        return false;
    }
    settings.set(&[TAG_MAP], Value::Object(map));
    true
}

fn edit_map(settings: &mut Settings, keys: &[String], edit: impl Fn(&mut Vec<String>)) {
    let mut map = map(settings);
    for key in keys {
        let mut held = of(&map, key);
        edit(&mut held);
        map.insert(key.clone(), held.into());
    }
    settings.set(&[TAG_MAP], Value::Object(map));
}

fn list(settings: &Settings) -> Vec<Value> {
    settings
        .at(&[TAGS])
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn ids(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|held| {
            held.iter()
                .filter_map(|id| match id {
                    Value::String(id) => Some(id.clone()),
                    Value::Number(id) => Some(id.to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A random UUID in the form SillyTavern's `uuidv4` writes
/// (<https://www.rfc-editor.org/rfc/rfc9562#section-5.4>).
fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("the system has a random source");
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
