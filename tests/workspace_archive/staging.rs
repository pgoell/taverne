use std::fs;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use taverne::store::data_dir::archive::{ArchiveError, Limits, import_zip, import_zip_with_limits};
use taverne::store::data_dir::{DataDir, DataDirError, Kind};
use tower::ServiceExt;

use super::{Events, Folder, build_zip};

const LIVE: &[u8] = b"{\"user_name\":\"User\"}\n{\"mes\":\"years of writing\"}";
const CHAT: &str = "default-user/chats/Ada/First.jsonl";

fn with_live_chat(label: &str) -> Folder {
    let folder = Folder::new(label);
    folder.write(Kind::Chats, &["Ada", "First.jsonl"], LIVE);
    folder
}

fn live_chat(data: &DataDir) -> Vec<u8> {
    fs::read(data.file(Kind::Chats, &["Ada", "First.jsonl"]).unwrap()).unwrap()
}

fn assert_untouched(folder: &Folder) {
    assert_eq!(live_chat(&folder.data()), LIVE);
    let held: Vec<_> = fs::read_dir(folder.data().user())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(held, ["chats"], "nothing else may be left behind");
}

#[test]
fn a_late_oversized_entry_leaves_the_live_chat_as_it_was() {
    let folder = with_live_chat("late-oversized");
    let zip = build_zip(&[(CHAT, b"replaced"), ("worlds/Big.json", &[b'a'; 4096])]);

    let err = import_zip_with_limits(
        &folder.data(),
        &zip,
        Limits {
            max_file_bytes: 1024,
            ..Limits::default()
        },
    )
    .expect_err("the oversized entry is refused");

    assert!(matches!(err, ArchiveError::FileTooLarge { limit: 1024 }));
    assert_untouched(&folder);
}

#[test]
fn a_late_corrupt_entry_leaves_the_live_chat_as_it_was() {
    let folder = with_live_chat("late-corrupt");
    let book = b"{\"entries\":{\"0\":{\"content\":\"brass gears\"}}}";
    let mut zip = build_zip(&[(CHAT, b"replaced"), ("worlds/Bad.json", book)]);
    let name = b"worlds/Bad.json";
    let at = zip
        .windows(name.len())
        .position(|window| window == name)
        .expect("the entry's local header");
    zip[at + name.len() + 8] ^= 0xff;

    let err = import_zip(&folder.data(), &zip).expect_err("the corrupt entry is refused");

    assert!(matches!(err, ArchiveError::InvalidArchive), "{err:?}");
    assert_untouched(&folder);
}

#[test]
fn an_entry_past_the_disk_quota_leaves_the_live_chat_as_it_was() {
    let folder = with_live_chat("late-quota");
    let zip = build_zip(&[(CHAT, b"replaced"), ("worlds/Big.json", &[b'a'; 1000])]);

    let data = folder.data().with_max_disk_bytes(1000);
    let err = import_zip(&data, &zip).expect_err("the quota refuses the archive");

    assert!(
        matches!(
            err,
            ArchiveError::Data(DataDirError::QuotaExceeded { limit: 1000 })
        ),
        "{err:?}"
    );
    assert_untouched(&folder);
    let note = data.file(Kind::Worlds, &["Note.json"]).unwrap();
    data.write(&note, &mut [b'a'; 900].as_slice())
        .expect("the staged bytes are free again");
}

#[test]
fn an_import_over_the_same_files_needs_only_the_room_they_grow_by() {
    let folder = Folder::new("same-files");
    folder.write(Kind::Worlds, &["Atlas.json"], &[b'a'; 700]);
    let data = folder.data().with_max_disk_bytes(1000);
    let zip = build_zip(&[("worlds/Atlas.json", &[b'b'; 800])]);

    import_zip(&data, &zip).expect("the import replaces the file it stages");

    let atlas = data.file(Kind::Worlds, &["Atlas.json"]).unwrap();
    assert_eq!(fs::read(atlas).unwrap(), [b'b'; 800]);
}

#[tokio::test]
async fn an_import_that_fails_after_a_live_write_still_announces_resync() {
    let folder = with_live_chat("half-placed");
    let blocked = folder.data().file(Kind::Worlds, &["Atlas.json"]).unwrap();
    fs::create_dir_all(blocked.join("taken")).unwrap();
    let zip = build_zip(&[(CHAT, b"replaced"), ("worlds/Atlas.json", b"{}")]);
    let app = folder.app();
    let mut events = Events::open(app.clone()).await;

    let answer = app
        .oneshot(
            Request::post("/api/workspace/import")
                .header(header::CONTENT_TYPE, "application/zip")
                .body(Body::from(zip))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(live_chat(&folder.data()), b"replaced");
    assert_eq!(events.next_kind("resync").await, json!({"kind": "resync"}));
}

#[test]
fn a_failed_import_cannot_spend_space_a_later_replacement_would_free() {
    let folder = Folder::new("quota-partway");
    folder.write(Kind::Worlds, &["Z.json"], &[b'z'; 900]);
    let data = folder.data().with_max_disk_bytes(1000);
    let worlds = data.path(Kind::Worlds);
    fs::create_dir(worlds.join("B.json")).unwrap();
    let zip = build_zip(&[
        ("worlds/A.json", &[b'a'; 800]),
        ("worlds/B.json", b"{}"),
        ("worlds/Z.json", b"{}"),
    ]);

    assert!(matches!(
        import_zip(&data, &zip),
        Err(ArchiveError::HalfPlaced(_))
    ));

    let chat = data.file(Kind::Chats, &["Ada", "First.jsonl"]).unwrap();
    data.write(&chat, &mut [b'c'; 100].as_slice()).unwrap();
}
