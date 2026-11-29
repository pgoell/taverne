use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use taverne::format::card::{self, Card};
use taverne::store::characters::sites::Sites;
use tokio::net::TcpListener;

use super::picture;
use crate::{Fixture, ask};

/// What the sites answered, recorded in the shapes their APIs answer with,
/// keyed by the path asked for.
fn recorded() -> Vec<(&'static str, Response)> {
    let chub = json!({"node": {
        "name": "Test Card",
        "topics": ["fantasy", "elf"],
        "max_res_url": "https://avatars.charhub.io/avatars/kate/test-card/chara_card_v2.png",
        "definition": {
            "name": "Lyra",
            "personality": "An elf archer.",
            "tavern_personality": "calm",
            "scenario": "A forest.",
            "first_message": "Quiet.",
            "example_dialogs": "<START>",
            "description": "Made for tests.",
            "system_prompt": "",
            "post_history_instructions": "",
            "alternate_greetings": ["Hush."],
            "embedded_lorebook": null,
            "extensions": {"chub": {"id": 1}},
        },
    }});
    let pygmalion = json!({"character": {
        "spec": "chara_card_v2",
        "data": {"name": "Pip", "description": "A sprite.", "avatar": "https://assets.pygmalion.chat/pip.png"},
    }});
    let janny = json!({"status": "ok", "downloadUrl": "https://image.jannyai.com/bots/jan.png"});
    vec![
        ("/api/characters/kate/test-card", json_answer(&chub)),
        (
            "/avatars/kate/test-card/chara_card_v2.png",
            png(&picture(4, 4, [9, 9, 9])),
        ),
        (
            "/api/export/character/0e1d2c3b-4a59-6877-8695-a4b3c2d1e0f9/v2",
            json_answer(&pygmalion),
        ),
        ("/pip.png", png(&picture(4, 4, [1, 1, 1]))),
        ("/api/v1/download", json_answer(&janny)),
        ("/bots/jan.png", png(&card_png("Jan"))),
        ("/wp-json/pngapi/v1/image/ann/rook", png(&card_png("Rook"))),
        (
            "/api/v1/download/png-v3/7adb0ed8d818",
            png(&card_png("Risa")),
        ),
        ("/user/repo/main/gale.png", png(&card_png("Gale"))),
        (
            "/user/repo/main/plain.png",
            moved("http://raw.githubusercontent.com/user/repo/main/gale.png"),
        ),
        (
            "/user/repo/main/away.png",
            moved("https://example.com/gale.png"),
        ),
    ]
}

fn card_png(name: &str) -> Vec<u8> {
    let raw = json!({"spec": "chara_card_v2", "data": {"name": name}});
    card::write(&picture(4, 4, [5, 5, 5]), &Card::from_value(&raw)).expect("a PNG card")
}

fn json_answer(body: &Value) -> Response {
    ([("content-type", "application/json")], body.to_string()).into_response()
}

fn moved(to: &str) -> Response {
    (StatusCode::FOUND, [("location", to.to_owned())]).into_response()
}

fn png(bytes: &[u8]) -> Response {
    ([("content-type", "image/png")], bytes.to_vec()).into_response()
}

type Asked = Arc<Mutex<Vec<String>>>;

async fn answer(State(asked): State<Asked>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    asked.lock().expect("the log").push(path.clone());
    recorded()
        .into_iter()
        .find(|(known, _)| *known == path)
        .map_or_else(|| StatusCode::NOT_FOUND.into_response(), |(_, found)| found)
}

/// A server that answers for every card site with the recorded responses,
/// and the paths it was asked for.
async fn sites() -> (Sites, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let origin = format!("http://{}", listener.local_addr().expect("an address"));
    let asked = Asked::default();
    let app = Router::new()
        .fallback(answer)
        .with_state(Arc::clone(&asked));
    tokio::spawn(async move { axum::serve(listener, app).await });
    (Sites::served_by(&origin).expect("an origin"), asked)
}

async fn import_url(fixture: &Fixture, sites: Sites, url: &str) -> (StatusCode, Value) {
    ask(
        fixture.app_fetching(sites),
        "POST",
        "/api/characters/import-url",
        Some(json!({"url": url})),
    )
    .await
}

#[tokio::test]
async fn imports_from_every_site_sillytavern_supports() {
    let fixture = Fixture::new("import-url");
    for (url, stem) in [
        ("https://chub.ai/characters/kate/test-card", "Lyra"),
        (
            "https://pygmalion.chat/character/0e1d2c3b-4a59-6877-8695-a4b3c2d1e0f9",
            "Pip",
        ),
        (
            "https://janitorai.com/characters/1a2b3c4d-5e6f-7a8b-9c0d-1e2f3a4b5c6d_character-jan",
            "Jan",
        ),
        (
            "https://aicharactercards.com/charactercards/ann/rook/",
            "Rook",
        ),
        ("https://realm.risuai.net/character/7adb0ed8d818", "Risa"),
        (
            "https://raw.githubusercontent.com/user/repo/main/gale.png",
            "Gale",
        ),
    ] {
        let (served, _) = sites().await;

        let (status, shown) = import_url(&fixture, served, url).await;

        assert_eq!(status, StatusCode::CREATED, "{url}: {shown}");
        assert_eq!(shown["stem"], stem, "{url}");
    }
}

#[tokio::test]
async fn a_chub_import_builds_the_card_sillytavern_builds() {
    let fixture = Fixture::new("import-chub");
    let (served, asked) = sites().await;

    let (_, shown) = import_url(&fixture, served, "https://www.chub.ai/kate/test-card").await;

    let data = &shown["card"]["data"];
    assert_eq!(data["description"], "An elf archer.");
    assert_eq!(data["personality"], "calm");
    assert_eq!(data["creator_notes"], "Made for tests.");
    assert_eq!(data["creator"], "kate");
    assert_eq!(data["tags"], json!(["fantasy", "elf"]));
    assert_eq!(data["alternate_greetings"], json!(["Hush."]));
    assert_eq!(data["extensions"]["chub"], json!({"id": 1}));
    assert_eq!(
        *asked.lock().expect("the log"),
        [
            "/api/characters/kate/test-card",
            "/avatars/kate/test-card/chara_card_v2.png"
        ]
    );
}

#[tokio::test]
async fn refuses_a_host_outside_the_allowlist_without_asking_it() {
    let fixture = Fixture::new("import-url-refused");
    for url in [
        "https://example.com/card.png",
        "https://chub.ai.example.com/kate/test-card",
        "http://raw.githubusercontent.com/user/repo/main/gale.png",
        "file:///etc/passwd",
    ] {
        let (served, asked) = sites().await;

        let (status, answer) = import_url(&fixture, served, url).await;

        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {answer}");
        assert!(
            asked.lock().expect("the log").is_empty(),
            "{url} was fetched"
        );
    }
}

#[tokio::test]
async fn stops_at_a_redirect_to_plain_http_or_another_host() {
    let fixture = Fixture::new("import-url-redirect");
    for file in ["plain", "away"] {
        let (served, asked) = sites().await;
        let url = format!("https://raw.githubusercontent.com/user/repo/main/{file}.png");

        let (status, answer) = import_url(&fixture, served, &url).await;

        assert_eq!(status, StatusCode::BAD_GATEWAY, "{file}: {answer}");
        let message = answer["error"]["message"].as_str().expect("a reason");
        assert!(
            message.contains("answered 302"),
            "{file}: the redirect was followed: {message}"
        );
        assert_eq!(
            *asked.lock().expect("the log"),
            [format!("/user/repo/main/{file}.png")]
        );
    }
}

#[tokio::test]
async fn a_site_that_fails_answers_bad_gateway() {
    let fixture = Fixture::new("import-url-failed");
    let (served, _) = sites().await;

    let (status, answer) = import_url(&fixture, served, "https://chub.ai/kate/missing").await;

    assert_eq!(status, StatusCode::BAD_GATEWAY, "{answer}");
    assert_eq!(answer["error"]["code"], "upstream");
}
