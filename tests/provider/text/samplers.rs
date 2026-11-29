use serde_json::{Value, json};

use taverne::provider::backend::Sampling;
use taverne::provider::text::client::Endpoint;
use taverne::provider::text::samplers::{
    Dry, DynamicTemperature, Mirostat, Samplers, Setting, Xtc,
};

use crate::fake::{Answer, Fake, KEY, collect};
use crate::text::{DONE, ask};

/// Sends `samplers` to `endpoint` and reads back the body the server saw and
/// the names of the settings it does not take.
async fn sent(endpoint: Endpoint, samplers: Samplers) -> (Value, Vec<&'static str>) {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
    let mut completion = ask("Once upon");
    completion.samplers = samplers;

    let reply = fake
        .text(endpoint, Some(KEY))
        .reply(&completion)
        .await
        .expect("a completion");
    let dropped = reply
        .dropped
        .iter()
        .map(|setting: &Setting| setting.name())
        .collect();
    collect(reply.events).await.expect("the completion");

    (
        serde_json::from_str(&fake.body()).expect("a JSON body"),
        dropped,
    )
}

fn fields(body: &Value) -> Vec<&str> {
    body.as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect()
}

/// A preset with every setting filled in, so that each server's row shows
/// which ones it takes and which it leaves behind.
fn everything() -> Samplers {
    Samplers {
        common: Sampling {
            temperature: Some(0.8),
            top_p: Some(0.9),
            top_k: Some(40),
            min_p: Some(0.05),
            top_a: Some(0.1),
            repetition_penalty: Some(1.1),
            frequency_penalty: Some(0.2),
            presence_penalty: Some(0.3),
            max_tokens: Some(256),
            seed: Some(7),
            stop: vec!["\nUser:".to_owned()],
        },
        typical_p: Some(0.95),
        tfs: Some(0.9),
        repetition_penalty_range: Some(512),
        smoothing_factor: Some(0.3),
        mirostat: Some(Mirostat {
            version: 2,
            tau: 5.0,
            eta: 0.1,
        }),
        dynamic_temperature: Some(DynamicTemperature {
            range: 0.5,
            exponent: 1.0,
        }),
        dry: Some(Dry {
            multiplier: 0.8,
            base: 1.75,
            allowed_length: 2,
            sequence_breakers: vec!["\n".to_owned()],
        }),
        xtc: Some(Xtc {
            threshold: 0.1,
            probability: 0.5,
        }),
        ignore_eos: true,
    }
}

#[tokio::test]
async fn openrouter_takes_the_openai_samplers_and_names_the_rest() {
    let (body, dropped) = sent(Endpoint::OpenRouter, everything()).await;

    assert_eq!(
        fields(&body),
        vec![
            "model",
            "prompt",
            "stream",
            "temperature",
            "top_p",
            "top_k",
            "min_p",
            "top_a",
            "repetition_penalty",
            "frequency_penalty",
            "presence_penalty",
            "max_tokens",
            "seed",
            "stop",
        ]
    );
    assert_eq!(
        dropped,
        vec![
            "typical_p",
            "tfs",
            "repetition_penalty_range",
            "smoothing_factor",
            "mirostat",
            "mirostat_tau",
            "mirostat_eta",
            "dynamic_temperature",
            "dynamic_temperature_exponent",
            "dry_multiplier",
            "dry_base",
            "dry_allowed_length",
            "dry_sequence_breakers",
            "xtc_threshold",
            "xtc_probability",
            "ignore_eos",
        ]
    );
}

#[tokio::test]
async fn llama_cpp_takes_its_own_names_for_the_samplers_it_shares() {
    let (body, dropped) = sent(Endpoint::LlamaCpp, everything()).await;

    assert_eq!(
        fields(&body),
        vec![
            "model",
            "prompt",
            "stream",
            "temperature",
            "top_p",
            "top_k",
            "min_p",
            "typical_p",
            "tfs_z",
            "repeat_penalty",
            "repeat_last_n",
            "frequency_penalty",
            "presence_penalty",
            "mirostat",
            "mirostat_tau",
            "mirostat_eta",
            "dynatemp_range",
            "dynatemp_exponent",
            "dry_multiplier",
            "dry_base",
            "dry_allowed_length",
            "dry_sequence_breakers",
            "xtc_threshold",
            "xtc_probability",
            "max_tokens",
            "seed",
            "ignore_eos",
            "stop",
        ]
    );
    assert_eq!(dropped, vec!["top_a", "smoothing_factor"]);
    assert_eq!(body["repeat_penalty"], 1.1);
    assert_eq!(body["repeat_last_n"], 512);
    assert_eq!(body["tfs_z"], 0.9);
    assert_eq!(body["mirostat"], 2);
    assert_eq!(body["dynatemp_range"], 0.5);
    assert_eq!(body["dry_sequence_breakers"], json!(["\n"]));
    assert_eq!(body["ignore_eos"], true);
}

#[tokio::test]
async fn a_server_that_reads_stopping_strings_gets_the_stops_under_both_names() {
    let (body, _) = sent(Endpoint::Ooba, everything()).await;

    assert_eq!(body["stop"], json!(["\nUser:"]));
    assert_eq!(body["stopping_strings"], json!(["\nUser:"]));
    assert_eq!(body["mirostat_mode"], 2);
    assert_eq!(body.get("mirostat"), None);
}

#[tokio::test]
async fn a_generic_server_gets_only_what_the_openai_shape_defines() {
    let (body, dropped) = sent(Endpoint::Generic, everything()).await;

    assert_eq!(
        fields(&body),
        vec![
            "model",
            "prompt",
            "stream",
            "temperature",
            "top_p",
            "frequency_penalty",
            "presence_penalty",
            "max_tokens",
            "seed",
            "stop",
        ]
    );
    assert_eq!(
        dropped,
        vec![
            "top_k",
            "min_p",
            "top_a",
            "typical_p",
            "tfs",
            "repetition_penalty",
            "repetition_penalty_range",
            "smoothing_factor",
            "mirostat",
            "mirostat_tau",
            "mirostat_eta",
            "dynamic_temperature",
            "dynamic_temperature_exponent",
            "dry_multiplier",
            "dry_base",
            "dry_allowed_length",
            "dry_sequence_breakers",
            "xtc_threshold",
            "xtc_probability",
            "ignore_eos",
        ]
    );
}

#[tokio::test]
async fn each_of_the_other_servers_gets_the_name_it_knows() {
    for (endpoint, field, value) in [
        (Endpoint::Vllm, "repetition_penalty", json!(1.1)),
        (Endpoint::Tabby, "typical", json!(0.95)),
        (Endpoint::KoboldCpp, "rep_pen", json!(1.1)),
    ] {
        let (body, _) = sent(endpoint, everything()).await;

        assert_eq!(body[field], value, "{endpoint:?}");
    }
}

#[tokio::test]
async fn a_preset_that_sets_nothing_sends_no_samplers() {
    let (body, dropped) = sent(Endpoint::LlamaCpp, Samplers::default()).await;

    assert_eq!(fields(&body), vec!["model", "prompt", "stream"]);
    assert!(dropped.is_empty(), "{dropped:?}");
}
