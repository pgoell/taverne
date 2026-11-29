use super::{Def, INTEGER, Lookup};

/// The names, the character card's fields and the device, which is what
/// SillyTavern's env object carried and what the legacy engine substituted in
/// one pass of its own.
pub(super) const DEFS: &[Def] = &[
    Def {
        names: &["user"],
        look_up: |call| Some(call.context.user.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["char"],
        look_up: |call| Some(call.context.char.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["group", "charIfNotGroup"],
        look_up: |call| Some(call.context.group.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["groupNotMuted"],
        look_up: |call| Some(call.context.group_not_muted.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["notChar"],
        look_up: |call| Some(call.context.not_char.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charPrompt"],
        look_up: |call| Some(call.context.char_prompt.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charInstruction", "charJailbreak"],
        look_up: |call| Some(call.context.char_instruction.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charDescription", "description"],
        look_up: |call| Some(call.context.description.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charPersonality", "personality"],
        look_up: |call| Some(call.context.personality.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charScenario", "scenario"],
        look_up: |call| Some(call.context.scenario.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["persona"],
        look_up: |call| Some(call.context.persona.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["mesExamplesRaw"],
        look_up: |call| Some(call.context.mes_examples.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["mesExamples"],
        look_up: |call| Some(call.context.mes_examples.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charDepthPrompt"],
        look_up: |call| Some(call.context.char_depth_prompt.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charCreatorNotes", "creatorNotes"],
        look_up: |call| Some(call.context.creator_notes.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["charFirstMessage", "greeting"],
        args: INTEGER,
        look_up: greeting,
        ..Def::PLAIN
    },
    Def {
        names: &["charVersion", "version", "char_version"],
        look_up: |call| Some(call.context.char_version.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["model"],
        look_up: |call| Some(call.context.model.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["original"],
        look_up: original,
        ..Def::PLAIN
    },
    Def {
        names: &["isMobile"],
        look_up: |call| Some(call.context.is_mobile.to_string()),
        ..Def::PLAIN
    },
];

/// `{{greeting}}` and `{{greeting::2}}`: the card's first message, or the
/// alternate greeting at that place counted from one. A place the card does not
/// hold is empty.
fn greeting(call: &mut Lookup) -> Option<String> {
    let index = match call.args.first() {
        None => 0,
        Some(arg) => arg.trim().parse::<i64>().ok()?,
    };
    if index == 0 {
        return Some(call.context.first_message.clone());
    }
    let place = usize::try_from(index - 1).ok();
    Some(
        place
            .and_then(|place| call.context.alternate_greetings.get(place))
            .cloned()
            .unwrap_or_default(),
    )
}

/// `{{original}}`, which the first call of a run consumes.
fn original(call: &mut Lookup) -> Option<String> {
    let value = call.context.original.as_ref()?;
    if call.original_used.replace(true) {
        return Some(String::new());
    }
    Some(value.clone())
}
