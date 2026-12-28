use std::time::Duration;

use axum::http::StatusCode;
use http_body_util::BodyExt;
use serde_json::json;
use taverne::provider::chat::connect::Api;
use taverne::store::data_dir::Kind;
use tower::ServiceExt;

use crate::chats::reply::fake::{Answer, Fake, data, events};
use crate::chats::reply::{posted, streamed};
use crate::chats::{BEA, bea, route, start};
use crate::{Fixture, get, put, write_json};

#[tokio::test]
async fn reads_and_switches_the_provider_replies_come_from() {
    let fixture = Fixture::new("connection-switch");
    let app = fixture.app();

    let (status, shown) = get(app.clone(), "/api/connection").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["provider"], "openrouter");
    let offered: Vec<&str> = shown["providers"]
        .as_array()
        .expect("providers")
        .iter()
        .map(|offered| offered["id"].as_str().expect("an id"))
        .collect();
    assert!(offered.contains(&"claude") && offered.contains(&"makersuite"));

    let (status, shown) = put(
        app.clone(),
        "/api/connection",
        json!({"provider": "makersuite", "model": "gemini-2.5-pro"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["provider"], "makersuite");
    assert_eq!(shown["model"], "gemini-2.5-pro");
    let settings = fixture.settings();
    assert_eq!(
        settings["oai_settings"]["chat_completion_source"],
        "makersuite"
    );
    assert_eq!(settings["oai_settings"]["google_model"], "gemini-2.5-pro");

    let (status, _) = put(app.clone(), "/api/connection", json!({"provider": "novel"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_model_shown_is_the_one_a_reply_would_ask_for() {
    let fixture = Fixture::new("connection-model-in-force");
    let app = fixture.app();

    let (status, shown) = put(
        app.clone(),
        "/api/connection",
        json!({"provider": "openrouter", "model": "OR_Website"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        shown["model"].is_null(),
        "SillyTavern's placeholder is no model: {shown}"
    );
    assert_eq!(
        fixture.settings()["oai_settings"]["openrouter_model"],
        "OR_Website",
        "the folder keeps what SillyTavern wrote"
    );

    let (status, shown) = put(
        app.clone(),
        "/api/connection",
        json!({"provider": "claude"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        shown["model"], "claude-sonnet-5",
        "the selected preset names the model when the settings keep none"
    );
    assert!(
        fixture.settings()["oai_settings"]["claude_model"].is_null(),
        "reading the preset writes nothing"
    );
}

#[tokio::test]
async fn a_reply_goes_straight_to_claude_with_its_own_key() {
    let fixture = Fixture::new("connection-claude-reply");
    bea(&fixture);
    let (chat, revision) = start(&fixture, BEA, json!({})).await;
    let pieces = vec![
        data(
            &json!({"type": "message_start", "message": {"usage": {"input_tokens": 20, "cache_read_input_tokens": 100}}}),
        ),
        data(
            &json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "Hello from Claude."}}),
        ),
        data(
            &json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 5}}),
        ),
    ];
    let fake = Fake::start(vec![Answer::Stream {
        pieces,
        pause: Duration::from_millis(2),
    }])
    .await;
    let app = fixture.app_sending(Api::Claude, &fake.base);
    let (status, _) = put(
        app.clone(),
        "/api/connection",
        json!({"provider": "claude", "model": "claude-sonnet-4-5"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let answer = app
        .clone()
        .oneshot(posted(
            &route(BEA, &chat, "/reply"),
            &json!({"revision": revision, "text": "Hi, Bea."}),
        ))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    let failed = events(std::str::from_utf8(&bytes).unwrap());
    assert_eq!(failed[0].0, "saved", "the user's message is kept");
    let done = &failed.last().expect("done").1;
    assert_eq!(done["finish"], "failed", "{done}");
    assert!(
        done["error"]["message"]
            .as_str()
            .expect("a message")
            .contains("claude"),
        "{done}"
    );
    assert!(fake.bodies().is_empty(), "nothing was asked without a key");

    let (status, _) = put(
        app.clone(),
        "/api/keys/claude",
        json!({"key": "sk-ant-test"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let sent = json!({"revision": done["revision"], "text": "Hi, Bea."});
    let answer = app
        .oneshot(posted(&route(BEA, &chat, "/reply"), &sent))
        .await
        .unwrap();
    assert_eq!(answer.status(), StatusCode::OK);
    let bytes = answer.into_body().collect().await.unwrap().to_bytes();
    let events = events(std::str::from_utf8(&bytes).unwrap());

    assert_eq!(streamed(&events), "Hello from Claude.");
    let done = &events.last().expect("done").1;
    assert_eq!(
        done["usage"],
        json!({"prompt": 120, "cached": 100, "completion": 5})
    );
    let body = &fake.bodies()[0];
    assert_eq!(body["model"], "claude-sonnet-4-5");
    assert!(body["system"].is_array(), "{body}");
    let messages = body["messages"].as_array().expect("messages");
    assert_eq!(messages.last().expect("a message")["role"], "user");
}

#[tokio::test]
async fn sets_up_a_text_completion_server() {
    let fixture = Fixture::new("connection-text-server");
    let app = fixture.app();

    let (status, shown) = get(app.clone(), "/api/connection/text").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["selected"], false, "the folder sends to a provider");
    assert_eq!(shown["kind"], "ooba");
    let offered: Vec<&str> = shown["kinds"]
        .as_array()
        .expect("kinds")
        .iter()
        .map(|kind| kind["id"].as_str().expect("an id"))
        .collect();
    assert!(
        offered.contains(&"llamacpp") && offered.contains(&"koboldcpp"),
        "{shown}"
    );

    let (status, shown) = put(
        app.clone(),
        "/api/connection/text",
        json!({
            "selected": true,
            "kind": "llamacpp",
            "url": "http://127.0.0.1:8080/",
            "model": "Qwen3-8B",
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["selected"], true);
    assert_eq!(shown["url"], "http://127.0.0.1:8080");
    assert_eq!(shown["model"], "Qwen3-8B");
    let settings = fixture.settings();
    assert_eq!(settings["main_api"], "textgenerationwebui");
    assert_eq!(settings["textgenerationwebui_settings"]["type"], "llamacpp");
    assert_eq!(
        settings["textgenerationwebui_settings"]["server_urls"]["llamacpp"],
        "http://127.0.0.1:8080"
    );
    assert_eq!(
        settings["textgenerationwebui_settings"]["llamacpp_model"],
        "Qwen3-8B"
    );

    let (status, _) = put(
        app.clone(),
        "/api/connection/text",
        json!({"kind": "ollama"}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a server taverne cannot ask is turned down"
    );

    let (status, shown) = put(
        app.clone(),
        "/api/connection/text",
        json!({"selected": false}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["selected"], false);
    assert_eq!(fixture.settings()["main_api"], "openai");
    assert_eq!(
        shown["kind"], "llamacpp",
        "the server it would send to stays set"
    );
}

#[tokio::test]
async fn picks_the_templates_a_text_completion_prompt_is_built_from() {
    let fixture = Fixture::new("connection-text-templates");
    let data = fixture.data();
    write_json(
        &data,
        Kind::Instruct,
        "Llama 3 Instruct",
        &json!({"input_sequence": "<|start_header_id|>user<|end_header_id|>", "wrap": false}),
    );
    write_json(
        &data,
        Kind::Context,
        "Llama 3 Instruct",
        &json!({"story_string": "{{system}}", "chat_start": "***"}),
    );
    let app = fixture.app();

    let (status, shown) = put(
        app.clone(),
        "/api/connection/text",
        json!({"instruct": "Llama 3 Instruct", "instruct_on": true, "context": "Llama 3 Instruct"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["instruct"]["name"], "Llama 3 Instruct");
    assert_eq!(shown["instruct_on"], true);
    assert_eq!(shown["context"]["name"], "Llama 3 Instruct");
    assert_eq!(shown["instruct"]["names"], json!(["Llama 3 Instruct"]));
    let power = fixture.settings()["power_user"].clone();
    assert_eq!(
        power["instruct"],
        json!({
            "input_sequence": "<|start_header_id|>user<|end_header_id|>",
            "wrap": false,
            "name": "Llama 3 Instruct",
            "enabled": true,
        }),
        "the template lands where SillyTavern reads it"
    );
    assert_eq!(power["context"]["story_string"], "{{system}}");

    let (status, failed) = put(
        app.clone(),
        "/api/connection/text",
        json!({"instruct": "No Such Template"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(failed["error"]["code"], "not_found");
    assert_eq!(
        fixture.settings()["power_user"]["instruct"]["name"],
        "Llama 3 Instruct",
        "a template that is not there changes nothing"
    );
}

#[tokio::test]
async fn picks_the_system_prompt_and_the_sampler_preset() {
    let fixture = Fixture::new("connection-text-presets");
    let data = fixture.data();
    write_json(
        &data,
        Kind::Sysprompt,
        "Roleplay - Detailed",
        &json!({
            "name": "Roleplay - Detailed",
            "content": "Write one reply as {{char}}.",
            "post_history": "",
        }),
    );
    write_json(
        &data,
        Kind::TextGenSettings,
        "Hot",
        &json!({"temp": 1.35, "top_p": 0.4, "dynatemp": true}),
    );
    let app = fixture.app();
    let (status, _) = put(
        app.clone(),
        "/api/connection/text",
        json!({"kind": "llamacpp", "url": "http://127.0.0.1:8080"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, shown) = put(
        app.clone(),
        "/api/connection/text",
        json!({"sysprompt": "Roleplay - Detailed", "sysprompt_on": true, "preset": "Hot"}),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown["sysprompt"]["name"], "Roleplay - Detailed");
    assert_eq!(shown["sysprompt_on"], true);
    assert_eq!(shown["sysprompt"]["names"], json!(["Roleplay - Detailed"]));
    assert_eq!(shown["preset"]["name"], "Hot");
    assert_eq!(shown["preset"]["names"], json!(["Hot"]));
    let settings = fixture.settings();
    assert_eq!(
        settings["power_user"]["sysprompt"],
        json!({
            "name": "Roleplay - Detailed",
            "content": "Write one reply as {{char}}.",
            "post_history": "",
            "enabled": true,
        }),
        "the system prompt lands where SillyTavern reads it"
    );
    let textgen = settings["textgenerationwebui_settings"].clone();
    assert_eq!(textgen["preset"], "Hot");
    assert_eq!(textgen["temp"], 1.35);
    assert_eq!(textgen["dynatemp"], true);
    assert_eq!(
        textgen["mirostat_tau"], 5,
        "a sampler the preset leaves out takes the setting SillyTavern starts with"
    );
    assert_eq!(
        textgen["type"], "llamacpp",
        "the server stays the connection's, not the preset's"
    );
    assert_eq!(textgen["server_urls"]["llamacpp"], "http://127.0.0.1:8080");

    let (status, failed) = put(
        app.clone(),
        "/api/connection/text",
        json!({"preset": "No Such Preset"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(failed["error"]["code"], "not_found");
    assert_eq!(
        fixture.settings()["textgenerationwebui_settings"]["temp"],
        1.35,
        "a preset that is not there changes nothing"
    );

    let (status, template) = get(
        app.clone(),
        "/api/connection/text/templates/sysprompt/Roleplay%20-%20Detailed",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(template["content"], "Write one reply as {{char}}.");

    let (status, _) = get(app, "/api/connection/text/templates/unknown/Roleplay").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
