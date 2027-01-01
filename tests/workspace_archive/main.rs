mod staging;

use std::fs;
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, BodyDataStream};
use axum::http::{Request, StatusCode, header};
use futures_util::StreamExt;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::api::state::Shared;
use taverne::format::card::Card;
use taverne::format::chat;
use taverne::store::characters::Characters;
use taverne::store::data_dir::archive::{
    ArchiveError, ImportReport, Limits, export_zip, export_zip_with_limits, import_zip,
    import_zip_with_limits,
};
use taverne::store::data_dir::check::check;
use taverne::store::data_dir::{DataDir, Kind};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const WAIT: Duration = Duration::from_secs(10);

struct Folder {
    root: PathBuf,
}

impl Folder {
    fn new(label: &str) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let turn = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "taverne-workspace-{}-{label}-{turn}",
            std::process::id()
        ));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("a scratch data folder");
        Self { root }
    }

    fn data(&self) -> DataDir {
        DataDir::open(&self.root).expect("the data folder opens")
    }

    fn app(&self) -> Router {
        router(
            Shared::new(self.data(), "http://127.0.0.1:1/api/v1"),
            Hosts::default(),
        )
    }

    fn write(&self, kind: Kind, names: &[&str], bytes: &[u8]) {
        let path = self.data().file(kind, names).expect("a valid path");
        self.data()
            .write(&path, &mut Cursor::new(bytes))
            .expect("the file is written");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, data) in entries {
        writer.start_file(name, options).expect("start zip entry");
        writer.write_all(data).expect("write zip entry");
    }
    writer.finish().expect("finish zip").into_inner()
}

fn build_zip_with_symlink(
    entries: &[(&str, &[u8])],
    link_name: &str,
    link_target: &str,
) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, data) in entries {
        writer.start_file(name, options).expect("start zip entry");
        writer.write_all(data).expect("write zip entry");
    }
    writer
        .add_symlink(link_name, link_target, SimpleFileOptions::default())
        .expect("add symlink entry");
    writer.finish().expect("finish zip").into_inner()
}

fn zip_entry_names(bytes: &[u8]) -> Vec<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("valid zip");
    let mut names = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).expect("entry");
        names.push(file.name().expect("utf8 name").into_owned());
    }
    names
}

fn seed_full_workspace(folder: &Folder) {
    let data = folder.data();
    let card = Card {
        name: "Ada".to_owned(),
        description: "A careful engineer.".to_owned(),
        first_mes: "Hello from the workshop.".to_owned(),
        ..Card::default()
    };
    Characters::new(data.clone())
        .create(&card, None)
        .expect("card created");

    let chat = chat::render(&[
        json!({"user_name": "User", "character_name": "Ada", "chat_metadata": {"integrity": "abc"}}),
        json!({"name": "Ada", "is_user": false, "mes": "Hello from the workshop."}),
    ]);
    folder.write(Kind::Chats, &["Ada", "Ada - 2026.jsonl"], chat.as_bytes());
    folder.write(
        Kind::Worlds,
        &["Atlas.json"],
        br#"{"entries":{"0":{"uid":0,"key":["workshop"],"content":"Brass gears."}}}"#,
    );
    folder.write(
        Kind::OpenAiSettings,
        &["Default.json"],
        br#"{"temperature":0.8,"openai_max_context":8192}"#,
    );
    folder.write(
        Kind::QuickReplies,
        &["Default.json"],
        br#"{"version":2,"name":"Default","qrList":[]}"#,
    );

    data.write(
        &data.settings(),
        &mut Cursor::new(br#"{"username":"User","power_user":{}}"#),
    )
    .expect("settings written");
    data.write(&data.stats(), &mut Cursor::new(br#"{"Ada.png":{}}"#))
        .expect("stats written");
    data.write_private(
        &data.secrets(),
        &mut Cursor::new(br#"{"api_key_openrouter":"sk-secret-never-export"}"#),
    )
    .expect("secrets written");

    let taverne_dir = data.index().parent().expect("taverne dir").to_path_buf();
    fs::create_dir_all(&taverne_dir).expect("create _taverne");
    fs::write(data.index(), b"sqlite-cache-bytes").expect("write fake index");
    fs::write(data.user().join(".DS_Store"), b"mac-junk").expect("write .DS_Store");
    fs::write(data.user().join("scratch.tmp"), b"temp-junk").expect("write .tmp");

    #[cfg(unix)]
    {
        let outside = folder.root.join("outside.txt");
        fs::write(&outside, b"do not leak").expect("write outside");
        std::os::unix::fs::symlink(&outside, data.user().join("link.txt")).expect("create symlink");
    }
}

struct Events {
    body: BodyDataStream,
    held: String,
}

impl Events {
    async fn open(app: Router) -> Self {
        let answer = app
            .oneshot(Request::get("/api/events").body(Body::empty()).unwrap())
            .await
            .expect("events response");
        assert_eq!(answer.status(), StatusCode::OK);
        Self {
            body: answer.into_body().into_data_stream(),
            held: String::new(),
        }
    }

    async fn next_kind(&mut self, kind: &str) -> Value {
        tokio::time::timeout(WAIT, async {
            loop {
                if let Some(end) = self.held.find("\n\n") {
                    let block: String = self.held.drain(..end + 2).collect();
                    for line in block.lines() {
                        if let Some(found) = line.strip_prefix("data: ") {
                            let parsed: Value = serde_json::from_str(found).expect("json event");
                            if parsed["kind"] == kind {
                                return parsed;
                            }
                        }
                    }
                    continue;
                }
                let chunk = self.body.next().await.expect("sse chunk");
                self.held
                    .push_str(std::str::from_utf8(&chunk.expect("bytes")).expect("utf8"));
            }
        })
        .await
        .expect("event arrived in time")
    }
}

fn assert_exported_entries(names: &[String]) {
    assert!(names.iter().all(|name| name.starts_with("default-user/")));
    assert!(names.iter().all(|name| !name.contains('\\')));
    for expected in [
        "default-user/settings.json",
        "default-user/stats.json",
        "default-user/characters/Ada.png",
        "default-user/chats/Ada/Ada - 2026.jsonl",
        "default-user/worlds/Atlas.json",
        "default-user/OpenAI Settings/Default.json",
        "default-user/QuickReplies/Default.json",
    ] {
        assert!(
            names.iter().any(|name| name == expected),
            "missing exported entry {expected}: {names:?}"
        );
    }
    for forbidden in ["secrets.json", "_taverne", ".DS_Store", ".tmp", "link.txt"] {
        assert!(
            !names.iter().any(|name| name.contains(forbidden)),
            "{forbidden} must never be exported: {names:?}"
        );
    }
}

fn assert_imported_workspace(dst: &DataDir) {
    assert_eq!(
        Characters::new(dst.clone())
            .read("Ada")
            .expect("Ada imported")
            .card
            .description,
        "A careful engineer."
    );
    for (kind, parts) in [
        (Kind::Chats, &["Ada", "Ada - 2026.jsonl"][..]),
        (Kind::Worlds, &["Atlas.json"][..]),
        (Kind::OpenAiSettings, &["Default.json"][..]),
    ] {
        assert!(dst.file(kind, parts).unwrap().is_file());
    }
    assert!(dst.settings().is_file());
    assert!(dst.stats().is_file());
    assert!(!dst.secrets().exists());
    let checked = check(dst);
    assert!(
        !checked.failed(),
        "taverne check failed:\n{}",
        checked.render(true)
    );
}

#[test]
fn round_trip_export_excludes_sensitive_files_and_passes_check() {
    let source = Folder::new("roundtrip-src");
    seed_full_workspace(&source);

    let archive = export_zip(&source.data()).expect("export succeeds");
    let names = zip_entry_names(&archive);
    assert_exported_entries(&names);

    let target = Folder::new("roundtrip-dst");
    let report = import_zip(&target.data(), &archive).expect("import succeeds");
    assert_eq!(report.imported, names.len());
    assert_eq!(report.skipped, 0);
    assert!(report.bytes > 0);
    assert_imported_workspace(&target.data());
}

#[test]
fn imports_both_default_user_and_root_level_layouts() {
    let target = Folder::new("layouts");
    let zip = build_zip(&[
        ("settings.json", br#"{"username":"RootUser"}"#),
        ("worlds/RootBook.json", br#"{"entries":{}}"#),
        (
            "default-user/OpenAI Settings/PresetA.json",
            br#"{"temperature":0.7}"#,
        ),
    ]);

    let report = import_zip(&target.data(), &zip).expect("import succeeds");
    assert_eq!(report.imported, 3);
    assert_eq!(report.skipped, 0);

    let settings = fs::read_to_string(target.data().settings()).expect("settings exist");
    assert!(settings.contains("RootUser"));
    assert!(
        target
            .data()
            .file(Kind::Worlds, &["RootBook.json"])
            .unwrap()
            .is_file()
    );
    assert!(
        target
            .data()
            .file(Kind::OpenAiSettings, &["PresetA.json"])
            .unwrap()
            .is_file()
    );
}

#[test]
fn rejects_zip_slip_and_writes_nothing() {
    for bad_path in [
        "../escape.txt",
        "default-user/../../escape.txt",
        "/etc/passwd",
        r"\Windows\win.ini",
        r"C:\evil.txt",
        "characters/bad\0name.png",
    ] {
        let target = Folder::new("zipslip");
        let zip = build_zip(&[("settings.json", br#"{"ok":true}"#), (bad_path, b"pwned")]);

        let err = import_zip(&target.data(), &zip).expect_err("traversal must fail");
        assert!(
            matches!(err, ArchiveError::UnsafePath),
            "expected UnsafePath for {bad_path:?}, got {err:?}"
        );
        assert!(!target.root.join("escape.txt").exists());
        assert!(!target.data().settings().exists());
    }
}

#[test]
fn skips_secrets_macosx_dotfiles_taverne_unknown_and_symlinks() {
    let target = Folder::new("hostile-skips");
    let data = target.data();
    data.write_private(&data.secrets(), &mut Cursor::new(br#"{"kept":"original"}"#))
        .expect("seed existing secrets");

    let zip = build_zip_with_symlink(
        &[
            ("default-user/settings.json", br#"{"ok":true}"#),
            ("default-user/secrets.json", br#"{"pwned":true}"#),
            ("secrets.json", br#"{"pwned":true}"#),
            ("__MACOSX/default-user/._settings.json", b"fork"),
            ("default-user/.DS_Store", b"junk"),
            ("_taverne/index.sqlite", b"evil-db"),
            ("default-user/_taverne/index.sqlite", b"evil-db"),
            ("default-user/unrecognized/payload.sh", b"echo no"),
        ],
        "default-user/characters/symlink.png",
        "/etc/passwd",
    );

    let report = import_zip(&data, &zip).expect("valid entry imports while unsafe entries skip");
    assert_eq!(report.imported, 1);
    assert_eq!(report.skipped, 8);
    assert_eq!(
        fs::read_to_string(data.secrets()).expect("existing secrets preserved"),
        r#"{"kept":"original"}"#
    );
    assert!(!data.index().exists());
    assert!(
        !data
            .file(Kind::Characters, &["symlink.png"])
            .unwrap()
            .exists()
    );
    assert!(!data.user().join("unrecognized").exists());
}

#[test]
fn rejects_decompression_bombs_and_entry_limit_overruns() {
    let target = Folder::new("bomb");
    let payload = vec![0u8; 64 * 1024];
    let single_file_bomb = build_zip(&[("worlds/Big.json", &payload)]);

    let err = import_zip_with_limits(
        &target.data(),
        &single_file_bomb,
        Limits {
            max_entries: 100,
            max_file_bytes: 1024,
            max_total_bytes: 1024 * 1024,
        },
    )
    .expect_err("oversized file must be rejected");
    assert!(matches!(err, ArchiveError::FileTooLarge { limit: 1024 }));
    assert!(
        !target
            .data()
            .file(Kind::Worlds, &["Big.json"])
            .unwrap()
            .exists()
    );

    let total_bomb = build_zip(&[
        ("worlds/One.json", &[0u8; 1024]),
        ("worlds/Two.json", &[0u8; 1024]),
        ("worlds/Three.json", &[0u8; 1024]),
    ]);
    let err = import_zip_with_limits(
        &target.data(),
        &total_bomb,
        Limits {
            max_entries: 100,
            max_file_bytes: 2048,
            max_total_bytes: 2500,
        },
    )
    .expect_err("oversized total archive must be rejected");
    assert!(matches!(err, ArchiveError::ArchiveTooLarge { limit: 2500 }));

    let err = import_zip_with_limits(
        &target.data(),
        &total_bomb,
        Limits {
            max_entries: 2,
            max_file_bytes: 2048,
            max_total_bytes: 10_000,
        },
    )
    .expect_err("too many entries must be rejected");
    assert!(matches!(err, ArchiveError::TooManyEntries { limit: 2 }));
}

#[test]
fn export_enforces_limits_and_handles_empty_workspace() {
    let empty = Folder::new("empty-export");
    let zip = export_zip(&empty.data()).expect("empty workspace exports cleanly");
    assert!(zip_entry_names(&zip).is_empty());

    let big = Folder::new("big-export");
    big.write(Kind::Worlds, &["Huge.json"], &[b'a'; 2048]);
    let err = export_zip_with_limits(
        &big.data(),
        Limits {
            max_entries: 100,
            max_file_bytes: 1024,
            max_total_bytes: 4096,
        },
    )
    .expect_err("export file limit enforced");
    assert!(matches!(err, ArchiveError::FileTooLarge { limit: 1024 }));
}

#[tokio::test]
async fn http_export_import_round_trip_and_resync_event() {
    let source = Folder::new("http-src");
    seed_full_workspace(&source);

    let export_res = source
        .app()
        .oneshot(
            Request::get("/api/workspace/export")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("export answer");
    assert_eq!(export_res.status(), StatusCode::OK);
    assert_eq!(
        export_res.headers()[header::CONTENT_TYPE],
        "application/zip"
    );
    assert_eq!(
        export_res.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"taverne-workspace.zip\""
    );
    assert_eq!(export_res.headers()[header::CACHE_CONTROL], "no-store");
    let exported = export_res
        .into_body()
        .collect()
        .await
        .expect("zip bytes")
        .to_bytes();

    let target = Folder::new("http-dst");
    let app = target.app();
    let mut events = Events::open(app.clone()).await;

    let cross_site = app
        .clone()
        .oneshot(
            Request::post("/api/workspace/import")
                .header(header::CONTENT_TYPE, "application/zip")
                .header("sec-fetch-site", "cross-site")
                .body(Body::from(exported.clone()))
                .unwrap(),
        )
        .await
        .expect("cross-site response");
    assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);

    let bad_zip = app
        .clone()
        .oneshot(
            Request::post("/api/workspace/import")
                .header(header::CONTENT_TYPE, "application/zip")
                .body(Body::from("not a zip archive"))
                .unwrap(),
        )
        .await
        .expect("bad zip response");
    assert_eq!(bad_zip.status(), StatusCode::BAD_REQUEST);

    let import_res = app
        .oneshot(
            Request::post("/api/workspace/import")
                .header(header::CONTENT_TYPE, "application/zip")
                .body(Body::from(exported))
                .unwrap(),
        )
        .await
        .expect("import answer");
    assert_eq!(import_res.status(), StatusCode::OK);
    let body = import_res
        .into_body()
        .collect()
        .await
        .expect("json bytes")
        .to_bytes();
    let report: Value = serde_json::from_slice(&body).expect("import report json");
    let expected = ImportReport {
        imported: 7,
        skipped: 0,
        bytes: report["bytes"].as_u64().expect("bytes count"),
    };
    assert_eq!(report["imported"], json!(expected.imported));
    assert_eq!(report["skipped"], json!(expected.skipped));
    assert!(expected.bytes > 0);

    let resync = events.next_kind("resync").await;
    assert_eq!(resync, json!({"kind": "resync"}));

    let checked = check(&target.data());
    assert!(
        !checked.failed(),
        "taverne check failed:\n{}",
        checked.render(true)
    );
}
