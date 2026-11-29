//! The options that change the request OpenRouter receives.

use serde_json::json;
use taverne::prompt::build::chat_completion::request::processing::{PromptNames, process};
use taverne::prompt::build::chat_completion::request::{Outgoing, request};
use taverne::prompt::build::chat_completion::settings::Bias;
use taverne::prompt::build::context::Kind;
use taverne::prompt::tokens::TokenCounter;
use taverne::provider::backend::{self, Effort, Reasoning, Role};

use super::{Case, MODEL};

fn sent(case: &Case, model: &str) -> backend::Request {
    let messages = case.build();
    let counter = TokenCounter::new();
    request(&Outgoing {
        model,
        messages: &messages,
        preset: &case.preset,
        settings: &case.settings,
        counter: &counter,
    })
}

#[test]
fn sends_the_built_messages_and_the_preset_samplers() {
    let case = Case::of(json!({ "temperature": 0.7, "top_k": 40, "openai_max_tokens": 200 }));
    let request = sent(&case, MODEL);
    assert_eq!(request.model, MODEL);
    assert_eq!(request.messages.len(), 6);
    assert_eq!(request.messages[5].role, Role::Assistant);
    assert_eq!(request.sampling.temperature, Some(0.7));
    assert_eq!(request.sampling.top_k, Some(40));
    assert_eq!(request.sampling.max_tokens, Some(200));
    assert_eq!(request.sampling.seed, None);
    assert!(request.logit_bias.is_empty());
    assert_eq!(request.verbosity, None);
    assert!(!request.web_search);
    assert_eq!(request.middle_out, Some(true));
    assert_eq!(
        request.reasoning,
        Some(Reasoning {
            include: true,
            effort: None,
        })
    );
}

#[test]
fn a_seed_of_zero_or_more_is_sent() {
    assert_eq!(
        sent(&Case::of(json!({ "seed": 0 })), MODEL).sampling.seed,
        Some(0)
    );
    assert_eq!(
        sent(&Case::of(json!({ "seed": 42 })), MODEL).sampling.seed,
        Some(42)
    );
}

#[test]
fn the_logit_bias_turns_each_text_into_its_tokens() {
    let mut case = Case::of(json!({}));
    case.settings.logit_bias = vec![
        Bias {
            text: " bond".to_owned(),
            value: -50.0,
        },
        Bias {
            text: "[11, 12]".to_owned(),
            value: 10.0,
        },
        Bias {
            text: String::new(),
            value: 99.0,
        },
    ];
    let counter = TokenCounter::new();
    let bond = counter.token_ids(MODEL, " bond").expect("a tokenizer");
    let request = sent(&case, MODEL);
    let mut expected: std::collections::BTreeMap<u32, f64> =
        bond.into_iter().map(|id| (id, -50.0)).collect();
    expected.insert(11, 10.0);
    expected.insert(12, 10.0);
    assert_eq!(request.logit_bias, expected);
}

#[test]
fn a_model_with_no_tokenizer_takes_only_token_id_lists() {
    let mut case = Case::of(json!({}));
    case.settings.logit_bias = vec![
        Bias {
            text: " bond".to_owned(),
            value: -50.0,
        },
        Bias {
            text: "[7]".to_owned(),
            value: 5.0,
        },
    ];
    let request = sent(&case, "anthropic/claude-3.5-haiku");
    assert_eq!(
        request.logit_bias,
        std::collections::BTreeMap::from([(7, 5.0)])
    );
}

#[test]
fn the_reasoning_effort_reads_as_openrouter_names_it() {
    let effort = |value: serde_json::Value| sent(&Case::of(value), MODEL).reasoning;
    assert_eq!(
        effort(json!({ "reasoning_effort": "min", "show_thoughts": false })),
        Some(Reasoning {
            include: false,
            effort: Some(Effort::None),
        })
    );
    assert_eq!(
        effort(json!({ "reasoning_effort": "min" })),
        Some(Reasoning {
            include: true,
            effort: Some(Effort::Low),
        })
    );
    assert_eq!(
        effort(json!({ "reasoning_effort": "medium" })),
        Some(Reasoning {
            include: true,
            effort: Some(Effort::Medium),
        })
    );
    assert_eq!(
        effort(json!({ "reasoning_effort": "max" })),
        Some(Reasoning {
            include: true,
            effort: Some(Effort::High),
        })
    );
}

#[test]
fn verbosity_web_search_and_middle_out_go_on_the_request() {
    let request = sent(
        &Case::of(json!({
            "verbosity": "high",
            "enable_web_search": true,
            "openrouter_middleout": "auto",
        })),
        MODEL,
    );
    assert_eq!(request.verbosity, Some(backend::Verbosity::High));
    assert!(request.web_search);
    assert_eq!(request.middle_out, None);
}

#[test]
fn post_processing_runs_over_the_request_messages() {
    let case = Case::of(json!({ "custom_prompt_post_processing": "single" }));
    let request = sent(&case, MODEL);
    let names = PromptNames {
        char: "Zoe",
        user: "Ada",
        group: &[],
    };
    let messages = process(request.messages, case.settings.processing, &names).messages;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, Role::User);
    assert_eq!(
        messages[0].content,
        "Write Zoe's next reply.\n\nZoe surveys the district.\n\n[Start a new Chat]\n\nZoe: The water is rising.\n\nAda: How fast?\n\nZoe: Fast."
    );
}

#[test]
fn names_in_completion_reach_the_request() {
    let mut case = Case::of(json!({ "names_behavior": 1 }));
    case.kind = Kind::Normal;
    let request = sent(&case, MODEL);
    assert_eq!(request.messages[5].name.as_deref(), Some("Zoe"));
    assert_eq!(request.messages[4].name.as_deref(), Some("Ada"));
}
