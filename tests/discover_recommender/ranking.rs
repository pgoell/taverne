use std::collections::{HashMap, HashSet};

use axum::http::StatusCode;
use jiff::Timestamp;
use serde_json::json;
use taverne::api::app::router;
use taverne::api::guard::Hosts;
use taverne::store::index::discover::{
    Action, DeckFilter, DeckMode, EventRecord, RankInput, rank_deck,
};
use taverne::store::index::{CardProfile, ChatEngagement};

use crate::{Scratch, json_req, send};

#[tokio::test]
async fn recommender_ranks_by_taste_persists_pass_and_supports_undo() {
    let scratch = Scratch::new("rank-undo");
    let fav_cyber = scratch.seed_card(
        "Vex",
        "NoirAuthor",
        &["cyberpunk", "noir", "detective"],
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.",
        true,
    );
    let match_cyber = scratch.seed_card(
        "Kael",
        "NoirAuthor",
        &["cyberpunk", "detective", "sci-fi"],
        "An augmented cyberpunk investigator chasing rogue AI syndicates across neon alleys.",
        false,
    );
    let fantasy = scratch.seed_card(
        "Pip",
        "CozyAuthor",
        &["cozy", "fantasy", "baking"],
        "A cheerful village baker making cinnamon pastries beside a sunny meadow.",
        false,
    );

    let shared = scratch.shared("http://127.0.0.1:1/api/v1");
    let app = || router(shared.clone(), Hosts::default());

    let (status, deck) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s1",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cards = deck["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0]["stem"], match_cyber);
    assert!(
        cards[0]["reason"]
            .as_str()
            .unwrap()
            .contains("Similar to Vex"),
        "expected anchor explanation, got {:?}",
        cards[0]["reason"]
    );

    let (status, rec) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/events",
            &json!({
                "stem": &match_cyber,
                "action": "pass",
                "session_id": "s1",
                "dwell_ms": 900,
                "scrolled": false
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let event_id = rec["id"].as_i64().unwrap();
    assert!(event_id > 0);

    let (_, after_pass) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(after_pass["cards"][0]["stem"], fantasy);

    let (status, undone) = send(
        app(),
        json_req(
            "POST",
            &format!("/api/discover/events/{event_id}/undo"),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(undone["undone"], true);

    let (_, after_undo) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&fav_cyber],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(after_undo["cards"][0]["stem"], match_cyber);

    let (status, reset) = send(app(), json_req("POST", "/api/discover/reset", &json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["cleared"], 1);
}

#[tokio::test]
async fn recently_chatted_cards_sink_below_unchatted_matches_without_self_boost() {
    let scratch = Scratch::new("recent-chat-cooldown");
    let nyx = scratch.seed_card(
        "Nyx",
        "NoirAuthor",
        &["cyberpunk", "noir", "detective"],
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.",
        false,
    );
    let vex = scratch.seed_card(
        "Vex",
        "SoloAuthor",
        &["cyberpunk", "detective", "unique-vex-tag"],
        "An augmented neon cyberpunk investigator chasing rogue AI syndicates across megacity alleys.",
        false,
    );
    let kael = scratch.seed_card(
        "Kael",
        "OtherAuthor",
        &["cyberpunk", "detective", "sci-fi"],
        "A streetwise cyberpunk hacker uncovering megacity corporate syndicates in neon rain.",
        false,
    );
    let pip = scratch.seed_card(
        "Pip",
        "CozyAuthor",
        &["cozy", "fantasy", "baking"],
        "A cheerful village baker making cinnamon pastries beside a sunny meadow.",
        false,
    );
    scratch.seed_chat(&nyx, 25, 1);
    scratch.seed_chat(&vex, 25, 1);

    let shared = scratch.shared("http://127.0.0.1:1/api/v1");
    let (status, deck) = send(
        router(shared, Hosts::default()),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s1",
                "seed": 7,
                "exclude": [],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cards = deck["cards"].as_array().unwrap();
    let stems: Vec<&str> = cards
        .iter()
        .map(|card| card["stem"].as_str().unwrap())
        .collect();
    assert_eq!(stems.len(), 4);
    assert_eq!(
        stems[0], kael,
        "unchatted taste match should rank first, got {stems:?}"
    );
    assert_eq!(
        stems[1], pip,
        "unchatted card should still outrank yesterday's chats, got {stems:?}"
    );

    let vex_entry = cards
        .iter()
        .find(|card| card["stem"] == vex)
        .expect("vex card present");
    let reason = vex_entry["reason"].as_str().unwrap();
    assert!(
        !reason.contains("unique-vex-tag") && !reason.contains("SoloAuthor"),
        "card should not explain itself from its own affinity, got {reason:?}"
    );
}

#[tokio::test]
async fn recent_discover_chat_swipe_cools_down_card_across_sessions() {
    let scratch = Scratch::new("chat-swipe-cooldown");
    let nyx = scratch.seed_card(
        "Nyx",
        "NoirAuthor",
        &["cyberpunk", "noir", "detective"],
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.",
        true,
    );
    let vex = scratch.seed_card(
        "Vex",
        "NoirAuthor",
        &["cyberpunk", "detective", "noir"],
        "An augmented neon cyberpunk investigator chasing rogue AI syndicates across megacity alleys.",
        false,
    );
    let kael = scratch.seed_card(
        "Kael",
        "OtherAuthor",
        &["cyberpunk", "detective", "sci-fi"],
        "A streetwise cyberpunk hacker uncovering megacity corporate syndicates in neon rain.",
        false,
    );
    let pip = scratch.seed_card(
        "Pip",
        "CozyAuthor",
        &["cozy", "fantasy", "baking"],
        "A cheerful village baker making cinnamon pastries beside a sunny meadow.",
        false,
    );

    let shared = scratch.shared("http://127.0.0.1:1/api/v1");
    let app = || router(shared.clone(), Hosts::default());

    let (status, rec) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/events",
            &json!({
                "stem": &vex,
                "action": "chat",
                "session_id": "s1",
                "dwell_ms": 4000,
                "scrolled": true
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let event_id = rec["id"].as_i64().unwrap();

    let (status, deck) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&nyx],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stems: Vec<&str> = deck["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["stem"].as_str().unwrap())
        .collect();
    assert_eq!(
        stems,
        vec![kael.as_str(), pip.as_str(), vex.as_str()],
        "right-swiped chat card should cool down across sessions"
    );

    let (status, undone) = send(
        app(),
        json_req(
            "POST",
            &format!("/api/discover/events/{event_id}/undo"),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(undone["undone"], true);

    let (_, after_undo) = send(
        app(),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s2",
                "seed": 7,
                "exclude": [&nyx],
                "limit": 10
            }),
        ),
    )
    .await;
    let stems_after_undo: Vec<&str> = after_undo["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["stem"].as_str().unwrap())
        .collect();
    assert_ne!(
        stems_after_undo.last().copied(),
        Some(vex.as_str()),
        "undoing chat swipe should lift its cooldown"
    );
}

#[tokio::test]
async fn old_deep_chat_still_surfaces_for_rediscovery() {
    let scratch = Scratch::new("old-chat-rediscovery");
    let nyx = scratch.seed_card(
        "Nyx",
        "NoirAuthor",
        &["cyberpunk", "noir", "detective"],
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.",
        true,
    );
    let vex = scratch.seed_card(
        "Vex",
        "NoirAuthor",
        &["cyberpunk", "detective", "noir"],
        "An augmented neon cyberpunk investigator chasing rogue AI syndicates across megacity alleys.",
        false,
    );
    let pip = scratch.seed_card(
        "Pip",
        "CozyAuthor",
        &["cozy", "fantasy", "baking"],
        "A cheerful village baker making cinnamon pastries beside a sunny meadow.",
        false,
    );
    scratch.seed_chat(&vex, 25, 21);

    let shared = scratch.shared("http://127.0.0.1:1/api/v1");
    let (status, deck) = send(
        router(shared, Hosts::default()),
        json_req(
            "POST",
            "/api/discover/deck",
            &json!({
                "filter": "all",
                "mode": "for_you",
                "session_id": "s1",
                "seed": 7,
                "exclude": [&nyx],
                "limit": 10
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stems: Vec<&str> = deck["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["stem"].as_str().unwrap())
        .collect();
    assert_eq!(
        stems,
        vec![vex.as_str(), pip.as_str()],
        "deep chat from 3 weeks ago should still surface for rediscovery"
    );
}

#[test]
fn passed_and_chatted_dense_matches_stay_buried_and_passes_stack() {
    let day_ms: i64 = 86_400_000;
    let now_ms: i64 = 1_800_000_000_000;
    let card = |stem: &str, creator: &str, tags: &[&str], profile: &str, fav: bool| CardProfile {
        stem: stem.to_owned(),
        name: stem.to_owned(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        fav,
        creator: creator.to_owned(),
        profile: profile.to_owned(),
        profile_hash: 1,
        has_lorebook: false,
        alt_greetings: 0,
        modified: Timestamp::UNIX_EPOCH,
    };

    let cyber_profile =
        "A rain-soaked neon cyberpunk detective solving corporate conspiracies in megacity slums.";
    let cards = vec![
        card(
            "Anchor1",
            "NoirAuthor",
            &["cyberpunk", "noir", "detective"],
            cyber_profile,
            true,
        ),
        card(
            "Anchor2",
            "NoirAuthor",
            &["cyberpunk", "noir", "detective"],
            cyber_profile,
            true,
        ),
        card(
            "Anchor3",
            "NoirAuthor",
            &["cyberpunk", "noir", "detective"],
            cyber_profile,
            true,
        ),
        card(
            "PassedCyber",
            "NoirAuthor",
            &["cyberpunk", "noir", "detective"],
            cyber_profile,
            false,
        ),
        card(
            "ChattedYesterday",
            "NoirAuthor",
            &["cyberpunk", "noir", "detective"],
            cyber_profile,
            false,
        ),
        card(
            "FreshMid",
            "OtherAuthor",
            &["sci-fi"],
            "An orbital courier hauling salvage across outer stations.",
            false,
        ),
        card(
            "FreshLow",
            "CozyAuthor",
            &["cozy", "baking"],
            "A village baker kneading warm sourdough bread at dawn.",
            false,
        ),
    ];

    let mut embeddings = HashMap::new();
    for stem in [
        "Anchor1",
        "Anchor2",
        "Anchor3",
        "PassedCyber",
        "ChattedYesterday",
    ] {
        embeddings.insert(stem.to_owned(), vec![0.99_f32, 0.10]);
    }
    embeddings.insert("FreshMid".to_owned(), vec![0.55_f32, 0.83]);
    embeddings.insert("FreshLow".to_owned(), vec![0.0_f32, 1.0]);

    let mut engagement = HashMap::new();
    engagement.insert(
        "ChattedYesterday".to_owned(),
        ChatEngagement {
            chat_count: 1,
            total_messages: 40,
            last_modified_ms: now_ms - day_ms,
        },
    );

    let pass_event = |id: i64, age_days: i64| EventRecord {
        id,
        stem: "PassedCyber".to_owned(),
        action: Action::Pass,
        session_id: format!("old-{id}"),
        dwell_ms: Some(1500),
        scrolled: false,
        ts_ms: now_ms - age_days * day_ms,
    };

    let ui_tags = HashMap::new();
    let ai_tags = HashMap::new();
    let excluded: HashSet<String> = ["Anchor1", "Anchor2", "Anchor3"]
        .into_iter()
        .map(str::to_owned)
        .collect();

    let single_pass_events = vec![pass_event(1, 10)];
    let ranked = rank_deck(&RankInput {
        cards: &cards,
        engagement: &engagement,
        ui_tags: &ui_tags,
        ai_tags: &ai_tags,
        embeddings: &embeddings,
        events: &single_pass_events,
        filter: DeckFilter::All,
        mode: DeckMode::ForYou,
        session_id: "fresh-session",
        seed: 7,
        excluded: &excluded,
        limit: 10,
        now_ms,
    });
    let stems: Vec<&str> = ranked.cards.iter().map(|c| c.stem.as_str()).collect();
    assert_eq!(
        &stems[..2],
        &["FreshMid", "FreshLow"],
        "fresh unseen cards must outrank dense matches passed 10 days ago or chatted yesterday, got {stems:?}"
    );
    let score_after_one_pass = ranked
        .cards
        .iter()
        .find(|c| c.stem == "PassedCyber")
        .unwrap()
        .score;

    let repeated_pass_events = vec![pass_event(1, 25), pass_event(2, 10)];
    let ranked_repeated = rank_deck(&RankInput {
        cards: &cards,
        engagement: &engagement,
        ui_tags: &ui_tags,
        ai_tags: &ai_tags,
        embeddings: &embeddings,
        events: &repeated_pass_events,
        filter: DeckFilter::All,
        mode: DeckMode::ForYou,
        session_id: "fresh-session",
        seed: 7,
        excluded: &excluded,
        limit: 10,
        now_ms,
    });
    let score_after_two_passes = ranked_repeated
        .cards
        .iter()
        .find(|c| c.stem == "PassedCyber")
        .unwrap()
        .score;
    assert!(
        score_after_two_passes < score_after_one_pass - 1.0,
        "repeated passes should stack cooldown: one={score_after_one_pass}, two={score_after_two_passes}"
    );
}
