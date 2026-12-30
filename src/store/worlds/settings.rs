//! Reading and writing World Info selections, extra character books
//! (`charLore`), and global activation settings inside SillyTavern's
//! `settings.json` (`world_info_settings`).

use serde_json::Value;

use crate::prompt::world_info::activation::{self, Strategy};
use crate::store::settings::file::Settings;

/// The lorebooks picked for every chat,
/// `world_info_settings.world_info.globalSelect` of SillyTavern's
/// `settings.json`
/// (<https://github.com/SillyTavern/SillyTavern/blob/release/public/scripts/world-info.js>).
const GLOBAL: [&str; 3] = ["world_info_settings", "world_info", "globalSelect"];

/// Earlier taverne builds wrote `globalSelect` at top-level `world_info`.
const LEGACY_GLOBAL: [&str; 2] = ["world_info", "globalSelect"];

/// Extra books linked to a character,
/// `world_info_settings.world_info.charLore` of SillyTavern's `settings.json`.
const CHAR_LORE: [&str; 3] = ["world_info_settings", "world_info", "charLore"];

/// Earlier taverne builds wrote `charLore` at top-level `world_info`.
const LEGACY_CHAR_LORE: [&str; 2] = ["world_info", "charLore"];

/// The lorebooks picked for every chat, in the order the settings list them.
/// A name that is not text is left out.
pub fn global(settings: &Settings) -> Vec<String> {
    settings
        .at(&GLOBAL)
        .or_else(|| settings.at(&LEGACY_GLOBAL))
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Picks the lorebooks every chat draws on, over whatever was picked before.
/// A name no file has is kept, as SillyTavern keeps one and leaves it out of
/// the prompt ([`super::Worlds::selected`]).
pub fn set_global(settings: &mut Settings, names: &[String]) {
    let picked = names.iter().map(|name| Value::from(name.as_str()));
    settings.set(&GLOBAL, picked.collect());
}

/// The extra lorebooks `world_info_settings.world_info.charLore` links to the
/// character `stem`.
pub fn extra_books(settings: &Settings, stem: &str) -> Vec<String> {
    settings
        .at(&CHAR_LORE)
        .or_else(|| settings.at(&LEGACY_CHAR_LORE))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|held| held.get("name").and_then(Value::as_str) == Some(stem))
        .and_then(|held| held.get("extraBooks"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Adds one extra lorebook to `world_info_settings.world_info.charLore` for
/// the character `stem`, making its entry when there is none, as
/// `charUpdateAddAuxWorld` does.
pub fn add_extra_book(settings: &mut Settings, stem: &str, name: &str) {
    let mut held: Vec<Value> = settings
        .at(&CHAR_LORE)
        .or_else(|| settings.at(&LEGACY_CHAR_LORE))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let found = held
        .iter_mut()
        .find(|one| one.get("name").and_then(Value::as_str) == Some(stem));
    match found {
        Some(one) => {
            let mut books: Vec<String> = one
                .get("extraBooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            if !books.iter().any(|existing| existing == name) {
                books.push(name.to_owned());
            }
            one["extraBooks"] = Value::Array(books.into_iter().map(Value::from).collect());
        }
        None => held.push(serde_json::json!({
            "name": stem,
            "extraBooks": [name],
        })),
    }
    settings.set(&CHAR_LORE, Value::Array(held));
}

/// Replaces the extra lorebooks linked to character `stem` in `charLore`.
pub fn set_extra_books(settings: &mut Settings, stem: &str, names: &[String]) {
    let mut held: Vec<Value> = settings
        .at(&CHAR_LORE)
        .or_else(|| settings.at(&LEGACY_CHAR_LORE))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut unique: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        if !name.is_empty() && !unique.contains(name) {
            unique.push(name.clone());
        }
    }
    held.retain(|one| one.get("name").and_then(Value::as_str) != Some(stem));
    if !unique.is_empty() {
        held.push(serde_json::json!({
            "name": stem,
            "extraBooks": unique,
        }));
    }
    settings.set(&CHAR_LORE, Value::Array(held));
}

/// Updates or removes a character's `charLore` entry when the character is
/// renamed or deleted.
pub fn rename_character(settings: &mut Settings, old: &str, new: Option<&str>) {
    let Some(existing) = settings
        .at(&CHAR_LORE)
        .or_else(|| settings.at(&LEGACY_CHAR_LORE))
        .and_then(Value::as_array)
        .cloned()
    else {
        return;
    };
    let mut updated = Vec::with_capacity(existing.len());
    let mut changed = false;
    for mut item in existing {
        if item.get("name").and_then(Value::as_str) == Some(old) {
            changed = true;
            if let Some(stem) = new {
                item["name"] = Value::from(stem);
                updated.push(item);
            }
        } else {
            updated.push(item);
        }
    }
    if changed {
        settings.set(&CHAR_LORE, Value::Array(updated));
    }
}

/// Updates or drops references to a lorebook across `globalSelect`, `charLore`
/// and persona lorebooks when the lorebook is renamed or deleted.
pub fn rename_references(settings: &mut Settings, from: &str, to: Option<&str>) {
    if let Some(next) = replace_name(&global(settings), from, to) {
        set_global(settings, &next);
    }
    rename_char_lore_book(settings, from, to);
    rename_persona_book(settings, from, to);
}

/// Global World Info scan and budget settings stored under
/// `world_info_settings` in SillyTavern's `settings.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldInfoSettings {
    pub scan_depth: usize,
    pub budget_percent: usize,
    pub budget_cap: usize,
    pub include_names: bool,
    pub recursive: bool,
    pub max_recursion_steps: usize,
    pub min_activations: usize,
    pub min_activations_depth_max: usize,
    pub case_sensitive: bool,
    pub match_whole_words: bool,
    pub use_group_scoring: bool,
    pub strategy: Strategy,
}

impl WorldInfoSettings {
    /// Reads `world_info_settings` from `settings.json`, falling back to legacy
    /// top-level `world_info` keys and SillyTavern defaults.
    pub fn read(settings: &Settings) -> Self {
        let defaults = activation::Settings::default();
        let at = |st_key: &str, legacy_key: Option<&str>| {
            settings
                .at(&["world_info_settings", st_key])
                .or_else(|| legacy_key.and_then(|key| settings.at(&["world_info", key])))
        };
        let number = |st_key: &str, legacy_key: Option<&str>, default: usize| {
            at(st_key, legacy_key)
                .and_then(Value::as_u64)
                .and_then(|found| usize::try_from(found).ok())
                .unwrap_or(default)
        };
        let switch = |st_key: &str, legacy_key: Option<&str>, default: bool| {
            at(st_key, legacy_key)
                .and_then(Value::as_bool)
                .unwrap_or(default)
        };
        let strategy = at("world_info_character_strategy", None)
            .and_then(Value::as_u64)
            .map_or(defaults.strategy, Strategy::of);
        Self {
            scan_depth: number("world_info_depth", Some("depth"), defaults.scan_depth),
            budget_percent: number("world_info_budget", Some("budget"), defaults.budget_percent),
            budget_cap: number(
                "world_info_budget_cap",
                Some("budget_cap"),
                defaults.budget_cap,
            ),
            include_names: switch("world_info_include_names", None, defaults.include_names),
            recursive: switch(
                "world_info_recursive",
                Some("recursive"),
                defaults.recursive,
            ),
            max_recursion_steps: number(
                "world_info_max_recursion_steps",
                None,
                defaults.max_recursion_steps,
            ),
            min_activations: number("world_info_min_activations", None, defaults.min_activations),
            min_activations_depth_max: number(
                "world_info_min_activations_depth_max",
                None,
                defaults.min_activations_depth_max,
            ),
            case_sensitive: switch(
                "world_info_case_sensitive",
                Some("case_sensitive"),
                defaults.case_sensitive,
            ),
            match_whole_words: switch(
                "world_info_match_whole_words",
                Some("match_whole_words"),
                defaults.match_whole_words,
            ),
            use_group_scoring: switch(
                "world_info_use_group_scoring",
                None,
                defaults.use_group_scoring,
            ),
            strategy,
        }
    }

    /// Writes these settings under SillyTavern's `world_info_settings` keys.
    pub fn write(&self, settings: &mut Settings) {
        let pairs: [(&str, Value); 12] = [
            ("world_info_depth", Value::from(self.scan_depth)),
            ("world_info_budget", Value::from(self.budget_percent)),
            ("world_info_budget_cap", Value::from(self.budget_cap)),
            ("world_info_include_names", Value::from(self.include_names)),
            ("world_info_recursive", Value::from(self.recursive)),
            (
                "world_info_max_recursion_steps",
                Value::from(self.max_recursion_steps),
            ),
            (
                "world_info_min_activations",
                Value::from(self.min_activations),
            ),
            (
                "world_info_min_activations_depth_max",
                Value::from(self.min_activations_depth_max),
            ),
            (
                "world_info_case_sensitive",
                Value::from(self.case_sensitive),
            ),
            (
                "world_info_match_whole_words",
                Value::from(self.match_whole_words),
            ),
            (
                "world_info_use_group_scoring",
                Value::from(self.use_group_scoring),
            ),
            (
                "world_info_character_strategy",
                Value::from(self.strategy.number()),
            ),
        ];
        for (key, value) in pairs {
            settings.set(&["world_info_settings", key], value);
        }
    }

    /// Turns these stored settings into an activation pass's [`activation::Settings`].
    #[must_use]
    pub fn into_activation(&self, max_context: usize, model: String) -> activation::Settings {
        activation::Settings {
            scan_depth: self.scan_depth,
            case_sensitive: self.case_sensitive,
            match_whole_words: self.match_whole_words,
            include_names: self.include_names,
            recursive: self.recursive,
            max_recursion_steps: self.max_recursion_steps,
            min_activations: self.min_activations,
            min_activations_depth_max: self.min_activations_depth_max,
            use_group_scoring: self.use_group_scoring,
            budget_percent: self.budget_percent,
            budget_cap: self.budget_cap,
            strategy: self.strategy,
            max_context,
            model,
        }
    }
}

fn replace_name(names: &[String], from: &str, to: Option<&str>) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(names.len());
    let mut changed = false;
    for name in names {
        if name == from {
            changed = true;
            if let Some(replacement) = to
                && !out.iter().any(|held| held == replacement)
            {
                out.push(replacement.to_owned());
            }
        } else if !out.contains(name) {
            out.push(name.clone());
        }
    }
    changed.then_some(out)
}

fn rename_char_lore_book(settings: &mut Settings, from: &str, to: Option<&str>) {
    let Some(char_lore) = settings
        .at(&CHAR_LORE)
        .or_else(|| settings.at(&LEGACY_CHAR_LORE))
        .and_then(Value::as_array)
        .cloned()
    else {
        return;
    };
    let mut next_entries = Vec::with_capacity(char_lore.len());
    let mut changed = false;
    for mut entry in char_lore {
        let Some(books) = entry.get("extraBooks").and_then(Value::as_array) else {
            next_entries.push(entry);
            continue;
        };
        let names: Vec<String> = books
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if let Some(updated) = replace_name(&names, from, to) {
            changed = true;
            if !updated.is_empty() {
                entry["extraBooks"] = Value::Array(updated.into_iter().map(Value::from).collect());
                next_entries.push(entry);
            }
        } else {
            next_entries.push(entry);
        }
    }
    if changed {
        settings.set(&CHAR_LORE, Value::Array(next_entries));
    }
}

fn rename_persona_book(settings: &mut Settings, from: &str, to: Option<&str>) {
    let Some(personas) = settings
        .at(&["power_user", "persona_descriptions"])
        .and_then(Value::as_object)
        .cloned()
    else {
        return;
    };
    let replacement = to.unwrap_or("");
    for (avatar, desc) in personas {
        if desc.get("lorebook").and_then(Value::as_str) == Some(from) {
            settings.set(
                &["power_user", "persona_descriptions", &avatar, "lorebook"],
                Value::from(replacement),
            );
        }
    }
}
