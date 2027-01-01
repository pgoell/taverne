use taverne::format::card::DepthPrompt;
use taverne::prompt::injection::note::{CharaNote, CharaPlace, Note};
use taverne::prompt::injection::prompts::{
    AUTHORS_NOTE, DEPTH_PROMPT, Message, PERSONA_DESCRIPTION, Place, Prompts, splice,
};
use taverne::prompt::injection::sources::Sources;
use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::template::instruct::Role as Speaks;
use taverne::prompt::world_info::activation::{Activated, Active, DepthGroup};
use taverne::prompt::world_info::book;
use taverne::store::settings::personas::{Persona, Position, Role};

use super::{context, persona};

fn note(place: Place, depth: i64, role: Role) -> Note {
    Note {
        text: "Stay in the hall.".to_owned(),
        interval: 1,
        place,
        depth,
        role,
    }
}

fn entry(content: &str) -> Active {
    Active {
        book: "lore".to_owned(),
        uid: 1,
        content: content.to_owned(),
    }
}

fn sources<'a>(note: &'a Note, persona: Option<&'a Persona>) -> Sources<'a> {
    Sources {
        summary: None,
        note,
        chara_note: None,
        depth_prompt: None,
        member_depth_prompts: &[],
        persona,
        world_info: None,
        user_messages: 2,
    }
}

/// A chat of four messages, oldest first.
fn chat() -> Vec<Message> {
    let turn = |role: Speaks, name: &str, text: &str| Message {
        role,
        name: name.to_owned(),
        text: text.to_owned(),
        injected: false,
    };
    vec![
        turn(Speaks::Assistant, "Zoe", "one"),
        turn(Speaks::User, "Ada", "two"),
        turn(Speaks::Assistant, "Zoe", "three"),
        turn(Speaks::User, "Ada", "four"),
    ]
}

/// The texts of a spliced chat, so a case reads as the order it expects.
fn texts(prompts: &Prompts) -> Vec<String> {
    splice(
        prompts,
        &chat(),
        &context(),
        &mut Variables::new(None, None),
        false,
    )
    .into_iter()
    .map(|message| message.text)
    .collect()
}

#[test]
fn the_note_goes_only_where_its_position_says() {
    let places = [
        Place::BeforePrompt,
        Place::InPrompt,
        Place::InChat,
        Place::None,
        Place::Other(6),
    ];
    let mut wrong = Vec::new();
    for place in places {
        let note = note(place, 1, Role::System);
        let raised = sources(&note, None).gather();
        let found = [
            raised.text(
                Place::BeforePrompt,
                &context(),
                &mut Variables::new(None, None),
            ),
            raised.text(Place::InPrompt, &context(), &mut Variables::new(None, None)),
            raised.at_depth(1, Role::System, &context(), &mut Variables::new(None, None)),
        ];
        let want = match place {
            Place::BeforePrompt => [note.text.as_str(), "", ""],
            Place::InPrompt => ["", note.text.as_str(), ""],
            Place::InChat => ["", "", note.text.as_str()],
            _ => ["", "", ""],
        };
        if found != want.map(str::to_owned) {
            wrong.push(format!("{place:?}: want {want:?}, got {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Depth zero goes below the newest message, one above it, and a depth past
/// the chat goes above all of it.
#[test]
fn the_note_goes_in_at_its_depth() {
    let mut wrong = Vec::new();
    let table = [
        (0, ["one", "two", "three", "four", "note"]),
        (1, ["one", "two", "three", "note", "four"]),
        (3, ["one", "note", "two", "three", "four"]),
        (4, ["note", "one", "two", "three", "four"]),
        (9, ["note", "one", "two", "three", "four"]),
    ];
    for (depth, want) in table {
        let mut note = note(Place::InChat, depth, Role::System);
        note.text = "note".to_owned();
        let found = texts(&sources(&note, None).gather());
        if found != want.map(str::to_owned) {
            wrong.push(format!("depth {depth}: want {want:?}, got {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `doChatInject` pushes the three roles of one depth in the order system,
/// user, assistant, and reverses the chat afterwards, so the system one ends
/// up closest to the turn the model answers.
#[test]
fn the_three_roles_of_one_depth_go_in_with_the_system_one_last() {
    let mut raised = Prompts::default();
    raised.set(AUTHORS_NOTE, "as system", Place::InChat, 1, Role::System);
    raised.set(
        DEPTH_PROMPT,
        "as assistant",
        Place::InChat,
        1,
        Role::Assistant,
    );
    raised.set(PERSONA_DESCRIPTION, "as user", Place::InChat, 1, Role::User);
    assert_eq!(
        texts(&raised),
        [
            "one",
            "two",
            "three",
            "as assistant",
            "as user",
            "as system",
            "four",
        ]
    );
}

/// The keys sort the prompts of one depth and role, and the author's note's
/// key is numbered so that it sorts above the rest.
#[test]
fn the_author_s_note_sorts_above_the_other_prompts_at_one_depth() {
    let mut raised = Prompts::default();
    raised.set(
        "customDepthWI_1_0",
        "the lore",
        Place::InChat,
        1,
        Role::System,
    );
    raised.set(
        PERSONA_DESCRIPTION,
        "the persona",
        Place::InChat,
        1,
        Role::System,
    );
    raised.set(DEPTH_PROMPT, "the card", Place::InChat, 1, Role::System);
    raised.set(AUTHORS_NOTE, "the note", Place::InChat, 1, Role::System);
    assert_eq!(
        raised.at_depth(1, Role::System, &context(), &mut Variables::new(None, None)),
        "the note\nthe card\nthe persona\nthe lore"
    );
}

#[test]
fn a_role_taverne_knows_no_name_for_keeps_the_note_out_of_the_chat() {
    let note = note(Place::InChat, 1, Role::Other(7));
    let raised = sources(&note, None).gather();
    assert_eq!(texts(&raised), ["one", "two", "three", "four"]);
}

/// `addPersonaDescriptionExtensionPrompt` writes the description above or
/// below the note's own text and raises no prompt of its own for either.
#[test]
fn the_persona_description_wraps_the_note_at_the_top_and_at_the_bottom() {
    let note = note(Place::InChat, 1, Role::System);
    let top = persona("Ada surveys.", Position::TopAuthorsNote, 2, Role::System);
    let bottom = persona("Ada surveys.", Position::BottomAuthorsNote, 2, Role::System);
    let text = |who: &Persona| {
        sources(&note, Some(who)).gather().at_depth(
            1,
            Role::System,
            &context(),
            &mut Variables::new(None, None),
        )
    };
    assert_eq!(text(&top), "Ada surveys.\nStay in the hall.");
    assert_eq!(text(&bottom), "Stay in the hall.\nAda surveys.");
}

#[test]
fn the_persona_description_goes_in_at_its_own_depth_and_role() {
    let note = note(Place::None, 4, Role::System);
    let who = persona("Ada surveys.", Position::AtDepth, 2, Role::User);
    let raised = sources(&note, Some(&who)).gather();
    assert_eq!(
        raised.at_depth(2, Role::User, &context(), &mut Variables::new(None, None)),
        "Ada surveys."
    );
    assert_eq!(
        texts(&raised),
        ["one", "two", "Ada surveys.", "three", "four"]
    );
}

/// A persona whose description goes in the story string's `{{persona}}`, or
/// nowhere, raises no prompt at all.
#[test]
fn a_persona_in_the_prompt_or_nowhere_raises_nothing() {
    let note = note(Place::None, 4, Role::System);
    for position in [Position::InPrompt, Position::Nowhere, Position::AfterChar] {
        let who = persona("Ada surveys.", position, 2, Role::User);
        let raised = sources(&note, Some(&who)).gather();
        assert_eq!(raised.get(PERSONA_DESCRIPTION), None, "{position:?}");
    }
}

/// `getWorldInfoPrompt` writes the `ANTop` and `ANBottom` entries around the
/// note's own text, newest entry first, and takes the newline the join leaves
/// at each end back off.
#[test]
fn the_world_info_entries_around_the_note_wrap_its_text() {
    let note = note(Place::InChat, 1, Role::System);
    let activated = Activated {
        an_top: vec![entry("above one"), entry("above two")],
        an_bottom: vec![entry("below")],
        ..Activated::default()
    };
    let raised = Sources {
        world_info: Some(&activated),
        ..sources(&note, None)
    }
    .gather();
    assert_eq!(
        raised.at_depth(1, Role::System, &context(), &mut Variables::new(None, None)),
        "above one\nabove two\nStay in the hall.\nbelow"
    );
}

#[test]
fn the_world_info_entries_at_a_depth_go_in_as_their_own_prompt() {
    let note = note(Place::None, 4, Role::System);
    let activated = Activated {
        at_depth: vec![DepthGroup {
            depth: 2,
            role: book::Role::Assistant,
            entries: vec![entry("the hall is flooded"), entry("the gate is shut")],
        }],
        ..Activated::default()
    };
    let raised = Sources {
        world_info: Some(&activated),
        ..sources(&note, None)
    }
    .gather();
    assert_eq!(
        raised.at_depth(
            2,
            Role::Assistant,
            &context(),
            &mut Variables::new(None, None)
        ),
        "the hall is flooded\nthe gate is shut"
    );
}

/// Both wrappers hang off the note's own prompt, so a turn the interval skips
/// drops them with it.
#[test]
fn nothing_goes_around_the_note_on_a_turn_its_interval_skips() {
    let mut note = note(Place::InChat, 1, Role::System);
    note.interval = 3;
    let who = persona("Ada surveys.", Position::TopAuthorsNote, 2, Role::System);
    let activated = Activated {
        an_top: vec![entry("above")],
        ..Activated::default()
    };
    let raised = Sources {
        world_info: Some(&activated),
        ..sources(&note, Some(&who))
    }
    .gather();
    assert_eq!(raised.get(AUTHORS_NOTE), None);
    assert_eq!(texts(&raised), ["one", "two", "three", "four"]);
}

/// `getExtensionPromptRoleByName` reads the card's `depth_prompt.role`, and a
/// name it knows none of reads as the system's turn.
#[test]
fn the_cards_depth_prompt_goes_in_as_the_role_it_names() {
    let note = note(Place::None, 4, Role::System);
    let mut wrong = Vec::new();
    for (name, role) in [
        ("system", Role::System),
        ("user", Role::User),
        ("assistant", Role::Assistant),
        ("narrator", Role::System),
        ("", Role::System),
    ] {
        let card = DepthPrompt {
            prompt: "  Zoe never lies.  ".to_owned(),
            depth: 3,
            role: name.to_owned(),
            ..DepthPrompt::default()
        };
        let raised = Sources {
            depth_prompt: Some(&card),
            member_depth_prompts: &[],
            ..sources(&note, None)
        }
        .gather();
        let found = raised.at_depth(3, role, &context(), &mut Variables::new(None, None));
        if found != "Zoe never lies." {
            wrong.push(format!("{name:?} as {role:?}: got {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The character's note is folded into the chat's before anything wraps it,
/// so the wrappers sit outside both.
#[test]
fn the_characters_note_is_folded_in_before_the_wrappers_go_around_it() {
    let note = note(Place::InChat, 1, Role::System);
    let chara = CharaNote {
        text: "Signed, Zoe.".to_owned(),
        used: true,
        place: CharaPlace::After,
    };
    let who = persona("Ada surveys.", Position::TopAuthorsNote, 2, Role::System);
    let activated = Activated {
        an_bottom: vec![entry("below")],
        ..Activated::default()
    };
    let raised = Sources {
        chara_note: Some(&chara),
        world_info: Some(&activated),
        ..sources(&note, Some(&who))
    }
    .gather();
    assert_eq!(
        raised.at_depth(1, Role::System, &context(), &mut Variables::new(None, None)),
        "Ada surveys.\nStay in the hall.\nSigned, Zoe.\nbelow"
    );
}

/// The macros of a prompt resolve when it is read back, not when it is raised,
/// which is where `getExtensionPrompt` calls `substituteParams`.
#[test]
fn the_macros_of_a_raised_prompt_resolve_when_it_is_read() {
    let mut note = note(Place::InChat, 1, Role::System);
    note.text = "{{user}} waits for {{char}}.".to_owned();
    let raised = sources(&note, None).gather();
    assert_eq!(
        raised.get(AUTHORS_NOTE).map(|prompt| prompt.text.as_str()),
        Some("{{user}} waits for {{char}}.")
    );
    assert_eq!(
        raised.at_depth(1, Role::System, &context(), &mut Variables::new(None, None)),
        "Ada waits for Zoe."
    );
}

/// `doChatInject` moves a depth of zero to one for a continued message, so the
/// note stays above the message the model is writing on.
#[test]
fn a_continued_message_pushes_a_depth_of_zero_up_by_one() {
    let mut note = note(Place::InChat, 0, Role::System);
    note.text = "note".to_owned();
    let raised = sources(&note, None).gather();
    let texts: Vec<String> = splice(
        &raised,
        &chat(),
        &context(),
        &mut Variables::new(None, None),
        true,
    )
    .into_iter()
    .map(|message| message.text)
    .collect();
    assert_eq!(texts, ["one", "two", "three", "note", "four"]);
}

#[test]
fn an_injected_message_says_so_and_the_chats_own_do_not() {
    let note = note(Place::InChat, 1, Role::System);
    let raised = sources(&note, None).gather();
    let injected: Vec<bool> = splice(
        &raised,
        &chat(),
        &context(),
        &mut Variables::new(None, None),
        false,
    )
    .into_iter()
    .map(|message| message.injected)
    .collect();
    assert_eq!(injected, [false, false, false, true, false]);
}
