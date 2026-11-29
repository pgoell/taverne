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
    assert_eq!(CJK.chars().count(), 7);
    assert_eq!(counter.count("anthropic/claude-sonnet-4", CJK), 11);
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

/// Everyday prose in each script, each one where SillyTavern's byte rate came
/// out under `cl100k_base`.
const SCRIPTS: [(&str, &str); 6] = [
    (
        "Japanese",
        "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所でニャーニャー泣いていた事だけは記憶している。",
    ),
    (
        "Chinese",
        "她推开酒馆的门，壁炉里的火光照亮了她疲惫的脸。老板抬起头，笑着问道：“还是老样子吗？”她点了点头，在角落里坐下。",
    ),
    (
        "Korean",
        "나는 어제 친구와 함께 도서관에 갔다. 우리는 오랫동안 책을 읽고 이야기를 나누었다. 밖에는 비가 내리고 있었지만 안은 따뜻하고 조용했다.",
    ),
    (
        "Greek",
        "Άνοιξε την πόρτα της ταβέρνας και μπήκε μέσα. Ο ιδιοκτήτης σήκωσε το βλέμμα και χαμογέλασε.",
    ),
    (
        "Hindi",
        "उसने सराय का दरवाज़ा खोला और अंदर चली गई। मालिक ने ऊपर देखा और मुस्कुराया।",
    ),
    ("emoji", "😀😃😄😁😆😅🤣😂🙂🙃😉😊😇🥰😍🤩😘😗😚😙"),
];

#[test]
fn the_estimate_covers_both_gpt_tokenizers_beyond_latin_text() {
    let counter = TokenCounter::new();
    for (script, text) in SCRIPTS {
        let estimated = counter.count("anthropic/claude-sonnet-4", text);
        let cl100k = counter.count("openai/gpt-4", text);
        let o200k = counter.count("openai/gpt-4o", text);
        assert!(
            estimated >= cl100k && estimated >= o200k,
            "{script}: estimated {estimated}, cl100k {cl100k}, o200k {o200k}"
        );
    }
}

#[test]
fn a_japanese_sample_pins_its_estimate_above_cl100k() {
    let counter = TokenCounter::new();
    let (_, japanese) = SCRIPTS[0];
    assert_eq!((japanese.len() * 110).div_ceil(335), 68);
    assert_eq!(counter.count("openai/gpt-4", japanese), 78);
    assert_eq!(counter.count("anthropic/claude-sonnet-4", japanese), 104);
}

#[test]
fn latin_text_keeps_sillytaverns_byte_rate() {
    let counter = TokenCounter::new();
    let french =
        "Elle poussa la porte de l'auberge et entra. « Comme d'habitude ? » Elle hocha la tête.";
    let german = "Sie öffnete die Tür der Schänke und trat ein. Der Wirt blickte auf und lächelte.";
    for text in [french, german] {
        let sillytavern = (text.len() * 110).div_ceil(335);
        assert_eq!(
            counter.count("anthropic/claude-sonnet-4", text),
            sillytavern,
            "{text}"
        );
    }
}
