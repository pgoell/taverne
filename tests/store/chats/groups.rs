use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use taverne::format::card::Card;
use taverne::format::chat::{Chat, Timestamp};
use taverne::store::characters::{Character, humanized_time};
use taverne::store::chats::{
    Activation, ChatError, Chats, Folder, Generation, Group, GroupError, Groups, NewGroup,
    Overwrite,
};
use taverne::store::data_dir::{DataDir, Kind};

use super::{GREETING, kept};
use crate::Scratch;

/// The fixtures `sillytavern/groups/generate.mjs` writes with SillyTavern 1.19.0's own
/// code, run at the moment [`NOW`].
const CREATED: &str = include_str!("sillytavern/groups/created.json");
const BARE: &str = include_str!("sillytavern/groups/bare.json");
const EDITED: &str = include_str!("sillytavern/groups/edited.json");
const SOLO: &str = include_str!("sillytavern/groups/solo.jsonl");
const CONVERTED: &str = include_str!("sillytavern/groups/converted.jsonl");

const NOW: i64 = 1_767_603_787_042;
const ID: &str = "1767603787042";
const FIRST_CHAT: &str = "2026-01-05@09h03m07s042ms";

fn now() -> Timestamp {
    Timestamp::from_unix_millis(NOW)
}

fn humanized(when: Timestamp) -> String {
    let millis = u64::try_from(when.unix_millis()).expect("after the epoch");
    humanized_time(std::time::UNIX_EPOCH + std::time::Duration::from_millis(millis))
}

struct Setup {
    _scratch: Scratch,
    data: DataDir,
}

impl Setup {
    fn new(label: &str) -> Self {
        let scratch = Scratch::new(label);
        let data = scratch.open();
        Self {
            _scratch: scratch,
            data,
        }
    }

    fn groups(&self) -> Groups {
        Groups::new(self.data.clone())
    }

    fn chats(&self) -> Chats {
        Chats::new(self.data.clone())
    }

    fn group_file(&self, id: &str) -> PathBuf {
        self.data.path(Kind::Groups).join(format!("{id}.json"))
    }

    fn chat_file(&self, chat: &str) -> PathBuf {
        self.data
            .path(Kind::GroupChats)
            .join(format!("{chat}.jsonl"))
    }

    fn put_group(&self, id: &str, text: &str) {
        fs::create_dir_all(self.data.path(Kind::Groups)).expect("the groups folder");
        fs::write(self.group_file(id), text).expect("a group");
    }

    fn put_chat(&self, chat: &str, text: &str) {
        fs::create_dir_all(self.data.path(Kind::GroupChats)).expect("the group chats folder");
        fs::write(self.chat_file(chat), text).expect("a group chat");
    }

    fn stored_group(&self, id: &str) -> String {
        fs::read_to_string(self.group_file(id)).expect("the group is readable")
    }
}

fn tea_party() -> NewGroup {
    NewGroup {
        name: Some("Tea \"Party\" \u{2615}".to_owned()),
        members: vec!["Ada.png".to_owned(), "Bob.png".to_owned()],
        allow_self_responses: true,
        activation: Activation::Pooled,
        generation: Generation::Append,
        disabled_members: vec!["Bob.png".to_owned()],
        fav: Some(true),
        chat_id: Some(FIRST_CHAT.to_owned()),
        chats: Some(vec![FIRST_CHAT.to_owned()]),
        ..NewGroup::default()
    }
}

#[test]
fn creates_a_group_byte_for_byte_as_sillytavern() {
    let folder = Setup::new("groups-create");
    let made = folder.groups().create(tea_party(), now()).expect("a group");
    assert_eq!(made.id(), ID);
    assert_eq!(folder.stored_group(ID), CREATED);

    let other = Setup::new("groups-create-bare");
    other
        .groups()
        .create(NewGroup::default(), now())
        .expect("a group");
    assert_eq!(other.stored_group(ID), BARE);
}

#[test]
fn reads_what_a_group_holds() {
    let folder = Setup::new("groups-read");
    folder.put_group(ID, CREATED);
    let group = folder.groups().get(ID).expect("the group");
    assert_eq!(group.name(), "Tea \"Party\" \u{2615}");
    assert_eq!(group.members(), ["Ada.png", "Bob.png"]);
    assert_eq!(group.muted(), ["Bob.png"]);
    assert_eq!(group.activation(), Some(Activation::Pooled));
    assert_eq!(group.generation(), Some(Generation::Append));
    assert!(group.allows_self_responses());
    assert!(group.is_favorite());
    assert_eq!(group.chat_id(), FIRST_CHAT);
    assert_eq!(group.chats(), [FIRST_CHAT]);
}

#[test]
fn a_group_saved_unchanged_is_the_file_sillytavern_wrote() {
    let folder = Setup::new("groups-edit");
    folder.put_group(ID, EDITED);
    let groups = folder.groups();
    let group = groups.get(ID).expect("the group");
    groups.save(&group).expect("saved");
    assert_eq!(folder.stored_group(ID), EDITED);
}

#[test]
fn changes_a_group_and_keeps_every_other_key() {
    let folder = Setup::new("groups-change");
    folder.put_group(ID, EDITED);
    let groups = folder.groups();
    let mut fields = groups.get(ID).expect("the group").into_fields();
    fields.insert("name".to_owned(), Value::from("Renamed"));
    let group = Group::from_fields(fields).expect("still a group");
    groups.save(&group).expect("saved");
    let stored = folder.stored_group(ID);
    assert_eq!(
        stored,
        EDITED.replace("\"Lone \\ud83d half\"", "\"Renamed\"")
    );
}

#[test]
fn turns_down_a_group_without_an_id() {
    let fields = serde_json::from_str(r#"{"name":"Nobody"}"#).expect("an object");
    assert!(Group::from_fields(fields).is_none());
    let numbered = serde_json::from_str(r#"{"id":5}"#).expect("an object");
    assert!(Group::from_fields(numbered).is_none());
}

#[test]
fn lists_groups_with_the_size_and_date_of_their_chats() {
    let folder = Setup::new("groups-list");
    folder.put_group(ID, CREATED);
    folder.put_group("broken", "{ not json");
    folder.put_chat(FIRST_CHAT, GREETING);
    folder.put_chat("stranger", GREETING);
    let found = folder.groups().list().expect("the groups");
    assert_eq!(found.len(), 1);
    let fields = found[0].fields();
    assert_eq!(
        fields.get("chat_size"),
        Some(&Value::from(GREETING.len() as u64))
    );
    let changed = fs::metadata(folder.chat_file(FIRST_CHAT))
        .and_then(|stat| stat.modified())
        .expect("a time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch");
    let last = fields
        .get("date_last_chat")
        .and_then(Value::as_f64)
        .expect("a number");
    assert!((last - changed.as_secs_f64() * 1e3).abs() < 1.0, "{last}");
    assert!(fields.get("date_added").is_some_and(Value::is_number));
    let created = fields
        .get("create_date")
        .and_then(Value::as_str)
        .expect("a date");
    assert_eq!(created.len(), "2026-01-05T09:03:07.042Z".len(), "{created}");
}

#[test]
fn deletes_a_group_with_its_chats_only() {
    let folder = Setup::new("groups-delete");
    folder.put_group(ID, CREATED);
    folder.put_chat(FIRST_CHAT, GREETING);
    folder.put_chat("stranger", GREETING);
    let groups = folder.groups();
    groups.delete(ID).expect("deleted");
    assert_eq!(kept(&folder.data.path(Kind::Groups)), Vec::<String>::new());
    assert_eq!(
        kept(&folder.data.path(Kind::GroupChats)),
        ["stranger.jsonl"]
    );
    assert!(matches!(groups.delete(ID), Err(GroupError::Missing(id)) if id == ID));
}

#[test]
fn saves_reads_renames_and_deletes_a_group_chat() {
    let folder = Setup::new("groups-chat-file");
    let chats = folder.chats();
    let held = Chat::parse(GREETING);
    chats
        .save(Folder::Group, "second", &held, Overwrite::Checked, now())
        .expect("saved");
    assert_eq!(
        fs::read_to_string(folder.chat_file("second")).expect("the chat"),
        GREETING
    );
    let backups = kept(&folder.data.path(Kind::Backups));
    assert_eq!(backups.len(), 1);
    assert!(backups[0].starts_with("chat_second_"), "{backups:?}");
    assert_eq!(
        chats.read(Folder::Group, "second").expect("read").render(),
        GREETING
    );
    let listed = chats.list(Folder::Group).expect("listed");
    assert_eq!(listed[0].file_id, "second");
    let renamed = chats
        .rename(Folder::Group, "second", "third")
        .expect("renamed");
    assert_eq!(renamed, "third");
    chats.delete(Folder::Group, "third").expect("deleted");
    assert!(matches!(
        chats.read(Folder::Group, "third"),
        Err(ChatError::Missing(_))
    ));
}

fn in_group(label: &str) -> (Setup, Groups, Chats) {
    let folder = Setup::new(label);
    folder.put_group(ID, CREATED);
    folder.put_chat(FIRST_CHAT, GREETING);
    let (groups, chats) = (folder.groups(), folder.chats());
    (folder, groups, chats)
}

fn later() -> Timestamp {
    Timestamp::from_unix_millis(NOW + 60_000)
}

#[test]
fn starts_and_opens_chats_in_the_group() {
    let (_folder, groups, _chats) = in_group("groups-start");
    let started = groups.start_chat(ID, later()).expect("started");
    assert_eq!(started, humanized(later()));
    let group = groups.get(ID).expect("the group");
    assert_eq!(group.chats(), [FIRST_CHAT, started.as_str()]);
    assert_eq!(group.chat_id(), started);

    groups.open_chat(ID, FIRST_CHAT, later()).expect("opened");
    let group = groups.get(ID).expect("the group");
    assert_eq!(group.chat_id(), FIRST_CHAT);
    assert_eq!(
        group.fields().get("date_last_chat"),
        Some(&Value::from(NOW + 60_000))
    );
    assert!(matches!(
        groups.open_chat(ID, "nowhere", later()),
        Err(GroupError::NotInGroup { .. })
    ));
}

#[test]
fn renames_a_chat_of_the_group() {
    let (folder, groups, chats) = in_group("groups-rename");
    let renamed = groups
        .rename_chat(&chats, ID, FIRST_CHAT, "kept/name")
        .expect("renamed");
    assert_eq!(renamed, "keptname");
    let group = groups.get(ID).expect("the group");
    assert_eq!(group.chats(), ["keptname"]);
    assert_eq!(group.chat_id(), "keptname");
    assert!(folder.chat_file("keptname").is_file());
    assert!(!folder.chat_file(FIRST_CHAT).exists());
}

#[test]
fn deletes_chats_of_the_group() {
    let (folder, groups, chats) = in_group("groups-delete-chat");
    let started = groups.start_chat(ID, later()).expect("started");
    groups
        .delete_chat(&chats, ID, &started, later())
        .expect("deleted unsaved");
    let group = groups.get(ID).expect("the group");
    assert_eq!(group.chats(), [FIRST_CHAT]);
    assert_eq!(group.chat_id(), FIRST_CHAT);

    groups
        .delete_chat(&chats, ID, FIRST_CHAT, later())
        .expect("deleted");
    let group = groups.get(ID).expect("the group");
    assert!(group.chats().is_empty());
    assert_eq!(group.chat_id(), humanized(later()));
    assert!(!folder.chat_file(FIRST_CHAT).exists());
}

#[test]
fn converts_a_character_chat_as_sillytavern() {
    let folder = Setup::new("groups-convert");
    let character = Character {
        stem: "Ada #1".to_owned(),
        card: Card {
            name: "Ada Lovelace".to_owned(),
            ..Card::default()
        },
    };
    let solo = folder
        .data
        .file(Kind::Chats, &["Ada #1", "solo.jsonl"])
        .expect("a path");
    fs::create_dir_all(solo.parent().expect("a folder")).expect("the chats folder");
    fs::write(&solo, SOLO).expect("the solo chat");
    let (groups, chats) = (folder.groups(), folder.chats());

    let group = groups
        .convert(&chats, &character, "solo", now())
        .expect("converted");
    let chat = humanized(now());
    assert_eq!(group.id(), ID);
    assert_eq!(group.name(), "Group: Ada Lovelace");
    assert_eq!(group.members(), ["Ada #1.png"]);
    assert_eq!(group.chats(), [chat.as_str()]);
    assert_eq!(
        group.fields().get("avatar_url"),
        Some(&Value::from("/thumbnail?type=avatar&file=Ada%20%231.png"))
    );
    assert_eq!(group.fields().get("fav"), Some(&Value::from(false)));
    assert_eq!(
        fs::read_to_string(folder.chat_file(&chat)).expect("the group chat"),
        CONVERTED
    );
    assert_eq!(fs::read_to_string(&solo).expect("the solo chat"), SOLO);
    let speaker = chats.read(Folder::Group, &chat).expect("read");
    assert_eq!(
        speaker.message(0).and_then(|message| message.avatar()),
        Some("Ada #1.png")
    );

    let again = groups
        .convert(&chats, &character, "solo", now())
        .expect("converted");
    assert_eq!(again.name(), "Group: Ada Lovelace (1)");
    assert_eq!(again.id(), "1767603787043");
    let second = again.chats()[0];
    assert_ne!(second, chat);
    assert_eq!(
        fs::read_to_string(folder.chat_file(&chat)).expect("the first chat"),
        CONVERTED
    );
    assert!(folder.chat_file(second).exists());
}
