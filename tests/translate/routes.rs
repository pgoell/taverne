use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::data::{Folder, ask, calling, get, sending};
use crate::fake::Fake;

const CARD: &str = "Ada";
const CHAT: &str = "chat";

const STORED: &str = concat!(
    r#"{"user_name":"Bo","character_name":"Ada","chat_metadata":{}}"#,
    "\n",
    r#"{"name":"Ada","is_user":false,"send_date":1795902600000,"mes":"Hello there","extra":{"api":"openrouter","reasoning":"I greet them"}}"#,
    "\n",
    r#"{"name":"Bo","is_user":true,"send_date":1795902600000,"mes":"Hi"}"#,
);

const HALLO: &str = r#"{"translatedText":"Hallo dort"}"#;

/// A data folder whose settings translate with the stand-in LibreTranslate
/// server, which is how a test reaches a backend without a test-only setting:
/// the URL is the `libre_url` secret SillyTavern itself keeps.
fn with_libre(label: &str, fake: &Fake, auto: &str) -> Folder {
    let folder = Folder::new(label);
    folder.settings(&format!(
        r#"{{"provider":"libre","target_language":"de","auto_mode":"{auto}"}}"#
    ));
    folder.secrets(&format!(r#"{{"libre_url":"{}"}}"#, fake.url()));
    folder
}

fn translation(card: &str, chat: &str, index: usize) -> String {
    format!("/api/characters/{card}/chats/{chat}/messages/{index}/translation")
}

#[tokio::test]
async fn the_settings_answer_sillytaverns_defaults_for_a_folder_with_none() {
    let folder = Folder::new("defaults");

    let (status, body) = ask(folder.app(), get("/api/translate/settings")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "target_language": "en",
            "internal_language": "en",
            "provider": "google",
            "auto_mode": "none",
            "deepl_endpoint": "free",
        })
    );
}

#[tokio::test]
async fn a_change_keeps_the_settings_it_does_not_name_and_the_keys_taverne_does_not_know() {
    let folder = Folder::new("kept");
    folder.settings(r#"{"provider":"deepl","auto_mode":"both","x-sillytavern":{"kept":[1,2]}}"#);

    let (status, body) = ask(
        folder.app(),
        sending(
            "PUT",
            "/api/translate/settings",
            json!({ "target_language": "fr" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["target_language"], "fr");
    assert_eq!(body["provider"], "deepl", "a setting it did not name");
    assert_eq!(body["auto_mode"], "both");
    let held: Value = serde_json::from_str(
        &std::fs::read_to_string(folder.data().settings()).expect("settings.json"),
    )
    .expect("settings.json is JSON");
    assert_eq!(
        held["extension_settings"]["translate"]["x-sillytavern"],
        json!({ "kept": [1, 2] }),
        "a key taverne does not know stays in the file"
    );
}

#[tokio::test]
async fn a_change_naming_a_setting_taverne_does_not_know_is_refused() {
    let folder = Folder::new("unknown");

    let (status, body) = ask(
        folder.app(),
        sending(
            "PUT",
            "/api/translate/settings",
            json!({ "target_langauge": "fr" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
}

#[tokio::test]
async fn a_key_is_kept_where_sillytavern_keeps_it_and_answers_masked() {
    let folder = Folder::new("keys");

    let (status, body) = ask(
        folder.app(),
        sending(
            "PUT",
            "/api/translate/keys/deepl",
            json!({ "value": "deepl-key-0123456789" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["deepl"], "*******789");
    assert_eq!(body["libre"], Value::Null);
    let held = folder.read_secrets();
    assert_eq!(held["deepl"][0]["value"], "deepl-key-0123456789");
    assert_eq!(held["deepl"][0]["active"], true);
    assert_eq!(held["deepl"][0]["label"], "taverne");
}

#[tokio::test]
async fn the_libretranslate_url_is_no_secret_and_answers_whole() {
    let folder = Folder::new("url");

    let (_, body) = ask(
        folder.app(),
        sending(
            "PUT",
            "/api/translate/keys/libre_url",
            json!({ "value": "http://192.168.1.9:5000/translate" }),
        ),
    )
    .await;

    assert_eq!(body["libre_url"], "http://192.168.1.9:5000/translate");
}

#[tokio::test]
async fn a_key_that_is_cleared_is_gone_from_the_answer() {
    let folder = Folder::new("cleared");
    folder.secrets(r#"{"deepl":"deepl-key-0123456789"}"#);

    let (status, body) = ask(folder.app(), calling("DELETE", "/api/translate/keys/deepl")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["deepl"], Value::Null);
}

#[tokio::test]
async fn a_secret_translation_does_not_keep_is_not_there() {
    let folder = Folder::new("nosecret");

    let (status, body) = ask(
        folder.app(),
        sending("PUT", "/api/translate/keys/openai", json!({ "value": "x" })),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[tokio::test]
async fn an_empty_key_is_refused() {
    let folder = Folder::new("emptykey");

    let (status, _) = ask(
        folder.app(),
        sending("PUT", "/api/translate/keys/deepl", json!({ "value": "  " })),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_text_is_translated_into_the_target_language_the_settings_name() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("text", &fake, "none");

    let (status, body) = ask(
        folder.app(),
        sending("POST", "/api/translate", json!({ "text": "Hello there" })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "text": "Hallo dort" }));
    assert!(fake.only().body.contains(r#""target":"de""#));
}

#[tokio::test]
async fn a_text_may_name_the_language_to_translate_it_into() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("textto", &fake, "none");

    let (status, _) = ask(
        folder.app(),
        sending(
            "POST",
            "/api/translate",
            json!({ "text": "Hello", "to": "fr", "from": "en" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let sent = fake.only().body;
    assert!(sent.contains(r#""target":"fr""#), "{sent}");
    assert!(sent.contains(r#""source":"en""#), "{sent}");
}

#[tokio::test]
async fn a_provider_whose_key_is_not_set_says_what_to_set() {
    let folder = Folder::new("nokey");
    folder.settings(r#"{"provider":"deepl"}"#);

    let (status, body) = ask(
        folder.app(),
        sending("POST", "/api/translate", json!({ "text": "Hello" })),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .expect("a message")
            .contains("DeepL key"),
        "{body}"
    );
}

#[tokio::test]
async fn a_translated_message_holds_its_translation_where_sillytavern_reads_it() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("message", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["translated"], true);
    assert!(body["revision"].as_str().expect("a revision") != revision);
    let message = folder.message(CARD, CHAT, 0);
    assert_eq!(message["extra"]["display_text"], "Hallo dort");
    assert_eq!(message["extra"]["reasoning_display_text"], "Hallo dort");
    assert_eq!(message["mes"], "Hello there", "the message keeps its text");
    assert_eq!(
        message["extra"]["api"], "openrouter",
        "the other extra keys stay"
    );
    assert_eq!(fake.sent().len(), 2, "the text and its reasoning");
}

#[tokio::test]
async fn a_message_with_no_reasoning_gets_no_reasoning_translation() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("noreasoning", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, _) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 1),
            json!({ "revision": revision }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let message = folder.message(CARD, CHAT, 1);
    assert_eq!(message["extra"]["display_text"], "Hallo dort");
    assert!(message["extra"]["reasoning_display_text"].is_null());
    assert_eq!(fake.sent().len(), 1);
}

#[tokio::test]
async fn a_message_whose_reasoning_is_gone_loses_the_translation_of_it() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("stale-reasoning", &fake, "none");
    let stored = concat!(
        r#"{"user_name":"Bo","character_name":"Ada","chat_metadata":{}}"#,
        "\n",
        r#"{"name":"Ada","is_user":false,"send_date":1795902600000,"mes":"Hello there","extra":{"reasoning":"","reasoning_display_text":"Ich grusse sie"}}"#,
    );
    let revision = folder.chat(CARD, CHAT, stored);

    let (status, _) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let message = folder.message(CARD, CHAT, 0);
    assert_eq!(message["extra"]["display_text"], "Hallo dort");
    assert!(
        message["extra"]["reasoning_display_text"].is_null(),
        "a translation of reasoning the message no longer holds goes: {message}"
    );
}

#[tokio::test]
async fn editing_a_translated_message_drops_the_translation_that_no_longer_fits() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("edited", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);
    let (_, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision }),
        ),
    )
    .await;
    let revision = body["revision"].as_str().expect("a revision").to_owned();

    let (status, body) = ask(
        folder.app(),
        sending(
            "PUT",
            &format!("/api/characters/{CARD}/chats/{CHAT}/messages/0"),
            json!({ "revision": revision, "text": "Good evening" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let message = folder.message(CARD, CHAT, 0);
    assert_eq!(message["mes"], "Good evening");
    assert!(
        message["extra"]["display_text"].is_null(),
        "the stale translation goes with the text it translated: {message}"
    );
    assert_eq!(
        message["extra"]["api"], "openrouter",
        "the other extra keys stay"
    );
}

#[tokio::test]
async fn a_translation_that_is_cleared_leaves_the_message_as_it_was() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("clear", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);
    let app = folder.app();
    let (_, body) = ask(
        app,
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision }),
        ),
    )
    .await;
    let revision = body["revision"].as_str().expect("a revision");

    let (status, body) = ask(
        folder.app(),
        calling(
            "DELETE",
            &format!("{}?revision={revision}", translation(CARD, CHAT, 0)),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["translated"], false);
    let message = folder.message(CARD, CHAT, 0);
    assert!(message["extra"]["display_text"].is_null());
    assert!(message["extra"]["reasoning_display_text"].is_null());
    assert_eq!(
        message["extra"]["api"], "openrouter",
        "the other extra keys stay"
    );
}

#[tokio::test]
async fn a_reply_is_translated_on_its_own_when_auto_mode_asks_for_responses() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("auto", &fake, "responses");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision, "auto": true }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["translated"], true);
    assert_eq!(
        folder.message(CARD, CHAT, 0)["extra"]["display_text"],
        "Hallo dort"
    );
}

#[tokio::test]
async fn nothing_is_translated_on_its_own_while_auto_mode_is_off() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("autooff", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision, "auto": true }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["translated"], false);
    assert_eq!(body["revision"], revision, "the chat was not written");
    assert!(fake.sent().is_empty(), "nothing was asked of the service");
    assert_eq!(folder.read_chat(CARD, CHAT), STORED);
}

#[tokio::test]
async fn auto_mode_off_answers_quietly_when_translation_is_not_set_up() {
    let folder = Folder::new("autounset");
    folder.settings(r#"{"provider":"deepl","target_language":"de","auto_mode":"none"}"#);
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision, "auto": true }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["translated"], false);
    assert_eq!(folder.read_chat(CARD, CHAT), STORED);
}

#[tokio::test]
async fn what_the_user_sent_is_not_translated_by_the_reply_mode() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("autouser", &fake, "responses");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (_, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 1),
            json!({ "revision": revision, "auto": true }),
        ),
    )
    .await;

    assert_eq!(body["translated"], false);
    assert!(fake.sent().is_empty());
}

#[tokio::test]
async fn a_message_that_already_holds_a_translation_is_not_translated_again() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("autoagain", &fake, "responses");
    let stored = STORED.replace(r#""api":"openrouter""#, r#""display_text":"Hallo""#);
    let revision = folder.chat(CARD, CHAT, &stored);

    let (_, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": revision, "auto": true }),
        ),
    )
    .await;

    assert_eq!(body["translated"], true, "it holds one already");
    assert!(fake.sent().is_empty(), "nothing was asked again");
    assert_eq!(folder.read_chat(CARD, CHAT), stored);
}

#[tokio::test]
async fn a_translation_made_against_an_older_revision_is_refused() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("stale", &fake, "none");
    folder.chat(CARD, CHAT, STORED);

    let (status, body) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 0),
            json!({ "revision": "whatever-was-read-before" }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "conflict");
}

#[tokio::test]
async fn translating_a_message_that_is_not_there_finds_nothing() {
    let fake = Fake::answering(HALLO).await;
    let folder = with_libre("nomessage", &fake, "none");
    let revision = folder.chat(CARD, CHAT, STORED);

    let (status, _) = ask(
        folder.app(),
        sending(
            "POST",
            &translation(CARD, CHAT, 9),
            json!({ "revision": revision }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}
