use taverne::extensions::translate::backend::{Backend, TranslateError, Translator};
use taverne::extensions::translate::settings::Settings as Translate;
use taverne::provider::key::Key;
use taverne::store::settings::file::Settings;
use taverne::store::settings::secrets::Secrets;

use crate::fake::Fake;

/// What Google's keyless endpoint answers for "Hello there", cut into the two
/// pieces it cuts a text into.
const GOOGLE_ANSWER: &str =
    r#"[[["Hallo ","Hello ",null,null,null],["dort","there",null,null,null]],null,"en"]"#;

const DEEPL_KEY: &str = "deepl-key-0123456789-secret";

fn google(fake: &Fake) -> Translator {
    Translator::new(Backend::Google { base: fake.base() })
}

fn libre(fake: &Fake, key: Option<&str>) -> Translator {
    Translator::new(Backend::Libre {
        url: fake.url(),
        key: key.map(Key::new),
    })
}

fn deepl(fake: &Fake) -> Translator {
    Translator::new(Backend::DeepL {
        base: format!("{}/v2/translate", fake.base()),
        key: Key::new(DEEPL_KEY),
    })
}

#[tokio::test]
async fn google_sends_the_text_as_a_form_and_joins_the_pieces_it_answers() {
    let fake = Fake::answering(GOOGLE_ANSWER).await;

    let text = google(&fake)
        .translate("Hello there", "de", None)
        .await
        .expect("a translation");

    assert_eq!(text, "Hallo dort");
    let sent = fake.only();
    assert!(sent.heads("post /translate_a/single"), "{}", sent.head);
    assert!(
        sent.heads("content-type: application/x-www-form-urlencoded"),
        "{}",
        sent.head
    );
    assert_eq!(sent.body, "client=gtx&sl=auto&tl=de&dt=t&q=Hello+there");
}

#[tokio::test]
async fn google_sends_the_language_the_text_is_in_when_it_is_known() {
    let fake = Fake::answering(GOOGLE_ANSWER).await;

    let _ = google(&fake).translate("Hello", "de", Some("en")).await;

    assert!(fake.only().body.contains("sl=en"));
}

#[tokio::test]
async fn google_names_portuguese_without_its_country() {
    let fake = Fake::answering(GOOGLE_ANSWER).await;

    let _ = google(&fake).translate("Hello", "pt-BR", None).await;

    assert!(fake.only().body.contains("tl=pt&"));
}

#[tokio::test]
async fn google_percent_encodes_what_a_form_cannot_hold() {
    let fake = Fake::answering(GOOGLE_ANSWER).await;

    let _ = google(&fake).translate("a&b=c ü\n", "de", None).await;

    assert_eq!(
        fake.only().body,
        "client=gtx&sl=auto&tl=de&dt=t&q=a%26b%3Dc+%C3%BC%0A"
    );
}

#[tokio::test]
async fn google_is_sent_a_long_text_in_pieces_and_answers_them_joined() {
    let fake = Fake::answering(r#"[[["piece ","x",null,null,null]],null,"en"]"#).await;
    let long = "a ".repeat(3000);

    let text = google(&fake)
        .translate(&long, "de", None)
        .await
        .expect("a translation");

    assert_eq!(fake.sent().len(), 2, "one request per piece");
    assert_eq!(text, "piece piece ");
}

#[tokio::test]
async fn a_text_of_spaces_is_its_own_translation_and_nothing_is_asked() {
    let fake = Fake::answering(GOOGLE_ANSWER).await;

    let text = google(&fake)
        .translate("   ", "de", None)
        .await
        .expect("a translation");

    assert_eq!(text, "   ");
    assert!(fake.sent().is_empty(), "no request was sent");
}

#[tokio::test]
async fn google_answering_no_translation_is_an_error() {
    let fake = Fake::answering("{}").await;

    let failed = google(&fake)
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    assert!(
        matches!(failed, TranslateError::Unreadable { .. }),
        "{failed:?}"
    );
}

#[tokio::test]
async fn google_turning_the_request_down_carries_its_status_and_body() {
    let fake = Fake::start(429, r#"{"error":"too many requests"}"#).await;

    let failed = google(&fake)
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    match failed {
        TranslateError::Refused {
            service,
            status,
            body,
        } => {
            assert_eq!(service, "Google Translate");
            assert_eq!(status, 429);
            assert!(body.contains("too many requests"), "{body}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn libre_sends_the_text_as_json_and_reads_the_translation_back() {
    let fake = Fake::answering(r#"{"translatedText":"Hallo"}"#).await;

    let text = libre(&fake, Some("libre-secret"))
        .translate("Hello", "de", None)
        .await
        .expect("a translation");

    assert_eq!(text, "Hallo");
    let sent = fake.only();
    assert!(sent.heads("post /translate"), "{}", sent.head);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sent.body).expect("JSON"),
        serde_json::json!({
            "q": "Hello",
            "source": "auto",
            "target": "de",
            "format": "text",
            "api_key": "libre-secret",
        })
    );
}

#[tokio::test]
async fn libre_sends_an_empty_key_to_a_server_that_asks_for_none() {
    let fake = Fake::answering(r#"{"translatedText":"Hallo"}"#).await;

    let _ = libre(&fake, None).translate("Hello", "de", None).await;

    assert!(fake.only().body.contains(r#""api_key":"""#));
}

#[tokio::test]
async fn libre_names_traditional_chinese_zt_as_libretranslate_does() {
    let fake = Fake::answering(r#"{"translatedText":"你好"}"#).await;

    let _ = libre(&fake, None).translate("Hello", "zh-TW", None).await;

    assert!(fake.only().body.contains(r#""target":"zt""#));
}

#[tokio::test]
async fn libre_answering_no_translation_is_an_error() {
    let fake = Fake::answering(r#"{"detail":"nope"}"#).await;

    let failed = libre(&fake, None)
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    assert!(
        matches!(failed, TranslateError::Unreadable { service } if service == "LibreTranslate"),
        "{failed:?}"
    );
}

#[tokio::test]
async fn deepl_signs_the_request_with_its_own_scheme_and_sends_the_text_as_a_list() {
    let fake = Fake::answering(r#"{"translations":[{"text":"Hallo"}]}"#).await;

    let text = deepl(&fake)
        .translate("Hello", "de", None)
        .await
        .expect("a translation");

    assert_eq!(text, "Hallo");
    let sent = fake.only();
    assert!(
        sent.heads(&format!("authorization: DeepL-Auth-Key {DEEPL_KEY}")),
        "{}",
        sent.head
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sent.body).expect("JSON"),
        serde_json::json!({ "text": ["Hello"], "target_lang": "DE" })
    );
}

#[tokio::test]
async fn deepl_names_the_language_the_text_is_in_when_it_is_known() {
    let fake = Fake::answering(r#"{"translations":[{"text":"Hallo"}]}"#).await;

    let _ = deepl(&fake).translate("Hello", "de", Some("en")).await;

    assert!(fake.only().body.contains(r#""source_lang":"EN""#));
}

#[tokio::test]
async fn deepl_has_one_chinese() {
    let fake = Fake::answering(r#"{"translations":[{"text":"你好"}]}"#).await;

    let _ = deepl(&fake).translate("Hello", "zh-CN", None).await;

    assert!(fake.only().body.contains(r#""target_lang":"ZH""#));
}

#[tokio::test]
async fn a_key_never_reaches_the_error_deepl_turns_a_request_down_with() {
    let fake = Fake::start(403, &format!(r#"{{"message":"bad key {DEEPL_KEY}"}}"#)).await;

    let failed = deepl(&fake)
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    let said = failed.to_string();
    assert!(!said.contains(DEEPL_KEY), "{said}");
    assert!(said.contains("<redacted>"), "{said}");
}

#[tokio::test]
async fn a_service_that_cannot_be_reached_is_an_error_of_its_own() {
    let translator = Translator::new(Backend::Libre {
        url: "http://127.0.0.1:1/translate".to_owned(),
        key: None,
    });

    let failed = translator
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    assert!(
        matches!(failed, TranslateError::Unreachable { .. }),
        "{failed:?}"
    );
}

fn backend(provider: &str, secrets: &str) -> Result<Backend, TranslateError> {
    let settings = Settings::parse(&format!(
        r#"{{"extension_settings":{{"translate":{{"provider":"{provider}"}}}}}}"#
    ))
    .expect("settings");
    Backend::of(
        &Translate::read(&settings),
        &Secrets::parse(secrets).expect("secrets"),
    )
}

#[test]
fn google_needs_nothing_to_be_set_up() {
    assert!(matches!(
        backend("google", "{}"),
        Ok(Backend::Google { .. })
    ));
}

#[test]
fn settings_that_name_no_provider_translate_with_google() {
    let settings = Settings::parse("{}").expect("settings");
    assert!(matches!(
        Backend::of(
            &Translate::read(&settings),
            &Secrets::parse("{}").expect("secrets")
        ),
        Ok(Backend::Google { .. })
    ));
}

#[test]
fn libre_without_a_url_says_what_to_set() {
    let failed = backend("libre", "{}").expect_err("no backend");

    assert!(
        matches!(failed, TranslateError::Unconfigured(said) if said.contains("LibreTranslate URL")),
        "{failed:?}"
    );
}

#[test]
fn deepl_without_a_key_says_what_to_set() {
    let failed = backend("deepl", "{}").expect_err("no backend");

    assert!(
        matches!(failed, TranslateError::Unconfigured(said) if said.contains("DeepL key")),
        "{failed:?}"
    );
}

#[test]
fn deepl_reads_its_key_and_endpoint_from_what_sillytavern_keeps() {
    let settings = Settings::parse(
        r#"{"extension_settings":{"translate":{"provider":"deepl","deepl_endpoint":"pro"}}}"#,
    )
    .expect("settings");
    let secrets = Secrets::parse(r#"{"deepl":"key-from-sillytavern"}"#).expect("secrets");

    let found = Backend::of(&Translate::read(&settings), &secrets).expect("a backend");

    match found {
        Backend::DeepL { base, key } => {
            assert_eq!(base, "https://api.deepl.com/v2/translate");
            assert_eq!(
                key,
                taverne::provider::key::Key::new("key-from-sillytavern")
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_provider_taverne_cannot_translate_with_says_so() {
    let failed = backend("yandex", "{}").expect_err("no backend");

    assert!(
        matches!(&failed, TranslateError::NoProvider(name) if name == "yandex"),
        "{failed:?}"
    );
}

#[tokio::test]
async fn a_key_cut_by_the_end_of_the_quoted_body_leaves_no_part_of_itself() {
    let key = "ZQXJ".repeat(10);
    let fake = Fake::start(403, &format!("{}{key}", ".".repeat(380))).await;
    let translator = Translator::new(Backend::DeepL {
        base: fake.base(),
        key: Key::new(key.as_str()),
    });

    let failed = translator
        .translate("Hello", "de", None)
        .await
        .expect_err("no translation");

    match failed {
        TranslateError::Refused { body, .. } => {
            assert!(!body.contains(['Z', 'Q', 'X', 'J']), "{body}");
            assert!(body.chars().count() <= 400, "{body}");
        }
        other => panic!("{other:?}"),
    }
}
