use std::fs;

use serde_json::json;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::card::Card;
use taverne::format::chat::{Chat, Timestamp};
use taverne::store::characters::{Characters, Chats as DeleteChats};
use taverne::store::chats::{Chats, Folder as ChatFolder, Groups, NewGroup, Overwrite, Revision};
use taverne::store::data_dir::Kind;
use taverne::store::data_dir::changes::Changes;
use taverne::store::pictures::{Album, Pictures};
use taverne::store::presets::folder::Folder as PresetFolder;
use taverne::store::settings::file::{Settings, SettingsError};
use taverne::store::settings::secrets::Secrets;
use taverne::store::worlds::Worlds;

use super::{Events, Folder, LINES};

#[tokio::test]
async fn without_watch_emits_character_and_chat_mutations() {
    let folder = Folder::new("no-watch-chars");
    let shared = Shared::new(folder.data(), "http://127.0.0.1:1/api/v1").without_watch();
    let app = router(shared.clone(), Hosts::default());
    let mut events = Events::open(app.clone(), None).await;
    assert!(!shared.changes().is_watching());

    let data = shared.data().clone();
    let direct = Changes::without_watch(data.clone());
    let _direct_feed = direct.subscribe(None);
    assert!(!direct.is_watching());

    fs::create_dir_all(data.path(Kind::Worlds)).unwrap();
    fs::write(data.path(Kind::Worlds).join("Ghost.json"), "{}").unwrap();

    let now = Timestamp::from_unix_millis(1_767_603_787_042);
    let characters = Characters::new(data);
    let made = characters
        .create(
            &Card {
                name: "Ada".to_owned(),
                ..Card::default()
            },
            None,
        )
        .unwrap();
    let (first_id, card_event) = events.next().await;
    assert_eq!(card_event, json!({"kind": "character", "card": "Ada"}));
    assert!(first_id.is_some());

    let chat = Chat::parse(LINES);
    let rev = Revision::of(chat.render().as_bytes()).to_string();
    shared
        .chats()
        .save("Ada", "First", &chat, Overwrite::Forced, now)
        .unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "chat", "card": "Ada", "chat": "First", "revision": rev})
    );

    shared.chats().rename("Ada", "First", "Second").unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "chat", "card": "Ada", "chat": "First", "revision": null})
    );
    assert_eq!(
        events.next().await.1,
        json!({"kind": "chat", "card": "Ada", "chat": "Second", "revision": rev})
    );

    let renamed = characters.rename(&made.stem, "Ada2").unwrap();
    events
        .every(&[
            json!({"kind": "character", "card": "Ada2"}),
            json!({"kind": "character", "card": "Ada"}),
        ])
        .await;

    shared
        .chats()
        .delete(renamed.stem.as_str(), "Second")
        .unwrap();
    assert_eq!(
        events.next_of("chat").await.1,
        json!({"kind": "chat", "card": "Ada2", "chat": "Second", "revision": null})
    );

    characters
        .delete(&renamed.stem, DeleteChats::Delete)
        .unwrap();
    assert_eq!(
        events.next_of("character").await.1,
        json!({"kind": "character", "card": "Ada2"})
    );

    let mut replayed = Events::open(app, first_id.as_deref()).await;
    assert_eq!(replayed.next().await.1["kind"], "chat");
}

#[tokio::test]
async fn without_watch_emits_settings_worlds_presets_and_groups() {
    let folder = Folder::new("no-watch-stores");
    let shared = Shared::new(folder.data(), "http://127.0.0.1:1/api/v1").without_watch();
    let mut events = Events::open(router(shared.clone(), Hosts::default()), None).await;
    let data = shared.data().clone();
    let now = Timestamp::from_unix_millis(1_767_603_787_042);

    Settings::change::<_, SettingsError>(&data, |settings| {
        settings.set(&["active_character"], json!("Ada"));
        Ok(())
    })
    .unwrap();
    assert_eq!(events.next().await.1, json!({"kind": "settings"}));

    let mut secrets = Secrets::read(&data).unwrap();
    secrets.add("api_key_openrouter", "sk-test", "default");
    secrets.save(&data).unwrap();
    assert_eq!(events.next().await.1, json!({"kind": "settings"}));

    Worlds::new(&data)
        .save("Atlas", &json!({"entries": {}}))
        .unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "world", "world": "Atlas"})
    );
    Worlds::new(&data).rename("Atlas", "Globe").unwrap();
    events
        .every(&[
            json!({"kind": "world", "world": "Atlas"}),
            json!({"kind": "world", "world": "Globe"}),
        ])
        .await;
    Worlds::new(&data).delete("Globe").unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "world", "world": "Globe"})
    );

    let presets = PresetFolder::new(&data, Kind::OpenAiSettings);
    presets.save("Warm", &serde_json::Map::new()).unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "preset", "preset": "Warm"})
    );
    presets.rename("Warm", "Cool").unwrap();
    events
        .every(&[
            json!({"kind": "preset", "preset": "Cool"}),
            json!({"kind": "preset", "preset": "Warm"}),
        ])
        .await;
    presets.delete("Cool").unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "preset", "preset": "Cool"})
    );

    let qr = PresetFolder::new(&data, Kind::QuickReplies);
    qr.save("Default", &serde_json::Map::new()).unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "quick_reply_set", "set": "Default"})
    );
    qr.delete("Default").unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "quick_reply_set", "set": "Default"})
    );

    let groups = Groups::new(data.clone());
    let group = groups
        .create(
            NewGroup {
                name: Some("Crew".to_owned()),
                chats: Some(vec!["g1".to_owned()]),
                ..NewGroup::default()
            },
            now,
        )
        .unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "group", "group": group.id()})
    );
    let chat = Chat::parse(LINES);
    let rev = Revision::of(chat.render().as_bytes()).to_string();
    Chats::new(data)
        .save(ChatFolder::Group, "g1", &chat, Overwrite::Forced, now)
        .unwrap();
    assert_eq!(
        events.next().await.1,
        json!({"kind": "chat", "card": null, "chat": "g1", "revision": rev})
    );
    groups.delete(group.id()).unwrap();
    events
        .every(&[
            json!({"kind": "chat", "card": null, "chat": "g1", "revision": null}),
            json!({"kind": "group", "group": group.id()}),
        ])
        .await;
}

#[tokio::test]
async fn without_watch_emits_persona_and_background_mutations() {
    let folder = Folder::new("no-watch-albums");
    let shared = Shared::new(folder.data(), "http://127.0.0.1:1/api/v1").without_watch();
    let mut events = Events::open(router(shared.clone(), Hosts::default()), None).await;
    let pictures = Pictures::new(shared.data().clone());

    for (album, kind, from, to) in [
        (Album::Personas, "persona", "me.png", "me2.png"),
        (Album::Backgrounds, "background", "sky.png", "sea.png"),
    ] {
        pictures.write(album, from, b"png").unwrap();
        assert_eq!(events.next().await.1, json!({"kind": kind}));
        pictures.rename(album, from, to).unwrap();
        assert_eq!(events.next().await.1, json!({"kind": kind}));
        pictures.delete(album, to).unwrap();
        assert_eq!(events.next().await.1, json!({"kind": kind}));
    }
}
