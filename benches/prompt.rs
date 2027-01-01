//! Run with `cargo bench --bench prompt`. Fixtures and tokenizer tables are
//! loaded before timing. Each prompt gathers and compiles its own scripts.

use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

use jiff::Timestamp;
use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::chat_completion::message::Source;
use taverne::prompt::build::chat_completion::settings::Settings;
use taverne::prompt::build::chat_completion::{Request, build};
use taverne::prompt::build::context::{Inputs, Kind};
use taverne::prompt::injection::prompts::Prompts;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::regex::scripts::{Scripts, Sources};
use taverne::prompt::tokens::TokenCounter;
use taverne::prompt::world_info::activation::{self, Scan, activate};
use taverne::prompt::world_info::book::{Book, Group};
use taverne::store::index::discover::{
    Action, DeckFilter, DeckMode, EventRecord, RankInput, rank_deck,
};
use taverne::store::index::{CardProfile, ChatEngagement};
use taverne::store::presets::chat_completion::Preset;
use taverne::store::settings::file;
use taverne::store::settings::personas::Position;

const RUNS: usize = 30;
const NOW: i64 = 1_767_603_900_000;
const MODEL: &str = "openai/gpt-4o";

fn main() {
    prompt();
    discover();
}

fn report(label: &str, mut run: impl FnMut()) {
    let mut times = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        run();
        times.push(start.elapsed());
    }
    times.sort();
    println!(
        "{label}: median {:?}, range {:?} to {:?} over {RUNS} runs",
        times[RUNS / 2],
        times[0],
        times[RUNS - 1]
    );
}

fn chat() -> Chat {
    let mut lines = "{}".to_owned();
    for turn in 0..=200 {
        let question = format!(
            "Day {turn}: who sailed from *Port{:02}* before the storm?",
            turn % 100
        );
        write!(
            lines,
            "\n{}",
            json!({"name":"Ada","is_user":true,"mes":question})
        )
        .unwrap();
        if turn < 200 {
            let reply = format!(
                "The captain recorded voyage {turn} in the harbour log. <note>Private.</note>"
            );
            write!(
                lines,
                "\n{}",
                json!({"name":"Zoe","is_user":false,"mes":reply})
            )
            .unwrap();
        }
    }
    Chat::parse(&lines)
}

fn prompt() {
    let chat = chat();
    let card = Card {
        name: "Zoe".into(),
        description: "{{char}} charts the coast for {{user}}.".into(),
        ..Card::default()
    };
    let entries: Map<String, Value> = (0..100)
        .map(|id| {
            let key = format!("Port{id:02}");
            (
                id.to_string(),
                json!({"key":[key], "content":format!("Harbour {id} has a lighthouse.")}),
            )
        })
        .collect();
    let books = [Book::read(
        "Coast",
        Group::Global,
        &json!({"entries": entries}),
    )];
    assert_eq!(books[0].entries.len(), 100);
    let lore = activation::Settings {
        scan_depth: 20,
        model: MODEL.into(),
        ..Default::default()
    };
    let fields = serde_json::from_str(include_str!("../src/store/presets/Default.json")).unwrap();
    let mut preset = Preset::from_fields(&fields);
    preset.openai_max_context = 32_768;
    let settings = Settings::from_preset(&preset);
    let file = file::Settings::parse(&json!({"extension_settings":{"regex":[
        {"findRegex":r"/\*([^*]+)\*/g", "replaceString":"$1", "placement":[1], "promptOnly":true},
        {"findRegex":r"/\s*<note>.*?<\/note>/g", "replaceString":"", "placement":[2], "promptOnly":true}
    ]}}).to_string()).unwrap();
    let inputs = Inputs {
        card: Some(&card),
        persona: None,
        chat: Some(&chat),
        chat_id: "Coast",
        clock: Clock {
            now: NOW,
            offset: 0,
        },
        random_seed: 17,
        model: MODEL,
        input: "",
    };
    let assemble = |counter: &TokenCounter| {
        let context = inputs.context();
        let mut variables = inputs.variables(None);
        let scripts = Scripts::gather(&Sources {
            settings: &file,
            character: None,
            preset: None,
        });
        let active = activate(
            &books,
            &context,
            &mut variables,
            &lore,
            counter,
            &mut Scan::new(&mut json!({})),
        );
        let rewritten = scripts.prompt_chat(&chat, false, &context, &mut variables, None);
        build(Request {
            preset: &preset,
            chat: &rewritten,
            persona_at: Position::Nowhere,
            world_info: Some(&active),
            injections: &Prompts::default(),
            settings: &settings,
            kind: Kind::Normal,
            group: None,
            context: &context,
            variables,
            counter,
        })
    };
    let counter = TokenCounter::new();
    let expected = assemble(&counter);
    assert!(expected.exceeded.is_none());
    let messages = &expected.messages;
    assert_eq!(
        messages
            .iter()
            .filter(|m| matches!(m.source, Source::ChatMessage(_)))
            .count(),
        401
    );
    assert!(
        messages
            .iter()
            .all(|m| !m.text.contains('*') && !m.text.contains("<note>"))
    );
    assert_eq!(
        messages
            .iter()
            .map(|m| m.text.matches("has a lighthouse.").count())
            .sum::<usize>(),
        10
    );
    println!(
        "200 turns + next user, 100 lore entries, 10 hits, 2 scripts, {} message tokens",
        messages.iter().map(|m| m.tokens).sum::<usize>()
    );
    report("prompt, empty token cache", || {
        assert_eq!(
            black_box(assemble(&TokenCounter::new())).messages,
            *messages
        );
    });
    report("prompt, warm token cache", || {
        assert_eq!(black_box(assemble(&counter)).messages, *messages);
    });
}

fn discover() {
    let roles = [
        "captain",
        "medic",
        "pilot",
        "merchant",
        "detective",
        "surveyor",
        "scholar",
    ];
    let places = ["coast", "city", "desert", "forest", "mountains"];
    let cards: Vec<_> = (0..1000).map(|id| {
        let role = roles[id % roles.len()];
        let place = places[id / roles.len() % places.len()];
        let guild = id % 37;
        let post = id % 101;
        CardProfile {
            stem: format!("Character {id}"),
            name: format!("Character {id}"),
            tags: vec![role.into(), place.into()],
            fav: id % 29 == 0,
            creator: format!("Author {}", id % 83),
            profile: format!(
                "A {role} from the {place} joins guild{guild} to trace a missing expedition near outpost{post}."
            ),
            profile_hash: id as i64,
            has_lorebook: id % 4 == 0,
            alt_greetings: id % 5,
            modified: Timestamp::from_millisecond(NOW).unwrap(),
        }
    }).collect();
    let engagement = cards
        .iter()
        .step_by(4)
        .enumerate()
        .map(|(i, card)| {
            (
                card.stem.clone(),
                ChatEngagement {
                    chat_count: 1 + i % 6,
                    total_messages: 2 + i * 19 % 500,
                    last_modified_ms: NOW - i as i64 * 32_400_000,
                },
            )
        })
        .collect();
    let events: Vec<_> = (0..2000)
        .map(|i| EventRecord {
            id: i as i64,
            stem: cards[i * 137 % 800].stem.clone(),
            action: match i % 11 {
                0 => Action::Chat,
                1 => Action::Fav,
                _ => Action::Pass,
            },
            session_id: format!("session-{}", i / 50),
            dwell_ms: Some(500 + i as i64 * 37 % 8000),
            scrolled: i % 3 == 0,
            ts_ms: NOW - (2000 - i as i64) * 3_600_000,
        })
        .collect();
    let input = RankInput {
        cards: &cards,
        engagement: &engagement,
        ui_tags: &Default::default(),
        ai_tags: &Default::default(),
        embeddings: &Default::default(),
        events: &events,
        filter: DeckFilter::All,
        mode: DeckMode::ForYou,
        session_id: "session-39",
        seed: 17,
        excluded: &Default::default(),
        limit: 24,
        now_ms: NOW,
    };
    report(
        "Discover, 1000 cards, 250 chat histories, 2000 events",
        || {
            let deck = black_box(rank_deck(&input));
            assert_eq!(deck.total, cards.len());
            assert_eq!(deck.cards.len(), input.limit);
            assert!(
                deck.cards
                    .iter()
                    .all(|c| c.score.is_finite() && c.score != 0.0)
            );
        },
    );
}
