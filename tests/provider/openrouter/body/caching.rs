//! Cache breakpoints in the request body, and the cached tokens the reply
//! reports.

use serde_json::{Value, json};

use taverne::provider::backend::{Caching, Event, Finish, Lifetime, Message, Request, Role, Usage};
use taverne::provider::chat::openrouter::client::{BASE, Client, KEY_VAR};
use taverne::provider::key::Key;

use crate::fake::{Answer, Fake, data, drain};

const DONE: &str = "data: [DONE]\n\n";

fn message(role: Role, content: &str) -> Message {
    Message::text(role, content)
}

/// A system prompt of two messages and a history that ends on a reply the
/// model is to go on from.
fn conversation() -> Vec<Message> {
    vec![
        message(Role::System, "You are Zoe."),
        message(Role::System, "[Start a new Chat]"),
        message(Role::User, "u0"),
        message(Role::Assistant, "a0"),
        message(Role::User, "u1"),
        message(Role::Assistant, "a1"),
        message(Role::User, "u2"),
        message(Role::Assistant, "a2 so far"),
    ]
}

async fn sent_messages(model: &str, caching: Caching) -> Value {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
    let mut request = Request::new(model, conversation());
    request.caching = caching;
    drain(&fake.client(), &request).await.expect("a reply");
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    body["messages"].clone()
}

fn marked(text: &str, ttl: &str) -> Value {
    json!([{"type": "text", "text": text, "cache_control": {"type": "ephemeral", "ttl": ttl}}])
}

/// Depth 1 skips the reply the prompt ends on and counts runs of one role
/// back from `u2`: it marks `a1` and, two runs further, `a0`. The system
/// prompt's mark goes on the last of the system messages it opens with.
#[tokio::test]
async fn marks_the_system_prompt_and_the_history_at_a_depth() {
    let messages = sent_messages(
        "anthropic/claude-sonnet-4.5",
        Caching {
            at_depth: Some(1),
            system_prompt: true,
            lifetime: Lifetime::OneHour,
        },
    )
    .await;

    assert_eq!(
        messages,
        json!([
            {"role": "system", "content": "You are Zoe."},
            {"role": "system", "content": marked("[Start a new Chat]", "1h")},
            {"role": "user", "content": "u0"},
            {"role": "assistant", "content": marked("a0", "1h")},
            {"role": "user", "content": "u1"},
            {"role": "assistant", "content": marked("a1", "1h")},
            {"role": "user", "content": "u2"},
            {"role": "assistant", "content": "a2 so far"},
        ])
    );
}

/// Depth 0 is the newest message that is not the trailing reply.
#[tokio::test]
async fn depth_zero_marks_the_last_turn_of_the_user() {
    let messages = sent_messages(
        "anthropic/claude-sonnet-4.5",
        Caching {
            at_depth: Some(0),
            ..Caching::default()
        },
    )
    .await;

    assert_eq!(messages[6]["content"], marked("u2", "5m"));
    assert_eq!(messages[4]["content"], marked("u1", "5m"));
    let plain = [0, 1, 2, 3, 5, 7];
    for index in plain {
        assert!(messages[index]["content"].is_string(), "{index} is marked");
    }
}

/// A model OpenRouter does not pass `cache_control` on to gets the messages as
/// plain text, whatever the settings say.
#[tokio::test]
async fn leaves_the_marks_out_for_a_model_that_does_not_take_them() {
    let messages = sent_messages(
        "openai/gpt-4o-mini",
        Caching {
            at_depth: Some(1),
            system_prompt: true,
            lifetime: Lifetime::FiveMinutes,
        },
    )
    .await;

    assert!(
        messages
            .as_array()
            .expect("messages")
            .iter()
            .all(|message| message["content"].is_string()),
        "{messages}"
    );
}

#[tokio::test]
async fn falls_back_from_empty_or_bare_tool_call_messages_when_marking() {
    let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
    let mut call_msg = message(Role::Assistant, "");
    call_msg
        .tool_calls
        .push(taverne::provider::backend::ToolCall {
            id: "call_1".to_owned(),
            name: "roll".to_owned(),
            arguments: "{}".to_owned(),
        });
    let mut result_msg = message(Role::Tool, "   ");
    result_msg.tool_call_id = Some("call_1".to_owned());
    let mut request = Request::new(
        "anthropic/claude-sonnet-4.5",
        vec![
            message(Role::System, "You are Zoe."),
            message(Role::System, "   "),
            message(Role::User, "Roll."),
            call_msg,
            result_msg,
            message(Role::User, "Again."),
        ],
    );
    request.caching = Caching {
        at_depth: Some(1),
        system_prompt: true,
        lifetime: Lifetime::FiveMinutes,
    };

    drain(&fake.client(), &request).await.expect("a reply");
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    let messages = body["messages"].as_array().expect("messages");

    assert_eq!(messages[0]["content"], marked("You are Zoe.", "5m"));
    assert_eq!(messages[1]["content"], json!("   "));
    assert_eq!(messages[2]["content"], marked("Roll.", "5m"));
    assert!(messages[3].get("content").is_none(), "{messages:?}");
    assert_eq!(messages[4]["content"], json!("   "));
}

/// The last chunk carries the usage, the cached part of the prompt apart.
#[tokio::test]
async fn reports_the_cached_and_the_uncached_prompt_tokens() {
    let pieces = vec![
        data(json!({"choices": [{"delta": {"content": "Hi"}, "finish_reason": "stop"}]})),
        data(json!({
            "choices": [],
            "usage": {
                "prompt_tokens": 5000,
                "completion_tokens": 12,
                "total_tokens": 5012,
                "prompt_tokens_details": {"cached_tokens": 4800},
            },
        })),
        DONE.to_owned(),
    ];
    let fake = Fake::start(Answer::Stream(pieces)).await;

    let events = drain(
        &fake.client(),
        &Request::new("anthropic/claude-sonnet-4.5", conversation()),
    )
    .await
    .expect("a reply");

    let usage = Usage {
        prompt: 5000,
        cached: 4800,
        completion: 12,
        cost: None,
    };
    assert_eq!(
        events,
        vec![
            Event::Text("Hi".to_owned()),
            Event::Finish(Finish::Stop),
            Event::Usage(usage),
        ]
    );
    assert_eq!(usage.uncached(), 200);
    let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
    assert_eq!(body["usage"], json!({"include": true}));
}

/// Three turns against the real API on a model that caches only what is
/// marked. The system prompt is long enough for its cache's minimum, so from
/// the second turn on part of the prompt is read from the cache:
///
/// ```sh
/// OPENROUTER_API_KEY=sk-or-... cargo nextest run --run-ignored all -E 'test(caches_the_prefix_on_the_real_api)' --no-capture
/// ```
#[tokio::test]
#[ignore = "needs OPENROUTER_API_KEY and spends a few cents"]
async fn caches_the_prefix_on_the_real_api() {
    let client = Client::new(Key::from_env(KEY_VAR).expect("a key"), BASE);
    let lore = "The harbour town of Wend keeps its lanterns lit from dusk to dawn, and every ship that docks pays one copper to the lamplighters' guild. "
        .repeat(250);
    let mut messages = vec![message(
        Role::System,
        &format!("You are Zoe, a lamplighter of Wend.\n\n{lore}"),
    )];
    for (turn, line) in ["Hello, Zoe.", "What do the coppers pay for?", "Goodnight."]
        .into_iter()
        .enumerate()
    {
        messages.push(message(Role::User, line));
        let mut request = Request::new("anthropic/claude-haiku-4.5", messages.clone());
        request.sampling.max_tokens = Some(32);
        request.caching = Caching {
            at_depth: Some(0),
            system_prompt: true,
            lifetime: Lifetime::FiveMinutes,
        };
        let events = drain(&client, &request).await.expect("a reply");
        let usage = events
            .iter()
            .find_map(|event| match event {
                Event::Usage(usage) => Some(*usage),
                _ => None,
            })
            .expect("the usage");
        println!(
            "turn {}: {} prompt tokens, {} cached, {} uncached",
            turn + 1,
            usage.prompt,
            usage.cached,
            usage.uncached()
        );
        if turn > 0 {
            assert!(
                usage.cached > 0,
                "turn {} read nothing from the cache",
                turn + 1
            );
        }
        let reply: String = events
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        messages.push(message(Role::Assistant, &reply));
    }
}

/// A system message after the history belongs to the user's run it follows, as
/// Claude's own API takes it, so the next turn finds the mark of the one before
/// on the same message.
#[tokio::test]
async fn system_messages_after_the_history_do_not_move_the_marks() {
    let turn = |exchanges: usize, notes: &[&str]| {
        let mut messages = vec![message(Role::System, "You are Zoe.")];
        for at in 0..exchanges {
            messages.push(message(Role::User, &format!("u{at}")));
            messages.push(message(Role::Assistant, &format!("a{at}")));
        }
        messages.push(message(Role::User, &format!("u{exchanges}")));
        messages.extend(notes.iter().map(|note| message(Role::System, note)));
        messages
    };
    let marks = async |messages: Vec<Message>| {
        let fake = Fake::start(Answer::Stream(vec![DONE.to_owned()])).await;
        let mut request = Request::new("anthropic/claude-sonnet-4.5", messages);
        request.caching = Caching {
            at_depth: Some(2),
            ..Caching::default()
        };
        drain(&fake.client(), &request).await.expect("a reply");
        let body: Value = serde_json::from_str(&fake.body()).expect("a JSON body");
        body["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .filter_map(|message| message["content"][0]["text"].as_str())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };

    for notes in [&[][..], &["Stay in character."], &["Lore.", "Stay."]] {
        assert_eq!(marks(turn(3, notes)).await, ["u1", "u2"], "{notes:?}");
        assert_eq!(marks(turn(4, notes)).await, ["u2", "u3"], "{notes:?}");
    }
}
