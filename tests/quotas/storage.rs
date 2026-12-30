use std::fs;
use std::io;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse;
use taverne::api::app::router;
use taverne::api::error::Error as ApiError;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::store::data_dir::{DataDirError, Kind};
use taverne::store::index::IndexError;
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
