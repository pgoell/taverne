use taverne::prompt::tokens::TokenCounter;

const HELLO: &str = "Hello, world!";

/// Seven characters, 21 UTF-8 bytes, and a different count under each of the
/// three counters, so routing a model to the wrong one shows up.
const CJK: &str = "こんにちは世界";

#[test]
fn a_gpt_style_tokenizer_pins_its_counts() {
    let counter = TokenCounter::new();
    assert_eq!(counter.count("openai/gpt-4o", HELLO), 4);
    assert_eq!(counter.count("gpt-4", HELLO), 4);
}

#[test]
fn the_two_gpt_tokenizers_disagree_on_the_same_text() {
    let counter = TokenCounter::new();
    assert_eq!(counter.count("openai/gpt-4o", CJK), 2);
    assert_eq!(counter.count("openai/gpt-4", CJK), 4);
}

#[test]
fn a_model_without_a_tokenizer_is_estimated_from_its_bytes() {
    let counter = TokenCounter::new();
    assert_eq!(HELLO.len(), 13);
    assert_eq!(counter.count("anthropic/claude-sonnet-4", HELLO), 5);
    assert_eq!(CJK.len(), 21);
    assert_eq!(counter.count("anthropic/claude-sonnet-4", CJK), 7);
}

#[test]
fn two_texts_of_one_length_keep_their_own_counts() {
    let counter = TokenCounter::new();
    assert_eq!(HELLO.len(), "x y z q w e r".len());
    assert_eq!(counter.count("openai/gpt-4o", HELLO), 4);
    assert_eq!(counter.count("openai/gpt-4o", "x y z q w e r"), 7);
    assert_eq!(counter.count("openai/gpt-4o", HELLO), 4);
}

#[test]
fn an_empty_text_costs_nothing() {
    let counter = TokenCounter::new();
    assert_eq!(counter.count("openai/gpt-4o", ""), 0);
    assert_eq!(counter.count("anthropic/claude-sonnet-4", ""), 0);
}

#[test]
fn the_openai_families_route_to_their_own_encoding() {
    let counter = TokenCounter::new();
    let o200k = counter.count("openai/gpt-4o", CJK);
    let cl100k = counter.count("openai/gpt-4", CJK);
    for model in [
        "GPT-5",
        "openai/gpt-5-mini",
        "openai/gpt-4o-mini",
        "chatgpt-4o-latest",
        "openai/gpt-4.1",
        "openai/gpt-4.5-preview",
        "openai/o1",
        "openai/o3-mini",
        "openai/o4-mini",
    ] {
        assert_eq!(counter.count(model, CJK), o200k, "{model}");
    }
    for model in ["openai/gpt-4", "openai/gpt-4-turbo", "gpt-3.5-turbo"] {
        assert_eq!(counter.count(model, CJK), cl100k, "{model}");
    }
}

#[test]
fn every_other_model_is_estimated() {
    let counter = TokenCounter::new();
    let estimated = counter.count("anthropic/claude-sonnet-4", CJK);
    for model in [
        "openai/gpt-oss-120b",
        "meta-llama/llama-3.3-70b-instruct",
        "mistralai/mistral-large",
        "google/gemini-2.5-pro",
        "deepseek/deepseek-chat",
        "nobody/gpt-4o-roleplay",
    ] {
        assert_eq!(counter.count(model, CJK), estimated, "{model}");
    }
}

#[test]
fn the_estimate_leaves_room_the_real_count_does_not_need() {
    let counter = TokenCounter::new();
    let prose = "The prompt builder has to decide how much history still fits.";
    assert!(counter.count("anthropic/claude-sonnet-4", prose) > counter.count("gpt-4o", prose));
}
