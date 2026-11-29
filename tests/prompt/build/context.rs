//! Filling the macro context from a card, a persona and a chat.

use serde_json::{Map, Value, json};
use taverne::format::card::Card;
use taverne::format::chat::Chat;
use taverne::prompt::build::context::Inputs;
use taverne::prompt::macros::context::Clock;
use taverne::prompt::macros::engine::evaluate;
use taverne::store::settings::personas::{Persona, Position, Role};

/// A chat whose header carries the two numbers the macros read, and whose
/// messages carry a `send_date`, a swipe and a hidden note.
const CHAT: &str = concat!(
    r#"{"user_name":"Ada","character_name":"Zoe","chat_metadata":{"#,
    r#""pick_reroll_seed":9,"lastInContextMessageId":1,"#,
    r#""variables":{"mood":"calm"}}}"#,
    "\n",
    r#"{"name":"Ada","is_user":true,"mes":"Hello.","send_date":1764000000000}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"mes":"Hi.","swipes":["Hi.","Hello back."],"swipe_id":1}"#,
    "\n",
    r#"{"name":"Zoe","is_user":false,"is_system":true,"mes":"A note."}"#,
);

fn card() -> Card {
    Card {
        name: "Zoe".to_owned(),
        description: "  A surveyor.\n".to_owned(),
        personality: "Dry.".to_owned(),
        scenario: "A flooded hall.".to_owned(),
        mes_example: "<START>\nAda: Hi.\nZoe: Hello.".to_owned(),
        system_prompt: "Stay in character.".to_owned(),
        post_history_instructions: "Keep it short.".to_owned(),
        character_version: "1.2".to_owned(),
        ..Card::default()
    }
}

fn persona() -> Persona {
    Persona {
        avatar: "ada.png".to_owned(),
        name: "Ada".to_owned(),
        description: "A surveyor's apprentice.".to_owned(),
        position: Position::InPrompt,
        depth: 4,
        role: Role::System,
        lorebook: String::new(),
        title: String::new(),
    }
}

fn inputs<'a>(card: &'a Card, persona: &'a Persona, chat: &'a Chat) -> Inputs<'a> {
    Inputs {
        card: Some(card),
        persona: Some(persona),
        chat: Some(chat),
        chat_id: "Zoe - 2026-11-29",
        clock: Clock {
            now: 1_764_000_060_000,
            offset: 60,
        },
        random_seed: 42,
        model: "openai/gpt-4o",
        input: "What now?",
    }
}

#[test]
fn the_card_and_the_persona_fill_the_names_and_the_fields() {
    let (card, persona, chat) = (card(), persona(), Chat::parse(CHAT));
    let context = inputs(&card, &persona, &chat).context();

    assert_eq!(
        [
            context.user.as_str(),
            context.char.as_str(),
            context.group.as_str(),
            context.description.as_str(),
            context.personality.as_str(),
            context.scenario.as_str(),
            context.persona.as_str(),
            context.char_prompt.as_str(),
            context.char_instruction.as_str(),
            context.char_version.as_str(),
        ],
        [
            "Ada",
            "Zoe",
            "Zoe",
            "A surveyor.",
            "Dry.",
            "A flooded hall.",
            "A surveyor's apprentice.",
            "Stay in character.",
            "Keep it short.",
            "1.2",
        ]
    );
}

/// The clock, the seeds and the chat's id are what the time, `{{pick}}` and
/// `{{random}}` macros read, and nothing else fills them.
#[test]
fn the_turn_fills_the_clock_the_seeds_and_the_chat_id() {
    let (card, persona, chat) = (card(), persona(), Chat::parse(CHAT));
    let context = inputs(&card, &persona, &chat).context();

    assert_eq!(context.clock.now, 1_764_000_060_000);
    assert_eq!(context.clock.offset, 60);
    assert_eq!(context.chat_id, "Zoe - 2026-11-29");
    assert_eq!(context.pick_reroll_seed, 9);
    assert_eq!(context.random_seed, 42);
    assert_eq!(context.first_included_message_id, Some(1));
    assert_eq!(context.model, "openai/gpt-4o");
    assert_eq!(context.input, "What now?");
}

/// What the message macros read: who sent it, whether it is hidden, when it
/// was sent, and which swipe is shown.
#[test]
fn the_chat_fills_the_messages_the_macros_read() {
    let (card, persona, chat) = (card(), persona(), Chat::parse(CHAT));
    let context = inputs(&card, &persona, &chat).context();

    let flags: Vec<(bool, bool)> = context
        .messages
        .iter()
        .map(|message| (message.is_user, message.is_system))
        .collect();
    assert_eq!(flags, [(true, false), (false, false), (false, true)]);
    assert_eq!(context.messages[0].send_date, Some(1_764_000_000_000));
    assert_eq!(
        context.messages[1].swipes.as_deref(),
        Some(["Hi.".to_owned(), "Hello back.".to_owned()].as_slice())
    );
    assert_eq!(context.messages[1].swipe_id, Some(1));
    assert_eq!(context.messages[0].swipes, None);
    assert_eq!(
        evaluate("{{lastMessage}}", &context, &mut Default::default()),
        "A note."
    );
}

/// A chat with no character and no persona still builds a context, because a
/// prompt can be asked for before either is chosen.
#[test]
fn nothing_chosen_fills_an_empty_context() {
    let context = Inputs {
        card: None,
        persona: None,
        chat: None,
        chat_id: "",
        clock: Clock::default(),
        random_seed: 0,
        model: "",
        input: "",
    }
    .context();

    assert_eq!(context.char, "");
    assert_eq!(context.user, "");
    assert_eq!(context.messages, Vec::new());
    assert_eq!(context.first_included_message_id, None);
    assert_eq!(context.pick_reroll_seed, 0);
}

/// The two stores a `{{setvar}}` writes: the chat's own, read from its header,
/// and the global one the caller reads from `settings.json`. Saving them back
/// is the caller's, so this walks the whole way round.
#[test]
fn the_variables_load_from_the_chat_and_the_settings_and_save_back() {
    let (card, persona) = (card(), persona());
    let mut chat = Chat::parse(CHAT);
    let global: Map<String, Value> = [("turns".to_owned(), json!(3))].into_iter().collect();

    let mut variables = {
        let inputs = inputs(&card, &persona, &chat);
        let mut variables = inputs.variables(Some(&global));
        let context = inputs.context();
        assert_eq!(
            evaluate(
                "{{getvar::mood}}/{{getglobalvar::turns}}",
                &context,
                &mut variables
            ),
            "calm/3"
        );
        evaluate(
            "{{setvar::mood::wary}}{{incglobalvar::turns}}",
            &context,
            &mut variables,
        );
        variables
    };

    let saved: Map<String, Value> = variables.global().clone();
    assert_eq!(variables.chat().get("mood"), Some(&json!("wary")));
    assert_eq!(saved.get("turns"), Some(&json!(4)));

    assert!(chat.set_variables(&std::mem::take(&mut variables).chat().clone()));
    assert!(
        chat.render().contains(r#""variables":{"mood":"wary"}"#),
        "{}",
        chat.render()
    );
    assert_eq!(
        Chat::parse(&chat.render())
            .header()
            .and_then(|header| header.variables())
            .and_then(|found| found.get("mood").cloned()),
        Some(json!("wary"))
    );
}
