use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use taverne::format::chat::{Chat, Timestamp};
use taverne::store::chats::{At, ChatError, Chats, Fork, Groups, NewGroup, Revision};
use taverne::store::data_dir::{DataDir, Kind};

const CARD: &str = "Ada";
const CHAT: &str = "Morning";
const NOW: Timestamp = Timestamp::from_unix_millis(1_767_603_787_042);

/// A chat whose second message has two swipes, as SillyTavern writes it.
const SWIPED: &str = concat!(
    r#"{"user_name":"User","character_name":"Ada","create_date":"2026-01-05@09h03m07s042ms","chat_metadata":{"integrity":"8f14e45f","note":"kept"}}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:03:07.042Z","mes":"Hi.","extra":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"is_system":false,"send_date":"2026-01-05T09:04:00.000Z","mes":"First.","extra":{"api":"a"},"swipe_id":0,"swipes":["First.","Second."],"swipe_info":[{"send_date":"2026-01-05T09:04:00.000Z","extra":{"api":"a"}},{"send_date":"2026-01-05T09:05:00.000Z","extra":{"api":"b"}}]}"#,
    "\n",
    r#"{"name":"User","is_user":true,"is_system":false,"send_date":"2026-01-05T09:06:00.000Z","mes":"Later.","extra":{}}"#,
);

/// A data folder of its own holding [`SWIPED`] as [`CARD`]'s chat [`CHAT`],
/// removed when it drops.
struct Fixture {
    root: PathBuf,
    data: DataDir,
}

impl Fixture {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-fork-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch folder");
        let data = DataDir::open(&root).expect("the data folder opens");
        let folder = data.file(Kind::Chats, &[CARD]).expect("a chats folder");
        fs::create_dir_all(&folder).expect("the chats folder is made");
        fs::write(folder.join(format!("{CHAT}.jsonl")), SWIPED).expect("the chat");
        Self { root, data }
    }

    fn chats(&self) -> Chats {
        Chats::new(self.data.clone())
    }

    fn read(&self, chat: &str) -> Chat {
        self.chats().read(CARD, chat).expect("the chat reads")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn revision() -> Revision {
    Revision::of(SWIPED.as_bytes())
}

fn at<'a>(seen: &'a Revision, message: usize) -> At<'a> {
    At {
        chat: CHAT,
        seen,
        message,
    }
}

fn metadata(chat: &Chat) -> Value {
    Value::Object(chat.header().unwrap().metadata().unwrap().clone())
}

fn extra(chat: &Chat, index: usize) -> Value {
    Value::Object(chat.message(index).unwrap().extra().unwrap().clone())
}

#[test]
fn a_branch_copies_up_to_the_message_and_both_files_link() {
    let fixture = Fixture::new("branch");
    let seen = revision();
    let forked = fixture
        .chats()
        .fork(CARD, at(&seen, 1), Fork::Branch { swipe: None }, NOW)
        .unwrap();
    assert_eq!(forked.name, "Morning - Branch #1");

    let branch = fixture.read(&forked.name);
    assert_eq!(branch.len(), 2);
    let header = Value::Object(branch.header().unwrap().fields().clone());
    assert_eq!(header["user_name"], "unused");
    assert_eq!(header["character_name"], "unused");
    let kept = metadata(&branch);
    assert_eq!(kept["main_chat"], CHAT);
    assert_eq!(kept["note"], "kept");
    assert_ne!(kept["integrity"], "8f14e45f");
    assert_eq!(branch.message(1).unwrap().text(), "First.");

    let parent = fixture.read(CHAT);
    assert_eq!(parent.len(), 3);
    assert_eq!(
        extra(&parent, 1),
        json!({"api": "a", "branches": [forked.name]})
    );
    assert_eq!(
        Revision::of(
            fixture
                .chats()
                .read(CARD, CHAT)
                .unwrap()
                .render()
                .as_bytes()
        ),
        forked.parent
    );
}

#[test]
fn a_branch_of_a_branch_counts_on_from_the_same_name() {
    let fixture = Fixture::new("numbering");
    let seen = revision();
    let chats = fixture.chats();
    let first = chats
        .fork(CARD, at(&seen, 2), Fork::Branch { swipe: None }, NOW)
        .unwrap();
    let second = chats
        .fork(
            CARD,
            At {
                chat: CHAT,
                seen: &first.parent,
                message: 0,
            },
            Fork::Branch { swipe: None },
            NOW,
        )
        .unwrap();
    let opened = chats.open(CARD, &first.name).unwrap();
    let third = chats
        .fork(
            CARD,
            At {
                chat: &first.name,
                seen: &opened.revision,
                message: 0,
            },
            Fork::Branch { swipe: None },
            NOW,
        )
        .unwrap();
    assert_eq!(second.name, "Morning - Branch #2");
    assert_eq!(third.name, "Morning - Branch #3");
    assert_eq!(
        metadata(&fixture.read(&third.name))["main_chat"],
        first.name
    );
    assert_eq!(
        extra(&fixture.read(CHAT), 0)["branches"],
        json!([second.name])
    );
}

#[test]
fn a_branch_can_show_another_swipe() {
    let fixture = Fixture::new("swipe");
    let seen = revision();
    let forked = fixture
        .chats()
        .fork(CARD, at(&seen, 1), Fork::Branch { swipe: Some(1) }, NOW)
        .unwrap();
    let branch = fixture.read(&forked.name);
    let last = branch.message(1).unwrap();
    assert_eq!(last.text(), "Second.");
    assert_eq!(last.shown_swipe(), Some(1));
    assert_eq!(extra(&branch, 1), json!({"api": "b"}));
    assert_eq!(fixture.read(CHAT).message(1).unwrap().text(), "First.");
}

#[test]
fn a_checkpoint_is_named_and_replaces_the_older_link() {
    let fixture = Fixture::new("checkpoint");
    let chats = fixture.chats();
    let seen = revision();
    let named = chats
        .fork(
            CARD,
            at(&seen, 2),
            Fork::Checkpoint {
                name: Some("Before the storm"),
            },
            NOW,
        )
        .unwrap();
    assert_eq!(named.name, "Before the storm");
    let checkpoint = fixture.read(&named.name);
    assert_eq!(checkpoint.len(), 3);
    assert_eq!(metadata(&checkpoint)["main_chat"], CHAT);
    assert_eq!(extra(&fixture.read(CHAT), 2)["bookmark_link"], named.name);

    let numbered = chats
        .fork(
            CARD,
            At {
                chat: CHAT,
                seen: &named.parent,
                message: 2,
            },
            Fork::Checkpoint { name: None },
            NOW,
        )
        .unwrap();
    assert_eq!(numbered.name, "Morning - Checkpoint #1");
    let parent = fixture.read(CHAT);
    assert_eq!(extra(&parent, 2)["bookmark_link"], numbered.name);
    assert_eq!(
        extra(&fixture.read(&numbered.name), 2)["bookmark_link"],
        named.name,
        "the copy keeps the link the message had when it was made"
    );
}

#[test]
fn a_fork_refuses_a_stale_revision_a_missing_message_and_a_taken_name() {
    let fixture = Fixture::new("refused");
    let chats = fixture.chats();
    let seen = revision();
    let stale = Revision::new("0");
    let refused = |at, fork| chats.fork(CARD, at, fork, NOW).unwrap_err();
    assert!(matches!(
        refused(at(&stale, 0), Fork::Branch { swipe: None }),
        ChatError::Stale(_)
    ));
    assert!(matches!(
        refused(at(&seen, 3), Fork::Branch { swipe: None }),
        ChatError::NoMessage(3)
    ));
    assert!(matches!(
        refused(at(&seen, 0), Fork::Branch { swipe: Some(0) }),
        ChatError::NoSwipe(0)
    ));
    assert!(matches!(
        refused(at(&seen, 0), Fork::Checkpoint { name: Some(CHAT) }),
        ChatError::Taken(_)
    ));
    assert_eq!(fixture.read(CHAT).render(), SWIPED);
}

#[test]
fn a_group_fork_joins_the_group() {
    let fixture = Fixture::new("group");
    let chats = fixture.chats();
    let groups = Groups::new(fixture.data.clone());
    let group = groups
        .create(
            NewGroup {
                chat_id: Some(CHAT.to_owned()),
                chats: Some(vec![CHAT.to_owned()]),
                ..NewGroup::default()
            },
            NOW,
        )
        .unwrap();
    let path = fixture
        .data
        .file(Kind::GroupChats, &[&format!("{CHAT}.jsonl")]);
    let path = path.unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, SWIPED).unwrap();

    let seen = revision();
    let forked = groups
        .fork_chat(
            &chats,
            group.id(),
            at(&seen, 1),
            Fork::Branch { swipe: None },
            NOW,
        )
        .unwrap();
    let kept = groups.get(group.id()).unwrap();
    assert_eq!(kept.chats(), vec![CHAT, forked.name.as_str()]);
    assert_eq!(kept.chat_id(), CHAT);
    let parent = chats
        .read(taverne::store::chats::Folder::Group, CHAT)
        .unwrap();
    assert_eq!(extra(&parent, 1)["branches"], json!([forked.name]));
}
