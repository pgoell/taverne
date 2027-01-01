use serde_json::{Map, Value};

use super::archive::{Archive, MAX_ENTRIES};
use super::json::from_json;
use super::{Card, CardError};

const EMBEDDED: [&str; 3] = ["embeded://", "embedded://", "__asset:"];
pub(crate) const PICTURES: [&str; 9] = [
    "png", "jpg", "jpeg", "webp", "gif", "apng", "avif", "bmp", "jfif",
];

/// A CharX archive as SillyTavern's `CharXParser` reads it
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/src/charx.js>): the
/// card of its `card.json`, the picture its main icon names, and the other
/// pictures it embeds.
#[derive(Debug)]
pub struct CharX {
    /// The card, imported as a JSON card with a `spec` is.
    pub card: Card,
    /// The picture of the `icon` asset named `main`, else of the first icon;
    /// `None` when the archive embeds none.
    pub icon: Option<Vec<u8>>,
    pub assets: Vec<Asset>,
}

/// A picture the card embeds that is not its icon.
#[derive(Debug, PartialEq, Eq)]
pub struct Asset {
    pub place: Place,
    /// The file name without its extension: the asset's name in lower case
    /// with every run of other characters than letters and digits made one
    /// `-` for a sprite and one `_` otherwise.
    pub stem: String,
    /// The extension in lower case, without its dot.
    pub extension: String,
    pub bytes: Vec<u8>,
}

/// Where SillyTavern files an asset of the archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// An `emotion` or `expression`, which goes beside the card's sprites in
    /// `characters/<name>/`.
    Sprite,
    /// A `background`, in `characters/<name>/backgrounds/`.
    Background,
    /// Any other picture, in the image gallery `user/images/<name>/`.
    Gallery,
}

impl Place {
    fn of(kind: &str) -> Self {
        match kind {
            "emotion" | "expression" => Self::Sprite,
            "background" => Self::Background,
            _ => Self::Gallery,
        }
    }

    fn fallback(self) -> &'static str {
        match self {
            Self::Sprite => "sprite",
            Self::Background => "background",
            Self::Gallery => "misc",
        }
    }
}

struct Listed {
    kind: String,
    name: String,
    extension: String,
    path: String,
    order: usize,
}

/// Reads a CharX archive. Fails when it holds no `card.json`, when that card
/// has no `spec`, or when an asset names a path outside the archive.
pub fn read(bytes: &[u8]) -> Result<CharX, CardError> {
    let mut archive = Archive::open(bytes)?;
    let text = archive
        .ending("card.json")?
        .ok_or(CardError::Lacks("card.json"))?;
    let raw: Value = serde_json::from_slice(&text)?;
    if raw.get("spec").is_none() {
        return Err(CardError::Invalid("the CharX card has no spec"));
    }
    let listed = listed(&raw)?;
    let icon = match pick_icon(&listed) {
        Some(found) => archive.exact(&found.path)?,
        None => None,
    };
    let mut assets = Vec::new();
    for found in listed.iter().filter(|found| stored(found)) {
        let Some(bytes) = archive.exact(&found.path)? else {
            continue;
        };
        let place = Place::of(&found.kind);
        assets.push(Asset {
            place,
            stem: stem(found, place),
            extension: found.extension.clone(),
            bytes,
        });
    }
    Ok(CharX {
        card: from_json(&raw)?,
        icon,
        assets,
    })
}

fn listed(raw: &Value) -> Result<Vec<Listed>, CardError> {
    let Some(assets) = raw.pointer("/data/assets").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if assets.len() > MAX_ENTRIES {
        return Err(CardError::Invalid("the CharX card lists too many assets"));
    }
    let mut found = Vec::new();
    for (order, asset) in assets.iter().enumerate() {
        let Some(fields) = asset.as_object() else {
            continue;
        };
        let Some(path) = embedded_path(fields)? else {
            continue;
        };
        found.push(Listed {
            kind: text(fields, "type").to_lowercase(),
            name: text(fields, "name"),
            extension: extension(&text(fields, "ext"), &path),
            path,
            order,
        });
    }
    Ok(found)
}

fn embedded_path(fields: &Map<String, Value>) -> Result<Option<String>, CardError> {
    let uri = text(fields, "uri");
    let trimmed = uri.trim();
    let Some(prefix) = EMBEDDED.iter().find(|prefix| {
        trimmed
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    }) else {
        return Ok(None);
    };
    let path = super::archive::normalize(&trimmed[prefix.len()..])?;
    Ok((!path.is_empty()).then_some(path))
}

fn extension(given: &str, path: &str) -> String {
    let named = given.trim().trim_start_matches('.').to_lowercase();
    if !named.is_empty() {
        return named;
    }
    let file = path.rsplit('/').next().unwrap_or_default();
    match file.rsplit_once('.') {
        Some((before, after)) if !before.is_empty() => after.to_lowercase(),
        _ => String::new(),
    }
}

fn pick_icon(listed: &[Listed]) -> Option<&Listed> {
    let icons: Vec<&Listed> = listed
        .iter()
        .filter(|found| found.kind == "icon" && PICTURES.contains(&found.extension.as_str()))
        .collect();
    icons
        .iter()
        .find(|found| found.name.to_lowercase() == "main")
        .or_else(|| icons.first())
        .copied()
}

fn stored(found: &Listed) -> bool {
    PICTURES.contains(&found.extension.as_str())
        && found.kind != "icon"
        && found.kind != "user_icon"
}

/// The file stem SillyTavern's `getCharXAssetBaseName` makes of the asset's
/// name, after a picture extension at its end is dropped.
fn stem(found: &Listed, place: Place) -> String {
    let separator = if place == Place::Sprite { '-' } else { '_' };
    let name = without_extension(&found.name, &found.extension).to_lowercase();
    let mut out = String::new();
    for character in name.trim().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            out.push(character);
        } else if !out.ends_with(separator) {
            out.push(separator);
        }
    }
    let cut = out.trim_matches(separator);
    if cut.is_empty() {
        format!("{}-{}", place.fallback(), found.order)
    } else {
        cut.to_owned()
    }
}

fn without_extension<'a>(name: &'a str, extension: &str) -> &'a str {
    let lower = name.to_lowercase();
    std::iter::once(extension)
        .chain(PICTURES)
        .filter(|known| !known.is_empty())
        .find(|known| lower.ends_with(&format!(".{known}")) && lower.len() == name.len())
        .map_or(name, |known| &name[..name.len() - known.len() - 1])
}

fn text(fields: &Map<String, Value>, key: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}
