use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::Command;

use taverne::store::data_dir::{DataDir, DataDirError, Kind};

use crate::{Scratch, names};

struct Breaks {
    left: usize,
}

impl Read for Breaks {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::Error::other("the source broke"));
        }
        let take = self.left.min(buffer.len());
        buffer[..take].fill(b'n');
        self.left -= take;
        Ok(take)
    }
}

#[test]
fn writes_a_file_and_leaves_no_temp_file() {
    let scratch = Scratch::new("write");
    let data = scratch.open();
    let card = data
        .file(Kind::Characters, &["Ada.png"])
        .expect("a card file name");

    data.write(&card, &mut &b"first"[..]).expect("a write");
    data.write(&card, &mut &b"second"[..]).expect("a rewrite");

    assert_eq!(fs::read_to_string(&card).expect("the card"), "second");
    assert_eq!(names(&data.path(Kind::Characters)), ["Ada.png"]);
}

#[test]
fn keeps_the_old_file_whole_when_a_write_is_cut_short() {
    let scratch = Scratch::new("cut-short");
    let data = scratch.open();
    let card = data
        .file(Kind::Characters, &["Ada.png"])
        .expect("a card file name");
    data.write(&card, &mut &b"old"[..]).expect("a write");

    let cut = data.write(&card, &mut Breaks { left: 4096 });

    assert!(matches!(cut, Err(DataDirError::Io { .. })), "{cut:?}");
    assert_eq!(fs::read_to_string(&card).expect("the card"), "old");
    assert_eq!(names(&data.path(Kind::Characters)), ["Ada.png"]);
}

#[test]
fn refuses_a_name_that_is_no_file_name() {
    let scratch = Scratch::new("no-name");
    let data = scratch.open();

    for name in [
        "", ".", "..", "...", "   ", "/", "con", "NUL.txt", "lpt9.png",
    ] {
        let named = data.file(Kind::Characters, &[name]);
        assert!(matches!(named, Err(DataDirError::Name(_))), "{name:?}");
    }
}

#[test]
fn keeps_a_name_from_outside_inside_its_folder() {
    let scratch = Scratch::new("inside");
    let data = scratch.open();
    let folder = data.path(Kind::Characters);

    for name in ["../x", "a/b", "..\\..\\x", "/etc/passwd", "a:b*c?.png"] {
        let named = data.file(Kind::Characters, &[name]).expect(name);
        assert_eq!(named.parent(), Some(folder.as_path()), "{name:?}");
        assert!(named.starts_with(&folder), "{name:?}");
    }

    assert_eq!(
        data.file(Kind::Characters, &["../x"]).expect("a name"),
        folder.join("..x")
    );
}

#[test]
fn cuts_a_long_name_to_255_bytes_on_a_character_boundary() {
    let scratch = Scratch::new("long");
    let data = scratch.open();
    let name = "ä".repeat(200);

    let named = data.file(Kind::Characters, &[&name]).expect("a name");

    let cut = named.file_name().expect("a file name").to_string_lossy();
    assert_eq!(cut.len(), 254);
    assert_eq!(cut, "ä".repeat(127));
}

#[test]
fn refuses_a_write_to_a_path_outside_the_data_folder() {
    let scratch = Scratch::new("outside");
    let data = scratch.open();
    let outside = scratch.root.join("stolen");

    for path in [
        outside.clone(),
        data.path(Kind::Characters).join("../../../stolen"),
        PathBuf::from("/tmp/stolen"),
    ] {
        let written = data.write(&path, &mut &b"theirs"[..]);
        assert!(matches!(written, Err(DataDirError::Outside(_))), "{path:?}");
    }
    assert!(!outside.exists());
}

#[test]
fn lists_the_cards_and_the_chats_of_a_card() {
    let scratch = Scratch::new("list");
    let data = scratch.open();
    for name in ["Ada.png", "Bo.png", "notes.txt"] {
        let path = data.file(Kind::Characters, &[name]).expect(name);
        data.write(&path, &mut &b"card"[..]).expect(name);
    }
    for name in [
        "Ada - 2024-01-01@12h00m00s.jsonl",
        "Ada - 2024-02-02@09h30m00s.jsonl",
        "Ada.png",
    ] {
        let path = data.file(Kind::Chats, &["Ada", name]).expect(name);
        data.write(&path, &mut &b"{}"[..]).expect(name);
    }

    let cards = data.cards().expect("the cards");
    let chats = data.chats("Ada").expect("Ada's chats");

    assert_eq!(
        cards,
        [
            data.path(Kind::Characters).join("Ada.png"),
            data.path(Kind::Characters).join("Bo.png"),
        ]
    );
    assert_eq!(
        chats,
        [
            data.path(Kind::Chats)
                .join("Ada/Ada - 2024-01-01@12h00m00s.jsonl"),
            data.path(Kind::Chats)
                .join("Ada/Ada - 2024-02-02@09h30m00s.jsonl"),
        ]
    );
    assert!(data.chats("Bo").expect("Bo's chats").is_empty());
}

#[test]
fn lists_nothing_in_a_data_folder_that_was_never_written_to() {
    let scratch = Scratch::new("empty");
    let data = scratch.open();

    assert!(data.cards().expect("the cards").is_empty());
    assert!(data.chats("Ada").expect("Ada's chats").is_empty());
    assert!(!data.user().exists());
}

#[test]
fn writes_settings_and_secrets_in_the_user_folder() {
    let scratch = Scratch::new("settings");
    let data = scratch.open();

    for path in [data.settings(), data.secrets()] {
        data.write(&path, &mut &b"{}"[..]).expect("a write");
        assert_eq!(path.parent(), Some(data.user()));
        assert_eq!(fs::read_to_string(&path).expect("the file"), "{}");
    }
    assert_eq!(
        names(data.user()),
        ["secrets.json".to_owned(), "settings.json".to_owned()]
    );
}

#[test]
fn names_every_folder_as_sillytavern_does() {
    let scratch = Scratch::new("folders");
    let data = scratch.open();
    let user = data.user().to_path_buf();

    let folders: Vec<PathBuf> = Kind::ALL.iter().map(|kind| data.path(*kind)).collect();

    assert_eq!(
        folders,
        [
            "thumbnails",
            "thumbnails/bg",
            "thumbnails/avatar",
            "thumbnails/persona",
            "worlds",
            "user",
            "User Avatars",
            "user/images",
            "groups",
            "group chats",
            "chats",
            "characters",
            "backgrounds",
            "NovelAI Settings",
            "KoboldAI Settings",
            "OpenAI Settings",
            "TextGen Settings",
            "themes",
            "movingUI",
            "extensions",
            "instruct",
            "context",
            "QuickReplies",
            "assets",
            "user/workflows",
            "user/files",
            "vectors",
            "backups",
            "sysprompt",
            "reasoning",
        ]
        .map(|folder| user.join(folder))
    );
    assert!(user.ends_with("default-user"));
}

#[test]
fn refuses_a_data_folder_that_is_missing_or_is_a_file() {
    let scratch = Scratch::new("open");
    let missing = scratch.root.join("gone");
    let file = scratch.root.join("file");
    fs::write(&file, b"not a folder").expect("a file");

    let opened = DataDir::open(&missing);
    let on_a_file = DataDir::open(&file);

    assert!(
        matches!(opened, Err(DataDirError::Missing(_))),
        "{opened:?}"
    );
    assert!(
        matches!(on_a_file, Err(DataDirError::NotAFolder(_))),
        "{on_a_file:?}"
    );
    assert!(
        opened
            .unwrap_err()
            .to_string()
            .contains(missing.to_str().expect("a printable path"))
    );
}

#[test]
fn the_binary_names_the_missing_data_folder_and_fails() {
    let scratch = Scratch::new("binary");
    let missing = scratch.root.join("gone");

    let run = Command::new(env!("CARGO_BIN_EXE_taverne"))
        .env("TAVERNE_DATA", &missing)
        .output()
        .expect("the binary runs");

    let said = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "{run:?}");
    assert!(
        said.contains(missing.to_str().expect("a printable path")),
        "{said}"
    );
    assert!(said.contains("TAVERNE_DATA"), "{said}");
}

#[test]
fn keeps_the_extension_of_a_name_it_cuts() {
    let scratch = Scratch::new("long-extension");
    let data = scratch.open();
    let file = |name: &str| {
        let path = data.file(Kind::Worlds, &[name]).expect("a name");
        path.file_name()
            .expect("a file name")
            .to_string_lossy()
            .into_owned()
    };

    for stem in ["a".repeat(300), "\u{1f409}".repeat(80)] {
        let cut = file(&format!("{stem}.json"));
        assert!((252..=255).contains(&cut.len()), "{} bytes", cut.len());
        assert!(cut.ends_with(".json"), "{cut}");
        assert_eq!(file(&cut), cut);
        assert_ne!(cut, file(&format!("{stem}2.json")));
    }

    let whole = format!("{}.json", "a".repeat(250));
    assert_eq!(file(&whole), whole);
    let sentence = format!("Dr. {}", "a b ".repeat(80));
    assert_eq!(file(&sentence), sentence[..255]);
}

#[test]
fn writes_a_file_whose_name_is_as_long_as_a_name_may_be() {
    let scratch = Scratch::new("long-write");
    let data = scratch.open();
    let name = format!("{}.json", "a".repeat(250));
    let path = data.file(Kind::Worlds, &[&name]).expect("a name");

    data.write(&path, &mut &b"{}"[..]).expect("a write");

    assert_eq!(names(&data.path(Kind::Worlds)), [name]);
}
