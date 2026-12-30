use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use taverne::format::card::{self, Card};
use taverne::format::chat::{Chat, Timestamp};
use taverne::store::characters::{Characters, Chats as DeleteChats};
use taverne::store::chats::{Chats, Folder as ChatFolder, Groups, NewGroup, Overwrite};
use taverne::store::data_dir::{DataDir, Kind};
use taverne::store::index::{CardEntry, Hit, Index, Owner};

use crate::Scratch;

mod scoped;
mod vectors;

const ADA_CHAT: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"The engine weaves algebraic patterns."}"#,
    "\n",
    r#"{"name":"User","is_user":true,"send_date":"2026-01-05T09:04:00.000Z","mes":"Like a loom weaves flowers? Café au lait first."}"#,
);

const BOB_CHAT: &str = concat!(
    r#"{"user_name":"User","character_name":"Bob","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Bob","is_user":false,"send_date":1767603900000,"mes":"Gears and \"quotes\" and *stars*."}"#,
);

struct Folder {
    _scratch: Scratch,
    data: DataDir,
}

impl Folder {
    fn new(label: &str) -> Self {
        let scratch = Scratch::new(label);
        let data = scratch.open();
        let characters = Characters::new(data.clone());
        for (name, tags) in [("Ada", vec!["math"]), ("Bob", vec![])] {
            let card = Card {
                name: name.to_owned(),
                tags: tags.into_iter().map(str::to_owned).collect(),
                ..Card::default()
            };
            characters.create(&card, None).expect("a card");
        }
        fs::write(data.path(Kind::Characters).join("broken.png"), b"no png").expect("a file");
        let folder = Self {
            _scratch: scratch,
            data,
        };
        fs::write(folder.chat("Ada", "first"), ADA_CHAT).expect("a chat");
        fs::write(folder.chat("Bob", "only"), BOB_CHAT).expect("a chat");
        folder
    }

    fn chat(&self, card: &str, chat: &str) -> PathBuf {
        self.data
            .file(Kind::Chats, &[card, &format!("{chat}.jsonl")])
            .expect("a chat path")
    }

    fn card(&self, stem: &str) -> PathBuf {
        self.data.path(Kind::Characters).join(format!("{stem}.png"))
    }

    fn index(&self) -> Index {
        Index::open(self.data.clone()).expect("the index opens")
    }
}

type Answers = (
    Vec<CardEntry>,
    Vec<taverne::store::chats::ChatInfo>,
    Vec<Hit>,
);

fn answers(index: &Index) -> Answers {
    (
        index.characters().expect("the characters"),
        index.chats("Ada").expect("Ada's chats"),
        index.search("weaves", 10).expect("a search"),
    )
}

fn card_of(hit: &Hit) -> &str {
    match &hit.owner {
        Owner::Card(card) => card,
        Owner::Group(group) => panic!("a hit in the group {group}"),
    }
}

/// Moves the file's last change `seconds` into the past, so that a write
/// right after it shows as a change, and two files' order of change holds,
/// even on a file system that keeps coarse times.
fn age(path: &PathBuf, seconds: u64) {
    let file = fs::File::options()
        .write(true)
        .open(path)
        .expect("the file");
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .expect("the time is set");
}

#[test]
fn lists_the_cards_without_the_broken_file() {
    let folder = Folder::new("index-cards");
    let found = folder.index().characters().expect("the characters");
    let names: Vec<_> = found.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["Ada", "Bob"]);
    assert_eq!(found[0].stem, "Ada");
    assert_eq!(found[0].tags, ["math"]);
    assert!(
        found[0]
            .create_date
            .as_ref()
            .is_some_and(|date| date.is_string())
    );
    let size = fs::metadata(folder.card("Ada")).expect("the card").len();
    assert_eq!(found[0].size, size);
}

#[test]
fn tells_of_chats_as_the_chats_folder_does() {
    let folder = Folder::new("index-chats");
    let index = folder.index();
    let chats = Chats::new(folder.data.clone());
    for card in ["Ada", "Bob", "Nobody"] {
        assert_eq!(
            index.chats(card).expect("indexed chats"),
            chats.list(card).expect("listed chats"),
        );
    }
}

#[test]
fn finds_messages_by_their_words() {
    let folder = Folder::new("index-search");
    let index = folder.index();
    let hits = index.search("weaves", 10).expect("a search");
    let places: Vec<_> = hits
        .iter()
        .map(|hit| (card_of(hit), hit.chat.as_str(), hit.message))
        .collect();
    assert_eq!(places, [("Ada", "first", 1), ("Ada", "first", 0)]);
    let both = index.search("LOOM cafe", 10).expect("a search");
    assert_eq!(both.len(), 1);
    assert_eq!(
        both[0].text,
        "Like a loom weaves flowers? Café au lait first."
    );
    assert_eq!(index.search("loom gears", 10).expect("a search"), []);
    assert_eq!(
        index
            .search("\"quotes\" *stars*", 10)
            .expect("a search")
            .len(),
        1
    );
    assert_eq!(index.search("  ", 10).expect("a search"), []);
    assert_eq!(index.search("weaves", 1).expect("a search").len(), 1);
}

#[test]
fn a_deleted_index_comes_back_with_the_same_answers() {
    let folder = Folder::new("index-rebuild");
    let index = folder.index();
    let before = answers(&index);
    drop(index);
    fs::remove_file(folder.data.index()).expect("the index file is removed");
    assert_eq!(answers(&folder.index()), before);
}

#[test]
fn an_index_from_before_nicknames_is_built_again_with_them() {
    let folder = Folder::new("index-upgrade");
    let characters = Characters::new(folder.data.clone());
    let mut inn = characters.read("Bob").expect("the card").card;
    inn.nickname = Some("Mara".to_owned());
    characters.edit("Bob", &inn).expect("the card is written");
    let built = answers(&folder.index());
    let old = rusqlite::Connection::open(folder.data.index()).expect("the index file");
    old.execute_batch("ALTER TABLE card DROP COLUMN chat_name; PRAGMA user_version = 5;")
        .expect("the layout before nicknames");
    drop(old);

    let upgraded = answers(&folder.index());

    let names: Vec<_> = upgraded
        .0
        .iter()
        .map(|entry| (entry.name.as_str(), entry.chat_name.as_str()))
        .collect();
    assert_eq!(names, [("Ada", "Ada"), ("Bob", "Mara")]);
    assert_eq!(upgraded, built);
}

#[test]
fn an_unreadable_index_is_built_again() {
    let folder = Folder::new("index-garbage");
    let before = answers(&folder.index());
    let path = folder.data.index();
    for suffix in ["-wal", "-shm"] {
        drop(fs::remove_file(format!("{}{suffix}", path.display())));
    }
    fs::write(&path, b"this is no database, only text that fills a page").expect("written");
    assert_eq!(answers(&folder.index()), before);
}

#[test]
fn sees_changes_made_behind_its_back() {
    let folder = Folder::new("index-behind");
    let index = folder.index();
    assert_eq!(index.search("phlogiston", 10).expect("a search"), []);

    let path = folder.card("Ada");
    age(&path, 60);
    let mut changed = card::read(&fs::read(&path).expect("the png")).expect("a card");
    changed.name = "Ada Lovelace".to_owned();
    changed.tags.push("poetry".to_owned());
    let png = card::write(&fs::read(&path).expect("the png"), &changed).expect("a png");
    fs::write(&path, png).expect("the card is changed");

    let chat = folder.chat("Ada", "first");
    age(&chat, 60);
    let more = r#"{"name":"Ada","is_user":false,"send_date":1767604000000,"mes":"Phlogiston is not real."}"#;
    fs::write(&chat, format!("{ADA_CHAT}\n{more}")).expect("the chat is changed");
    fs::remove_file(folder.chat("Bob", "only")).expect("Bob's chat is removed");
    fs::remove_file(folder.card("Bob")).expect("Bob's card is removed");

    let cards = index.characters().expect("the characters");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].name, "Ada Lovelace");
    assert_eq!(cards[0].tags, ["math", "poetry"]);
    let chats = index.chats("Ada").expect("Ada's chats");
    assert_eq!(chats[0].chat_items, 3);
    assert_eq!(chats[0].mes, "Phlogiston is not real.");
    let hits = index.search("phlogiston", 10).expect("a search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message, 2);
    assert_eq!(index.search("gears", 10).expect("a search"), []);
    assert_eq!(index.chats("Bob").expect("Bob's chats"), []);
}

#[test]
fn lives_outside_the_user_folder() {
    let folder = Folder::new("index-place");
    drop(folder.index());
    let path = folder.data.index();
    assert!(path.is_file());
    assert!(!path.starts_with(folder.data.user()));
    assert_eq!(
        path.parent(),
        folder
            .data
            .user()
            .parent()
            .map(|root| root.join("_taverne"))
            .as_deref()
    );
}

#[test]
fn finds_the_chat_changed_last_first() {
    let folder = Folder::new("index-order");
    let second = folder.chat("Bob", "second");
    fs::write(&second, BOB_CHAT.replace("Gears", "Engine")).expect("a chat");
    let index = folder.index();
    let chats = |hits: Vec<Hit>| -> Vec<String> {
        hits.iter().map(|hit| card_of(hit).to_owned()).collect()
    };
    let first = folder.chat("Ada", "first");
    age(&first, 60);
    age(&second, 60);
    fs::write(&second, BOB_CHAT.replace("Gears", "Engine ")).expect("a chat");
    assert_eq!(
        chats(index.search("engine", 10).expect("a search")),
        ["Bob", "Ada"]
    );
    fs::write(&first, format!("{ADA_CHAT}\n")).expect("a chat");
    age(&second, 30);
    age(&first, 20);
    assert_eq!(
        chats(index.search("engine", 10).expect("a search")),
        ["Ada", "Bob"]
    );
}

#[test]
fn a_look_at_one_card_keeps_the_order_of_changes() {
    let folder = Folder::new("index-one-card");
    let index = folder.index();
    let bob = folder.chat("Bob", "only");
    let ada = folder.chat("Ada", "first");
    age(&bob, 60);
    age(&ada, 60);
    fs::write(&bob, BOB_CHAT.replace("Gears", "Engine")).expect("a chat");
    fs::write(&ada, format!("{ADA_CHAT}\n")).expect("a chat");
    age(&bob, 30);
    age(&ada, 20);
    index.chats("Ada").expect("Ada's chats");
    let cards: Vec<String> = index
        .search("engine", 10)
        .expect("a search")
        .iter()
        .map(|hit| card_of(hit).to_owned())
        .collect();
    assert_eq!(cards, ["Ada", "Bob"]);
}

#[test]
fn a_card_that_could_not_be_read_comes_back() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("index-unreadable");
    let path = folder.card("Ada");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).expect("locked");
    let index = folder.index();
    let locked = index.characters().expect("the characters");
    if fs::read(&path).is_err() {
        assert_eq!(locked.len(), 1);
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("unlocked");
    let names: Vec<_> = index
        .characters()
        .expect("the characters")
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["Ada", "Bob"]);
}

#[test]
fn a_chat_that_could_not_be_read_keeps_no_other_from_answering() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("index-unreadable-chat");
    let path = folder.chat("Bob", "only");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).expect("locked");
    let index = folder.index();
    assert_eq!(index.chats("Ada").expect("Ada's chats").len(), 1);
    assert_eq!(index.search("weaves", 10).expect("a search").len(), 2);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("unlocked");
    assert_eq!(index.search("gears", 10).expect("a search").len(), 1);
}

#[test]
fn lists_and_finds_group_chats() {
    let folder = Folder::new("index-groups");
    let groups = Groups::new(folder.data.clone());
    let chats = Chats::new(folder.data.clone());
    let now = Timestamp::from_unix_millis(1_767_603_787_042);
    let group = groups
        .create(
            NewGroup {
                chats: Some(vec!["tea".to_owned(), "unsaved".to_owned()]),
                ..NewGroup::default()
            },
            now,
        )
        .expect("a group");
    let tea = Chat::parse(&ADA_CHAT.replace("algebraic", "teapot"));
    chats
        .save(ChatFolder::Group, "tea", &tea, Overwrite::Forced, now)
        .expect("a group chat");
    chats
        .save(ChatFolder::Group, "orphan", &tea, Overwrite::Forced, now)
        .expect("a chat no group names");
    let index = folder.index();

    let listed = index.group_chats(&group).expect("the group's chats");
    let saved = chats.list(ChatFolder::Group).expect("listed");
    assert_eq!(listed.len(), 1);
    assert_eq!(
        Some(&listed[0]),
        saved.iter().find(|info| info.file_id == "tea")
    );

    let hits = index.search("teapot", 10).expect("a search");
    let places: Vec<_> = hits
        .iter()
        .map(|hit| (hit.owner.clone(), hit.chat.as_str(), hit.message))
        .collect();
    assert_eq!(places, [(Owner::Group(group.id().to_owned()), "tea", 0)]);
    let ada: Vec<_> = index
        .chats("Ada")
        .expect("Ada's chats")
        .into_iter()
        .map(|info| info.file_id)
        .collect();
    assert_eq!(ada, ["first"]);
}

#[test]
fn tells_which_cards_are_favourites_as_they_change() {
    let folder = Folder::new("index-favourites");
    let index = folder.index();
    let favourites = |index: &Index| -> Vec<bool> {
        index
            .characters()
            .expect("the characters")
            .iter()
            .map(|entry| entry.fav)
            .collect()
    };
    assert_eq!(favourites(&index), [false, false]);

    let path = folder.card("Bob");
    age(&path, 60);
    let mut changed = card::read(&fs::read(&path).expect("the png")).expect("a card");
    changed.extensions.fav = true;
    let png = card::write(&fs::read(&path).expect("the png"), &changed).expect("a png");
    fs::write(&path, png).expect("the card is changed");

    assert_eq!(favourites(&index), [false, true]);
}

#[test]
fn sole_writer_skips_clean_scans_until_mutated() {
    let folder = Folder::new("index-sole-writer-clean");
    let data = folder.data.clone().without_watch();
    let index = Index::open(data.clone()).expect("the index opens");
    assert_eq!(index.characters().unwrap().len(), 2);
    assert_eq!(index.recent(10).unwrap().len(), 2);
    assert_eq!(index.chat_engagement().unwrap().len(), 2);

    fs::remove_file(folder.card("Bob")).unwrap();
    fs::remove_file(folder.chat("Bob", "only")).unwrap();
    assert_eq!(index.characters().unwrap().len(), 2);
    assert_eq!(index.card_profiles().unwrap().len(), 2);
    assert_eq!(index.chats("Bob").unwrap().len(), 1);
    assert_eq!(index.search("gears", 10).unwrap().len(), 1);

    let cara = Characters::new(data.clone())
        .create(
            &Card {
                name: "Cara".to_owned(),
                ..Card::default()
            },
            None,
        )
        .unwrap();
    let names: Vec<_> = index
        .characters()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["Ada", "Cara"]);
    assert_eq!(index.chats("Bob").unwrap().len(), 1);

    let now = Timestamp::from_unix_millis(1_767_603_787_042);
    let fresh = Chat::parse(&ADA_CHAT.replace("algebraic", "compass"));
    Chats::new(data)
        .save(cara.stem.as_str(), "voyage", &fresh, Overwrite::Forced, now)
        .unwrap();
    assert_eq!(index.chats("Bob").unwrap().len(), 0);
    assert_eq!(index.chats(&cara.stem).unwrap().len(), 1);
    assert_eq!(index.search("compass", 10).unwrap().len(), 1);
}

#[test]
fn sole_writer_refreshes_on_renames_and_deletes() {
    let folder = Folder::new("index-sole-writer-mutations");
    let data = folder.data.clone().without_watch();
    let index = Index::open(data.clone()).expect("the index opens");
    let characters = Characters::new(data.clone());
    let chats = Chats::new(data);
    let now = Timestamp::from_unix_millis(1_767_603_787_042);
    let fresh = Chat::parse(&ADA_CHAT.replace("algebraic", "compass"));

    chats.rename("Ada", "first", "renamed").unwrap();
    let renamed_chats: Vec<_> = index
        .chats("Ada")
        .unwrap()
        .into_iter()
        .map(|info| info.file_id)
        .collect();
    assert_eq!(renamed_chats, ["renamed"]);

    let moved = characters.rename("Ada", "Clara").unwrap();
    assert_eq!(index.chats("Ada").unwrap().len(), 0);
    assert_eq!(index.chats(&moved.stem).unwrap().len(), 1);

    chats.delete(moved.stem.as_str(), "renamed").unwrap();
    assert_eq!(index.chats(&moved.stem).unwrap().len(), 0);

    chats
        .save(
            moved.stem.as_str(),
            "epilogue",
            &fresh,
            Overwrite::Forced,
            now,
        )
        .unwrap();
    assert_eq!(index.chats(&moved.stem).unwrap().len(), 1);
    characters.delete(&moved.stem, DeleteChats::Delete).unwrap();
    assert_eq!(index.chats(&moved.stem).unwrap().len(), 0);
    let remaining: Vec<_> = index
        .characters()
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(remaining, ["Bob"]);
}
