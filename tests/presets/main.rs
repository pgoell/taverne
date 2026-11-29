use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};
use taverne::store::data_dir::{DataDir, DataDirError, Kind};
use taverne::store::presets::folder::{Folder, PresetError};
use taverne::store::presets::sysprompt::Sysprompt;
use taverne::store::presets::text_completion::TextCompletion;

mod chat_completion;
mod default;
mod shipped;

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("taverne-{}-{label}-{turn}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(root.join("data")).expect("a scratch folder");
        Self { root }
    }

    fn open(&self) -> DataDir {
        DataDir::open(&self.root.join("data")).expect("the data folder opens")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

/// The bytes of the file `name` under `kind`, which only a save can have put
/// there.
fn file(data: &DataDir, kind: Kind, name: &str) -> Vec<u8> {
    let path = data.path(kind).join(format!("{name}.json"));
    fs::read(&path).unwrap_or_else(|_| panic!("{} is there", path.display()))
}

fn fields(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn saved(folder: &Folder<'_>, name: &str, pairs: &[(&str, Value)]) {
    folder
        .save(name, &fields(pairs))
        .expect("the preset is written");
}

#[test]
fn lists_the_presets_of_the_folder_by_name() {
    let scratch = Scratch::new("list");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::TextGenSettings);

    assert!(folder.names().expect("a folder with no presets").is_empty());

    for name in ["beta", "Gamma", "Alpha"] {
        saved(&folder, name, &[("temp", json!(1))]);
    }

    assert_eq!(
        folder.names().expect("the names"),
        ["Alpha", "Gamma", "beta"]
    );
}

#[test]
fn reads_back_the_preset_it_saved() {
    let scratch = Scratch::new("save");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    let want = fields(&[("name", json!("Mine")), ("content", json!("Hello"))]);

    folder.save("Mine", &want).expect("the preset is written");

    assert_eq!(folder.read("Mine").expect("the preset"), want);
    assert_eq!(folder.names().expect("the names"), ["Mine"]);
}

#[test]
fn moves_a_preset_to_its_new_name() {
    let scratch = Scratch::new("rename");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    saved(
        &folder,
        "Old",
        &[("name", json!("Old")), ("content", json!("Keep me"))],
    );

    folder.rename("Old", "New").expect("the preset moves");

    assert_eq!(folder.names().expect("the names"), ["New"]);
    assert_eq!(
        folder.read("New").expect("the preset").get("content"),
        Some(&json!("Keep me"))
    );
}

#[test]
fn refuses_a_rename_that_only_changes_the_case_of_the_name() {
    let scratch = Scratch::new("case");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    saved(&folder, "Mine", &[("content", json!("Keep me"))]);

    let turned_down = folder.rename("Mine", "mine");

    assert!(
        matches!(turned_down, Err(PresetError::Same(..))),
        "{turned_down:?}"
    );
    assert_eq!(folder.names().expect("the names"), ["Mine"]);
}

#[test]
fn refuses_a_rename_onto_a_preset_that_is_there() {
    let scratch = Scratch::new("taken");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    saved(&folder, "Mine", &[("content", json!("mine"))]);
    saved(&folder, "Yours", &[("content", json!("yours"))]);

    let turned_down = folder.rename("Mine", "Yours");

    assert!(
        matches!(turned_down, Err(PresetError::Taken(..))),
        "{turned_down:?}"
    );
    assert_eq!(
        folder.read("Yours").expect("the preset").get("content"),
        Some(&json!("yours"))
    );
}

#[test]
fn reports_a_preset_that_is_not_there() {
    let scratch = Scratch::new("missing");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);

    for turned_down in [
        folder.read("Nobody").map(|_| ()),
        folder.delete("Nobody"),
        folder.rename("Nobody", "Somebody"),
    ] {
        assert!(
            matches!(turned_down, Err(PresetError::Missing(..))),
            "{turned_down:?}"
        );
    }
}

#[test]
fn reports_a_preset_that_is_not_json() {
    let scratch = Scratch::new("broken");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    let path = data
        .file(Kind::Sysprompt, &["Broken.json"])
        .expect("a file name");
    data.write(&path, &mut &b"not json"[..])
        .expect("the file is written");

    let turned_down = folder.read("Broken");

    assert!(
        matches!(turned_down, Err(PresetError::Json { .. })),
        "{turned_down:?}"
    );
}

#[test]
fn deletes_a_preset_and_keeps_the_others() {
    let scratch = Scratch::new("delete");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    saved(&folder, "Mine", &[("content", json!("mine"))]);
    saved(&folder, "Yours", &[("content", json!("yours"))]);

    folder.delete("Mine").expect("the preset goes");

    assert_eq!(folder.names().expect("the names"), ["Yours"]);
    assert!(matches!(
        folder.delete("Mine"),
        Err(PresetError::Missing(..))
    ));
}

#[test]
fn names_the_file_as_sillytavern_sanitizes_the_name() {
    let scratch = Scratch::new("names");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);

    saved(&folder, "../root/Away", &[("content", json!("here"))]);
    saved(&folder, "Trailing.", &[("content", json!("here"))]);

    assert_eq!(
        folder.names().expect("the names"),
        ["..rootAway", "Trailing"]
    );
    assert!(matches!(
        folder.save("con", &Map::new()),
        Err(PresetError::Data(DataDirError::Name(_)))
    ));
}

#[test]
fn keeps_an_unknown_key_where_the_file_had_it() {
    let scratch = Scratch::new("unknown");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::Sysprompt);
    let read = fields(&[
        ("name", json!("Mine")),
        ("mystery", json!({ "kept": [1, 2] })),
        ("content", json!("Hello")),
    ]);

    folder
        .save("Mine", &Sysprompt::from_fields(&read).to_fields())
        .expect("the preset is written");

    let want = r#"{
    "name": "Mine",
    "mystery": {
        "kept": [
            1,
            2
        ]
    },
    "content": "Hello",
    "post_history": ""
}"#;
    assert_eq!(
        String::from_utf8(file(&data, Kind::Sysprompt, "Mine")).expect("the file is text"),
        want
    );
}

#[test]
fn keeps_an_unknown_key_of_a_text_completion_preset_where_the_file_had_it() {
    let read = fields(&[
        ("temp", json!(0.5)),
        ("mystery", json!("kept")),
        ("top_p", json!(1)),
    ]);

    let back = TextCompletion::from_fields(&read).to_fields();

    let first: Vec<&str> = back.keys().take(3).map(String::as_str).collect();
    assert_eq!(first, ["temp", "mystery", "top_p"]);
    assert_eq!(back.get("mystery"), Some(&json!("kept")));
}

#[test]
fn writes_a_whole_number_without_a_fraction() {
    let scratch = Scratch::new("numbers");
    let data = scratch.open();
    let folder = Folder::new(&data, Kind::TextGenSettings);
    let fresh = TextCompletion::default();

    folder
        .save("Fresh", &fresh.to_fields())
        .expect("the preset is written");

    let bytes =
        String::from_utf8(file(&data, Kind::TextGenSettings, "Fresh")).expect("the file is text");
    assert_eq!(fresh.top_k, 40.0);
    for line in [
        "    \"top_k\": 40,",
        "    \"max_temp\": 2,",
        "    \"temp\": 0.7,",
    ] {
        assert!(bytes.contains(line), "{line:?} is missing from\n{bytes}");
    }
}

#[test]
fn writes_every_shipped_text_completion_preset_back_unchanged() {
    shipped::check("textgen", Kind::TextGenSettings, |read| {
        TextCompletion::from_fields(read).to_fields()
    });
}

#[test]
fn writes_every_shipped_system_prompt_back_unchanged() {
    shipped::check("sysprompt", Kind::Sysprompt, |read| {
        Sysprompt::from_fields(read).to_fields()
    });
}
