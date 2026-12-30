use std::fs;

use taverne::format::chat::{Chat, Timestamp};
use taverne::store::chats::{Chats, Folder as ChatFolder, Groups, NewGroup, Overwrite};
use taverne::store::index::{Hit, Owner};

use super::{ADA_CHAT, Folder, age};

#[test]
fn a_scoped_search_finds_what_the_whole_search_finds_there() {
    let folder = Folder::new("index-scoped");
    let second = folder.chat("Ada", "second");
    fs::write(&second, ADA_CHAT.replace("algebraic", "woven")).expect("a chat");
    age(&folder.chat("Ada", "first"), 60);
    age(&second, 30);
    let now = Timestamp::from_unix_millis(1_767_603_787_042);
    let group = Groups::new(folder.data.clone())
        .create(
            NewGroup {
                chats: Some(vec!["tea".to_owned()]),
                ..NewGroup::default()
            },
            now,
        )
        .expect("a group");
    Chats::new(folder.data.clone())
        .save(
            ChatFolder::Group,
            "tea",
            &Chat::parse(ADA_CHAT),
            Overwrite::Forced,
            now,
        )
        .expect("a group chat");
    let index = folder.index();
    let everything = index.search("weaves", 100).expect("a search");
    let ada = Owner::Card("Ada".to_owned());
    let tea = Owner::Group(group.id().to_owned());

    for (owner, chat) in [
        (Some(&ada), None),
        (Some(&ada), Some("first")),
        (Some(&ada), Some("tea")),
        (Some(&tea), None),
        (Some(&tea), Some("tea")),
        (Some(&Owner::Card("Bob".to_owned())), None),
        (None, Some("second")),
    ] {
        let wanted: Vec<Hit> = everything
            .iter()
            .filter(|hit| owner.is_none_or(|owner| &hit.owner == owner))
            .filter(|hit| chat.is_none_or(|chat| hit.chat == chat))
            .cloned()
            .collect();
        let found = index
            .search_in("weaves", owner, chat, 100)
            .expect("a search");
        assert_eq!(found, wanted, "{owner:?} {chat:?}");
        let first = index.search_in("weaves", owner, chat, 1).expect("a search");
        assert_eq!(first, wanted[..wanted.len().min(1)], "{owner:?} {chat:?}");
    }
    assert_eq!(
        index
            .search_in("weaves", Some(&ada), None, 100)
            .expect("a search")
            .len(),
        4
    );
}
