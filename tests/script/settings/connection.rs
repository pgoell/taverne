use serde_json::Value as Json;

use super::Fixture;

#[test]
fn preset_selects_the_chat_completion_preset_the_next_prompt_is_built_with() {
    let fixture = Fixture::new("preset-selects");

    assert_eq!(fixture.run("/preset Rich"), "Rich");

    assert_eq!(fixture.run("/preset"), "Rich");
    assert_eq!(fixture.run("/getpromptentry identifier=main"), "true");
}

/// `Rich` holds a main prompt and `Spare` holds none, so the built messages
/// show which of the two the next prompt is built with.
#[test]
fn preset_changes_the_prompt_the_next_chat_completion_build_makes() {
    let fixture = Fixture::new("preset-builds");

    fixture.run("/preset Rich");
    assert!(
        fixture.messages().iter().any(|text| text == "be brief"),
        "{:?}",
        fixture.messages()
    );

    fixture.run("/preset Spare");
    assert!(
        !fixture.messages().iter().any(|text| text == "be brief"),
        "{:?}",
        fixture.messages()
    );
}

#[test]
fn preset_matches_a_name_that_differs_in_case() {
    let fixture = Fixture::new("preset-case");

    assert_eq!(fixture.run("/preset rich"), "Rich");
}

#[test]
fn preset_keeps_the_one_selected_when_the_folder_holds_no_such_name() {
    let fixture = Fixture::new("preset-missing");
    fixture.run("/preset Rich");

    assert_eq!(fixture.run("/preset Nothing At All"), "Rich");
}

#[test]
fn api_switches_which_api_the_server_generates_through() {
    let fixture = Fixture::new("api-switch");

    assert_eq!(fixture.run("/api openrouter"), "openrouter");

    assert_eq!(fixture.run("/api"), "openrouter");
    let settings = fixture.settings();
    assert_eq!(
        settings.at(&["main_api"]).and_then(Json::as_str),
        Some("openai")
    );
    assert_eq!(
        settings
            .at(&["oai_settings", "chat_completion_source"])
            .and_then(Json::as_str),
        Some("openrouter")
    );
}

#[test]
fn api_names_a_text_completion_server_the_way_sillytavern_does() {
    let fixture = Fixture::new("api-text");

    assert_eq!(fixture.run("/api vllm"), "vllm");

    let settings = fixture.settings();
    assert_eq!(
        settings.at(&["main_api"]).and_then(Json::as_str),
        Some("textgenerationwebui")
    );
    assert_eq!(
        settings
            .at(&["textgenerationwebui_settings", "type"])
            .and_then(Json::as_str),
        Some("vllm")
    );
    assert_eq!(fixture.run("/api"), "vllm");
}

#[test]
fn api_reads_an_alias_back_as_the_name_sillytavern_gives_it() {
    let fixture = Fixture::new("api-alias");

    assert_eq!(fixture.run("/api oai"), "openai");
    assert_eq!(fixture.run("/api openrouter-text"), "openrouter-text");
}

#[test]
fn api_refuses_a_name_no_api_answers_to() {
    let fixture = Fixture::new("api-bad");

    let failure = fixture.ran("/api sideways").expect_err("no such API");

    assert!(failure.to_string().contains("is no API"), "{failure}");
}

#[test]
fn model_sets_the_model_of_the_api_in_force() {
    let fixture = Fixture::new("model-set");
    fixture.run("/api openrouter");

    assert_eq!(
        fixture.run("/model anthropic/claude-sonnet-4"),
        "anthropic/claude-sonnet-4"
    );

    assert_eq!(fixture.run("/model"), "anthropic/claude-sonnet-4");
    assert_eq!(
        fixture
            .settings()
            .at(&["oai_settings", "openrouter_model"])
            .and_then(Json::as_str),
        Some("anthropic/claude-sonnet-4")
    );
}

#[test]
fn model_writes_where_the_text_completion_server_keeps_it() {
    let fixture = Fixture::new("model-text");
    fixture.run("/api vllm");

    fixture.run("/model mistral-7b");

    assert_eq!(
        fixture
            .settings()
            .at(&["textgenerationwebui_settings", "vllm_model"])
            .and_then(Json::as_str),
        Some("mistral-7b")
    );
}

#[test]
fn model_refuses_while_no_api_is_chosen() {
    let fixture = Fixture::new("model-no-api");

    let failure = fixture.ran("/model gpt-4").expect_err("no API is chosen");

    assert!(
        failure.to_string().contains("no API is chosen"),
        "{failure}"
    );
}

#[test]
fn api_url_sets_the_address_of_a_text_completion_server() {
    let fixture = Fixture::new("api-url");
    fixture.run("/api vllm");

    assert_eq!(
        fixture.run("/api-url http://localhost:8000"),
        "http://localhost:8000"
    );

    assert_eq!(fixture.run("/server"), "http://localhost:8000");
    assert_eq!(
        fixture
            .settings()
            .at(&["textgenerationwebui_settings", "server_urls", "vllm"])
            .and_then(Json::as_str),
        Some("http://localhost:8000")
    );
}

#[test]
fn api_url_refuses_an_api_that_keeps_no_address_of_its_own() {
    let fixture = Fixture::new("api-url-none");
    fixture.run("/api openrouter");

    let failure = fixture
        .ran("/api-url http://localhost:8000")
        .expect_err("openrouter has a fixed address");

    assert!(failure.to_string().contains("no address"), "{failure}");
}

#[test]
fn profile_create_saves_the_connection_and_profile_switches_back_to_it() {
    let fixture = Fixture::new("profile-create");
    fixture.run("/api vllm");
    fixture.run("/model mistral-7b");

    assert_eq!(fixture.run("/profile-create Local"), "Local");

    assert_eq!(fixture.run("/profile"), "Local");
    assert_eq!(fixture.run("/profile-list"), r#"["Local"]"#);
    fixture.run("/api openrouter");
    assert_eq!(fixture.run("/api"), "openrouter");

    assert_eq!(fixture.run("/profile Local"), "Local");

    assert_eq!(fixture.run("/api"), "vllm");
    assert_eq!(fixture.run("/model"), "mistral-7b");
}

#[test]
fn profile_answers_none_while_no_profile_is_selected() {
    let fixture = Fixture::new("profile-none");

    assert_eq!(fixture.run("/profile"), "<None>");

    fixture.run("/api vllm");
    fixture.run("/profile-create Local");
    assert_eq!(fixture.run("/profile <None>"), "<None>");
    assert_eq!(fixture.run("/profile"), "<None>");
}

#[test]
fn profile_answers_nothing_for_a_name_no_profile_carries() {
    let fixture = Fixture::new("profile-unknown");

    assert_eq!(fixture.run("/profile Nowhere"), "");
}

#[test]
fn profile_get_answers_the_profile_as_json() {
    let fixture = Fixture::new("profile-get");
    fixture.run("/api vllm");
    fixture.run("/model mistral-7b");
    fixture.run("/profile-create Local");

    let written = fixture.run("/profile-get Local");

    let read: Json = serde_json::from_str(&written).expect("the profile is JSON");
    assert_eq!(read["name"], "Local");
    assert_eq!(read["api"], "vllm");
    assert_eq!(read["model"], "mistral-7b");
    assert_eq!(fixture.run("/profile-get"), written);
}

#[test]
fn profile_update_saves_the_connection_over_the_profile_in_force() {
    let fixture = Fixture::new("profile-update");
    fixture.run("/api vllm");
    fixture.run("/model mistral-7b");
    fixture.run("/profile-create Local");
    fixture.run("/model mixtral-8x7b");

    assert_eq!(fixture.run("/profile-update"), "Local");

    let read: Json = serde_json::from_str(&fixture.run("/profile-get Local")).expect("JSON");
    assert_eq!(read["model"], "mixtral-8x7b");
    assert_eq!(fixture.run("/profile-list"), r#"["Local"]"#);
}

#[test]
fn profile_update_refuses_while_no_profile_is_selected() {
    let fixture = Fixture::new("profile-update-none");

    let failure = fixture
        .ran("/profile-update")
        .expect_err("none is selected");

    assert!(
        failure.to_string().contains("no connection profile"),
        "{failure}"
    );
}

#[test]
fn secret_write_saves_a_key_for_the_api_in_force_and_secret_id_picks_it() {
    let fixture = Fixture::new("secret-write");
    fixture.run("/api openrouter");

    let first = fixture.run("/secret-write label=main sk-one");
    let second = fixture.run("/secret-write label=spare sk-two");

    assert!(!first.is_empty(), "the first key gets an id");
    assert_eq!(fixture.run("/secret-id"), second);
    assert_eq!(fixture.run("/secret-id main"), first);
    assert_eq!(fixture.run("/secret-id"), first);
}

#[test]
fn secret_rename_gives_a_key_another_label() {
    let fixture = Fixture::new("secret-rename");
    fixture.run("/api openrouter");
    let id = fixture.run("/secret-write label=main sk-one");

    assert_eq!(fixture.run(&format!("/secret-rename id={id} standby")), id);

    assert_eq!(fixture.run("/secret-id standby"), id);
    assert_eq!(fixture.run("/secret-id main"), "");
}

#[test]
fn secret_delete_takes_a_key_out_and_the_one_left_becomes_active() {
    let fixture = Fixture::new("secret-delete");
    fixture.run("/api openrouter");
    let first = fixture.run("/secret-write label=main sk-one");
    let second = fixture.run("/secret-write label=spare sk-two");

    assert_eq!(fixture.run(&format!("/secret-delete {second}")), second);

    assert_eq!(fixture.run("/secret-id"), first);
}

#[test]
fn secret_commands_take_the_key_store_a_named_key_gives() {
    let fixture = Fixture::new("secret-named-store");

    let id = fixture.run("/secret-write key=api_key_openai label=main sk-one");

    assert_eq!(fixture.run("/secret-id key=api_key_openai"), id);
}

#[test]
fn secret_write_refuses_while_no_api_names_a_key_store() {
    let fixture = Fixture::new("secret-no-store");

    let failure = fixture
        .ran("/secret-write sk-one")
        .expect_err("no store is named");

    assert!(failure.to_string().contains("no key store"), "{failure}");
}
