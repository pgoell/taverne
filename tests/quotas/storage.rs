use std::fs;
use std::io::{self, Read};
use std::path::Path;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse;
use taverne::api::app::router;
use taverne::api::error::Error as ApiError;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::data_dir::{DataDir, DataDirError, Kind};
use taverne::store::index::IndexError;
use taverne::store::index::discover::{Action, AiTagRecord, DiscoverStore, NewEvent};
use taverne::store::index::vectors::{Item, Vectors};

use crate::{Scratch, send_json};

#[test]
fn disk_quota_enforces_limit_replacement_delta_and_cleans_temp_files() {
    let scratch = Scratch::new("disk-quota");
    let data = scratch.data().with_max_disk_bytes(1024);

    let first = data.file(Kind::UserFiles, &["a.txt"]).unwrap();
    let payload_a = vec![b'a'; 600];
    data.write(&first, &mut payload_a.as_slice()).unwrap();

    let second = data.file(Kind::UserFiles, &["b.txt"]).unwrap();
    let payload_b = vec![b'b'; 500];
    let err = data.write(&second, &mut payload_b.as_slice()).unwrap_err();
    assert!(
        matches!(err, DataDirError::QuotaExceeded { limit: 1024 }),
        "{err:?}"
    );
    assert!(!second.exists());

    let bigger_a = vec![b'x'; 900];
    data.write(&first, &mut bigger_a.as_slice()).unwrap();
    assert_eq!(fs::read(&first).unwrap().len(), 900);

    let too_big_a = vec![b'z'; 1025];
    let err = data.write(&first, &mut too_big_a.as_slice()).unwrap_err();
    assert!(matches!(err, DataDirError::QuotaExceeded { limit: 1024 }));
    assert_eq!(fs::read(&first).unwrap(), bigger_a);

    let mut infinite = io::repeat(b'q');
    let err = data.write(&second, &mut infinite).unwrap_err();
    assert!(matches!(err, DataDirError::QuotaExceeded { limit: 1024 }));
    assert!(!second.exists());

    let dir_entries: Vec<_> = fs::read_dir(data.path(Kind::UserFiles))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(dir_entries, vec!["a.txt".to_owned()]);

    let private = data.secrets();
    let err = data
        .write_private(&private, &mut vec![b's'; 200].as_slice())
        .unwrap_err();
    assert!(matches!(err, DataDirError::QuotaExceeded { limit: 1024 }));
    assert!(!private.exists());
}

#[test]
fn disk_quota_counts_internal_taverne_directory() {
    let scratch = Scratch::new("disk-internal");
    let internal = scratch.root.join("_taverne");
    fs::create_dir_all(&internal).unwrap();
    fs::write(internal.join("index.sqlite"), vec![0u8; 800]).unwrap();

    let data = scratch.data().with_max_disk_bytes(1000);
    let path = data.file(Kind::UserFiles, &["note.txt"]).unwrap();
    let err = data
        .write(&path, &mut vec![b'a'; 250].as_slice())
        .unwrap_err();
    assert!(matches!(err, DataDirError::QuotaExceeded { limit: 1000 }));

    data.write(&path, &mut vec![b'a'; 200].as_slice()).unwrap();
    assert_eq!(fs::read(&path).unwrap().len(), 200);
}

#[test]
fn disk_quota_keeps_count_of_removals_and_of_deletions_behind_its_back() {
    let scratch = Scratch::new("disk-kept");
    let data = scratch.data().with_max_disk_bytes(1000);
    let first = data.file(Kind::UserFiles, &["first.txt"]).unwrap();
    let second = data.file(Kind::UserFiles, &["second.txt"]).unwrap();
    let third = data.file(Kind::UserFiles, &["third.txt"]).unwrap();

    data.write(&first, &mut vec![b'a'; 600].as_slice()).unwrap();
    data.remove_file(&first).unwrap();
    data.write_cache(&second, &mut vec![b'b'; 600].as_slice())
        .unwrap();
    let err = data
        .write(&third, &mut vec![b'c'; 600].as_slice())
        .unwrap_err();
    assert!(matches!(err, DataDirError::QuotaExceeded { limit: 1000 }));

    fs::remove_file(&second).unwrap();
    data.write(&third, &mut vec![b'c'; 600].as_slice()).unwrap();
    assert_eq!(fs::read(&third).unwrap().len(), 600);
}

#[tokio::test]
async fn disk_quota_maps_to_413_quota_exceeded_over_http() {
    let scratch = Scratch::new("disk-http");
    let data = scratch.data().with_max_disk_bytes(64);
    let shared = Shared::new(data, "http://127.0.0.1:1/api/v1");
    let app = router(shared, Hosts::default());

    let request = Request::builder()
        .method("POST")
        .uri("/api/user/files?name=big.txt")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(vec![b'a'; 128]))
        .unwrap();
    let (status, body) = send_json(app, request).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body["error"]["code"], "quota_exceeded");
}

#[test]
fn vector_cap_rolls_back_overflow_without_corrupting_existing_rows() {
    let scratch = Scratch::new("vectors-cap");
    let data = scratch.data().with_max_vectors(3);
    let vectors = Vectors::new(&data);

    let batch_one = vec![
        (
            Item {
                hash: 1,
                index: 0,
                text: "alpha".to_owned(),
            },
            vec![1.0, 0.0],
        ),
        (
            Item {
                hash: 2,
                index: 0,
                text: "beta".to_owned(),
            },
            vec![0.0, 1.0],
        ),
    ];
    vectors.insert("model-a", "col-1", &batch_one).unwrap();

    let batch_overflow = vec![
        (
            Item {
                hash: 3,
                index: 0,
                text: "gamma".to_owned(),
            },
            vec![0.5, 0.5],
        ),
        (
            Item {
                hash: 4,
                index: 0,
                text: "delta".to_owned(),
            },
            vec![0.5, 0.5],
        ),
    ];
    let err = vectors
        .insert("model-a", "col-1", &batch_overflow)
        .unwrap_err();
    assert!(
        matches!(err, IndexError::VectorLimitExceeded { limit: 3 }),
        "{err:?}"
    );

    let existing = vectors.hashes("model-a", "col-1").unwrap();
    assert_eq!(existing.len(), 2);
    assert!(existing.contains(&1));
    assert!(existing.contains(&2));

    vectors
        .insert("model-a", "col-1", &batch_overflow[..1])
        .unwrap();
    assert_eq!(vectors.hashes("model-a", "col-1").unwrap().len(), 3);

    let response = ApiError::from(err).into_response();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(response.status().is_client_error());
}

const CAP: u64 = 1024 * 1024;

fn bytes_under(folder: &Path) -> u64 {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            if entry.path().is_dir() {
                bytes_under(&entry.path())
            } else {
                entry.metadata().unwrap().len()
            }
        })
        .sum()
}

/// Repeats `write` until the quota refuses it, then checks the folder kept
/// under the cap and a chat can still grow.
fn fills_up_and_leaves_room_for_a_chat(
    scratch: &Scratch,
    data: &DataDir,
    mut write: impl FnMut(i64) -> Result<(), IndexError>,
) {
    let chat = data.file(Kind::Chats, &["Ada", "First.jsonl"]).unwrap();
    data.write(&chat, &mut vec![b'a'; 1000].as_slice()).unwrap();

    let err = (0..2000)
        .find_map(|turn| write(turn).err())
        .expect("the quota refuses a write in the end");

    assert!(
        matches!(
            err,
            IndexError::Data(DataDirError::QuotaExceeded { limit: CAP })
        ),
        "{err:?}"
    );
    let held = bytes_under(&scratch.root);
    assert!(held <= CAP, "{held} bytes are held");
    let response = ApiError::from(err).into_response();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let longer = vec![b'b'; 20_000];
    data.write(&chat, &mut longer.as_slice())
        .expect("a chat still saves");
    assert_eq!(fs::read(&chat).unwrap(), longer);
}

#[test]
fn vectors_stop_at_the_disk_quota_and_chats_still_save() {
    let scratch = Scratch::new("vectors-disk");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let vectors = Vectors::new(&data);
    let batch = |turn: i64| {
        let item = Item {
            hash: turn,
            index: 0,
            text: "chunk".repeat(100),
        };
        vec![(item, vec![0.5; 1536])]
    };

    fills_up_and_leaves_room_for_a_chat(&scratch, &data, |turn| {
        vectors.insert("model", "col", &batch(turn))
    });

    let kept = vectors.hashes("model", "col").unwrap();
    assert!(kept.len() > 20, "{} items were kept", kept.len());
    vectors.purge("col").expect("a full store can be emptied");
    vectors
        .insert("model", "col", &batch(1))
        .expect("the room it gave back is used again");
}

#[test]
fn one_batch_past_the_disk_quota_is_rolled_back_whole() {
    let scratch = Scratch::new("vectors-batch");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let vectors = Vectors::new(&data);
    let batch: Vec<_> = (0..1000)
        .map(|hash| {
            let item = Item {
                hash,
                index: 0,
                text: "chunk".to_owned(),
            };
            (item, vec![0.5; 1536])
        })
        .collect();

    let err = vectors.insert("model", "col", &batch).unwrap_err();

    assert!(
        matches!(
            err,
            IndexError::Data(DataDirError::QuotaExceeded { limit: CAP })
        ),
        "{err:?}"
    );
    let held = bytes_under(&scratch.root);
    assert!(held <= CAP, "{held} bytes are held");
    assert!(vectors.hashes("model", "col").unwrap().is_empty());
}

#[test]
fn discover_tags_stop_at_the_disk_quota_and_chats_still_save() {
    let scratch = Scratch::new("discover-tags-disk");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let discover = DiscoverStore::new(&data);

    fills_up_and_leaves_room_for_a_chat(&scratch, &data, |turn| {
        discover.upsert_ai_tags(&[AiTagRecord {
            stem: format!("card-{turn}"),
            profile_hash: turn,
            model: "model".to_owned(),
            tags: vec!["tag".to_owned()],
            summary: "hook".repeat(1000),
            updated_at_ms: turn,
        }])
    });

    assert!(discover.all_ai_tags().unwrap().len() > 20);
}

#[test]
fn discover_events_stop_at_the_disk_quota_and_chats_still_save() {
    let scratch = Scratch::new("discover-events-disk");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let discover = DiscoverStore::new(&data);

    fills_up_and_leaves_room_for_a_chat(&scratch, &data, |turn| {
        discover
            .record_event(&NewEvent {
                stem: "card".repeat(500),
                action: Action::Pass,
                session_id: "session".to_owned(),
                dwell_ms: None,
                scrolled: false,
                ts_ms: turn,
            })
            .map(drop)
    });

    assert!(discover.active_events().unwrap().len() > 20);
}

#[test]
fn opening_a_store_cannot_spend_the_chat_reserve_on_its_schema() {
    for limit in [1024, 40_000] {
        let scratch = Scratch::new("schema");
        let data = scratch.data().with_max_disk_bytes(limit);
        for error in [
            Vectors::new(&data).hashes("model", "col").unwrap_err(),
            DiscoverStore::new(&data).active_events().unwrap_err(),
        ] {
            assert!(
                matches!(error, IndexError::Data(DataDirError::QuotaExceeded { .. })),
                "{error:?}"
            );
        }
        assert!(bytes_under(&scratch.root) <= limit - limit / 10);
        let chat = data.file(Kind::Chats, &["Ada", "First.jsonl"]).unwrap();
        data.write(&chat, &mut [b'c'; 100].as_slice()).unwrap();
    }
}

#[test]
fn a_reader_pinning_an_oversized_wal_prevents_even_an_in_place_write() {
    let scratch = Scratch::new("pinned-wal");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let discover = DiscoverStore::new(&data);
    discover.set_meta("name", "old").unwrap();
    let reader = rusqlite::Connection::open(data.discover()).unwrap();
    reader.execute_batch("BEGIN; SELECT * FROM meta;").unwrap();
    let writer = rusqlite::Connection::open(data.discover()).unwrap();
    writer
        .execute("INSERT INTO meta VALUES ('large', zeroblob(950000))", [])
        .unwrap();
    assert!(bytes_under(&scratch.root) > CAP - CAP / 10);

    let error = discover.set_meta("name", "new").unwrap_err();

    assert!(
        matches!(
            error,
            IndexError::Data(DataDirError::QuotaExceeded { limit: CAP })
        ),
        "{error:?}"
    );
    let name: String = writer
        .query_row("SELECT value FROM meta WHERE key = 'name'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(name, "old");
}

/// Fills the stores' share of the quota to `left` bytes while `reader` holds
/// a read of the store open.
fn pinned_with_room(
    scratch: &Scratch,
    data: &DataDir,
    discover: &DiscoverStore,
    left: u64,
) -> rusqlite::Connection {
    discover.set_meta("name", "old").unwrap();
    let reader = rusqlite::Connection::open(data.discover()).unwrap();
    reader.execute_batch("BEGIN; SELECT * FROM meta;").unwrap();
    let file = data.file(Kind::UserFiles, &["fill"]).unwrap();
    let room = CAP - CAP / 10 - bytes_under(&scratch.root) - left;
    data.write(&file, &mut io::repeat(0).take(room)).unwrap();
    reader
}

#[test]
fn a_write_refused_for_wal_growth_leaves_no_row() {
    for left in [0, 6000] {
        let scratch = Scratch::new(&format!("refused-wal-{left}"));
        let data = scratch.data().with_max_disk_bytes(CAP);
        let discover = DiscoverStore::new(&data);
        let reader = pinned_with_room(&scratch, &data, &discover, left);

        let error = discover.set_meta("new", "value").unwrap_err();

        assert!(
            matches!(
                error,
                IndexError::Data(DataDirError::QuotaExceeded { limit: CAP })
            ),
            "{error:?}"
        );
        reader.execute_batch("ROLLBACK").unwrap();
        assert_eq!(discover.get_meta("new").unwrap(), None);
        discover
            .set_meta("name", "new")
            .expect("the store is written in place once the reader is gone");
    }
}

#[test]
fn a_write_whose_log_fits_beside_a_reader_is_kept() {
    let scratch = Scratch::new("fitting-wal");
    let data = scratch.data().with_max_disk_bytes(CAP);
    let discover = DiscoverStore::new(&data);
    let _reader = pinned_with_room(&scratch, &data, &discover, 100_000);

    discover.set_meta("new", "value").unwrap();

    assert_eq!(discover.get_meta("new").unwrap().as_deref(), Some("value"));
    assert!(bytes_under(&scratch.root) <= CAP - CAP / 10);
}
