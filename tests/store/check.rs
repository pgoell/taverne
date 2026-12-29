use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use taverne::format::card::{self, Card};
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::settings::secrets::{OPENROUTER, Secrets, SecretsCipher};

use crate::Scratch;

const PIXEL: &[u8] = include_bytes!("../card/pixel.png");

/// What the fixture's card and chat say. No run of the command may print it.
const SECRET: &str = "the difference engine hums";

/// A good chat, as SillyTavern stores one: a header line, a message line, no
/// newline at the end.
const CHAT: &str = concat!(
    r#"{"user_name":"Ada","character_name":"Bob","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Bob","is_user":false,"mes":"the difference engine hums"}"#
);

/// The folders that hold one `.json` file each, with the name the fixture
/// gives that file.
const JSON_KINDS: [(Kind, &str); 9] = [
    (Kind::Worlds, "Difference Engine.json"),
    (Kind::NovelAiSettings, "Default.json"),
    (Kind::KoboldAiSettings, "Default.json"),
    (Kind::OpenAiSettings, "Default.json"),
    (Kind::TextGenSettings, "Default.json"),
    (Kind::Instruct, "Alpaca.json"),
    (Kind::Context, "Alpaca.json"),
    (Kind::Sysprompt, "Neutral.json"),
    (Kind::Reasoning, "DeepSeek.json"),
];

/// A folder with one file of every kind the command reads, each of which the
/// code gives back unchanged.
fn fixture(scratch: &Scratch) -> DataDir {
    let data = scratch.open();
    let card = Card {
        name: "Ada".to_owned(),
        description: SECRET.to_owned(),
        ..Card::default()
    };
    let png = card::write(PIXEL, &card).expect("a card PNG");
    write(&data, Kind::Characters, &["Ada.png"], &png);
    write(
        &data,
        Kind::Chats,
        &["Ada", "Ada - 2024.jsonl"],
        CHAT.as_bytes(),
    );
    write(
        &data,
        Kind::GroupChats,
        &["Party - 2024.jsonl"],
        CHAT.as_bytes(),
    );
    for (kind, name) in JSON_KINDS {
        write(&data, kind, &[name], br#"{"entries":{}}"#);
    }
    data
}

/// The fixture with one file of each kind that fails: a card that is no PNG, a
/// chat the code would not give back unchanged, and a world that is not JSON.
fn broken_fixture(scratch: &Scratch) -> DataDir {
    let data = fixture(scratch);
    write(&data, Kind::Characters, &["Broken.png"], b"not a PNG");
    write(
        &data,
        Kind::Chats,
        &["Ada", "Broken.jsonl"],
        b"not a chat line",
    );
    write(&data, Kind::Worlds, &["Broken.json"], br#"{"entries":"#);
    data
}

fn write(data: &DataDir, kind: Kind, names: &[&str], bytes: &[u8]) {
    let path = data.file(kind, names).expect("a file name");
    data.write(&path, &mut &bytes[..]).expect("a fixture file");
}

fn check(root: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_taverne"))
        .arg("check")
        .arg(root)
        .args(flags)
        .output()
        .expect("the binary runs")
}

/// Every file under `root` with what it holds, and every folder, so that a run
/// that wrote anything shows up as a difference.
fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    let mut left = vec![root.to_path_buf()];
    while let Some(path) = left.pop() {
        if path.is_dir() {
            found.push((path.clone(), None));
            left.extend(
                fs::read_dir(&path)
                    .expect("a readable folder")
                    .map(|entry| entry.expect("an entry").path()),
            );
        } else {
            found.push((
                path.clone(),
                Some(fs::read(&path).expect("a readable file")),
            ));
        }
    }
    found.sort();
    found
}

fn without_secrets(run: &Output) -> String {
    let out = String::from_utf8_lossy(&run.stdout).into_owned();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!out.contains(SECRET), "{out}");
    assert!(!said.contains(SECRET), "{said}");
    out
}

#[test]
fn counts_every_kind_of_a_read_only_folder_and_writes_nothing() {
    let scratch = Scratch::new("check-good");
    let data = fixture(&scratch);
    let root = scratch.data();
    scratch.seal();
    let before = tree(&root);

    let run = check(&root, &[]);

    assert!(run.status.success(), "{run:?}");
    assert_eq!(
        without_secrets(&run),
        "characters: 1 checked, 0 failed\n\
         chats: 1 checked, 0 failed\n\
         group chats: 1 checked, 0 failed\n\
         worlds: 1 checked, 0 failed\n\
         NovelAI Settings: 1 checked, 0 failed\n\
         KoboldAI Settings: 1 checked, 0 failed\n\
         OpenAI Settings: 1 checked, 0 failed\n\
         TextGen Settings: 1 checked, 0 failed\n\
         instruct: 1 checked, 0 failed\n\
         context: 1 checked, 0 failed\n\
         sysprompt: 1 checked, 0 failed\n\
         reasoning: 1 checked, 0 failed\n\
         12 checked, 0 failed\n"
    );
    assert_eq!(tree(&root), before);
    assert!(data.user().join("characters/Ada.png").exists());
}

#[test]
fn fails_on_a_file_it_cannot_read_and_counts_the_reason() {
    let scratch = Scratch::new("check-broken");
    broken_fixture(&scratch);
    let root = scratch.data();
    scratch.seal();
    let before = tree(&root);

    let run = check(&root, &[]);

    let out = without_secrets(&run);
    assert!(!run.status.success(), "{out}");
    for line in [
        "characters: 2 checked, 1 failed",
        "  not a PNG file: 1",
        "chats: 2 checked, 1 failed",
        "  changes when written: 1",
        "worlds: 2 checked, 1 failed",
        "  not JSON: 1",
        "15 checked, 3 failed",
    ] {
        assert!(out.contains(line), "{line:?} is missing from\n{out}");
    }
    assert!(!out.contains("Broken"), "{out}");
    assert_eq!(tree(&root), before);
}

#[test]
fn names_the_files_that_failed_only_when_asked() {
    let scratch = Scratch::new("check-names");
    broken_fixture(&scratch);
    let root = scratch.data();
    scratch.seal();

    let run = check(&root, &["--names"]);

    let out = without_secrets(&run);
    assert!(!run.status.success(), "{out}");
    for name in [
        Path::new("characters").join("Broken.png"),
        Path::new("chats").join("Ada").join("Broken.jsonl"),
        Path::new("worlds").join("Broken.json"),
    ] {
        let shown = format!("    {}\n", name.display());
        assert!(out.contains(&shown), "{shown:?} is missing from\n{out}");
    }
}

#[test]
fn handles_an_encrypted_secrets_file_without_failing_or_leaking() {
    let scratch = Scratch::new("check-encrypted-secrets");
    let data = fixture(&scratch).with_secrets_cipher(SecretsCipher::from_bytes([0x33; 32]));
    let mut secrets = Secrets::read(&data).expect("reads");
    secrets.add(OPENROUTER, "sk-or-v1-encrypted-check-secret", "taverne");
    secrets.save(&data).expect("saves encrypted");
    let root = scratch.data();
    scratch.seal();

    let run = check(&root, &["--names"]);

    assert!(run.status.success(), "{run:?}");
    let out = without_secrets(&run);
    assert!(!out.contains("sk-or-v1-encrypted-check-secret"), "{out}");
    assert!(!out.contains("xchacha20poly1305"), "{out}");
    assert!(out.ends_with("12 checked, 0 failed\n"), "{out}");
}
