use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use taverne::format::chat::Timestamp;
use taverne::format::import::{ImportError, Names, Source, convert};
use taverne::store::chats::{ChatError, Chats, Groups, NewGroup};
use taverne::store::data_dir::{DataDir, Kind};

/// The moment `generate.mjs` holds SillyTavern's clock at.
const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_787_042);
const NAMES: Names<'static> = Names {
    user: "Pat",
    character: "Ada",
};

/// What SillyTavern's `/api/chats/import` makes of `input`: the files
/// `generate.mjs` wrote with its own converters.
fn sillytavern(input: &str, source: Source) -> Vec<String> {
    convert(input, source, NAMES, NOW).expect("the file imports")
}

#[test]
fn text_generation_webui() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/ooba.json"), Source::Json),
        [include_str!("sillytavern/ooba.out.jsonl")]
    );
}

#[test]
fn agnai() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/agnai.json"), Source::Json),
        [include_str!("sillytavern/agnai.out.jsonl")]
    );
}

#[test]
fn cai_tools_gives_a_chat_per_history() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/cai.json"), Source::Json),
        [
            include_str!("sillytavern/cai.out1.jsonl"),
            include_str!("sillytavern/cai.out2.jsonl"),
        ]
    );
}

#[test]
fn koboldai_lite_takes_its_own_names() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/kobold.json"), Source::Json),
        [include_str!("sillytavern/kobold.out.jsonl")]
    );
}

#[test]
fn risuai() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/risu.json"), Source::Json),
        [include_str!("sillytavern/risu.out.jsonl")]
    );
}

#[test]
fn chub_texts_come_out_of_their_objects() {
    assert_eq!(
        sillytavern(include_str!("sillytavern/chub.jsonl"), Source::Jsonl),
        [include_str!("sillytavern/chub.out.jsonl")]
    );
}

#[test]
fn a_sillytavern_chat_comes_back_byte_for_byte() {
    for chat in [
        include_str!("../store/chats/sillytavern/greeting.jsonl"),
        include_str!("../store/chats/sillytavern/escapes.jsonl"),
        include_str!("../store/chats/sillytavern/legacy.jsonl"),
    ] {
        assert_eq!(sillytavern(chat, Source::Jsonl), [chat]);
    }
}

#[test]
fn what_no_format_matches_is_refused() {
    let refused = |text, source| convert(text, source, NAMES, NOW).unwrap_err();
    assert!(matches!(refused("{}", Source::Json), ImportError::Unknown));
    assert!(matches!(
        refused("not json", Source::Json),
        ImportError::NotJson(_)
    ));
    assert!(matches!(
        refused(r#"{"mes":"no header"}"#, Source::Jsonl),
        ImportError::Unknown
    ));
}

/// A data folder of its own, removed when it drops.
struct Scratch {
    root: PathBuf,
    data: DataDir,
}

impl Scratch {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-import-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch folder");
        let data = DataDir::open(&root).expect("the data folder opens");
        Self { root, data }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

#[test]
fn each_imported_chat_lands_under_the_name_sillytavern_gives_it() {
    let scratch = Scratch::new("store");
    let chats = Chats::new(scratch.data.clone());
    let names = Names {
        user: "Pat",
        character: "Ada: \"the first\"",
    };
    let made = chats
        .import(
            "Ada",
            "The Inn: \"by night\"",
            include_str!("sillytavern/cai.json"),
            Source::Json,
            names,
            NOW,
        )
        .unwrap();
    let stamp = taverne::store::characters::humanized_time(
        std::time::UNIX_EPOCH + std::time::Duration::from_millis(1_767_603_787_042),
    );
    let base = format!("The Inn by night - {stamp} imported");
    assert_eq!(made, [base.clone(), format!("{base} (1)")]);
    let first = chats.read("Ada", &made[0]).unwrap();
    assert_eq!(first.message(0).unwrap().speaker().name(), &"Ada the first");
    assert_eq!(chats.list("Ada").unwrap().len(), 2);
}

#[test]
fn a_file_that_does_not_import_writes_nothing() {
    let scratch = Scratch::new("refused");
    let chats = Chats::new(scratch.data.clone());
    let refused = chats.import("Ada", "Ada", "{}", Source::Json, NAMES, NOW);
    assert!(matches!(refused, Err(ChatError::Import(_))));
    assert!(chats.list("Ada").unwrap().is_empty());
}

#[test]
fn a_group_import_copies_the_file_and_joins_the_group() {
    let scratch = Scratch::new("group");
    let chats = Chats::new(scratch.data.clone());
    let groups = Groups::new(scratch.data.clone());
    let group = groups.create(NewGroup::default(), NOW).unwrap();
    let text = include_str!("../store/chats/sillytavern/escapes.jsonl");
    let name = groups.import_chat(&chats, group.id(), text, NOW).unwrap();
    let path = scratch
        .data
        .file(Kind::GroupChats, &[&format!("{name}.jsonl")])
        .unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), text);
    let kept = groups.get(group.id()).unwrap();
    assert_eq!(kept.chats().last(), Some(&name.as_str()));
    assert_eq!(kept.chat_id(), group.chat_id());
}
