use super::{Def, Lookup, TEXT};

/// What the chat holds, which the legacy engine read after its env object.
pub(super) const DEFS: &[Def] = &[
    Def {
        names: &["lastMessage"],
        look_up: |call| Some(call.context.last_message()),
        ..Def::PLAIN
    },
    Def {
        names: &["lastMessageId"],
        look_up: |call| Some(call.context.last_message_id()),
        ..Def::PLAIN
    },
    Def {
        names: &["lastUserMessage"],
        look_up: |call| Some(call.context.last_user_message()),
        ..Def::PLAIN
    },
    Def {
        names: &["lastCharMessage"],
        look_up: |call| Some(call.context.last_char_message()),
        ..Def::PLAIN
    },
    Def {
        names: &["firstIncludedMessageId"],
        look_up: |call| Some(call.context.first_included_id()),
        ..Def::PLAIN
    },
    Def {
        names: &["firstDisplayedMessageId"],
        look_up: |call| Some(call.context.first_displayed_id()),
        ..Def::PLAIN
    },
    Def {
        names: &["lastSwipeId"],
        look_up: |call| Some(call.context.last_swipe_id()),
        ..Def::PLAIN
    },
    Def {
        names: &["currentSwipeId"],
        look_up: |call| Some(call.context.current_swipe_id()),
        ..Def::PLAIN
    },
    Def {
        names: &["allChatRange"],
        look_up: |call| Some(call.context.all_chat_range()),
        ..Def::PLAIN
    },
];

/// What the running program holds, from `state-macros.js` and from the summary
/// SillyTavern's own memory extension registers.
pub(super) const STATE: &[Def] = &[
    Def {
        names: &["lastGenerationType"],
        look_up: |call| Some(call.context.last_generation_type.clone()),
        ..Def::PLAIN
    },
    Def {
        names: &["hasExtension"],
        min_args: 1,
        args: TEXT,
        look_up: has_extension,
        ..Def::PLAIN
    },
    Def {
        names: &["summary"],
        look_up: |call| Some(call.context.summary.clone()),
        ..Def::PLAIN
    },
];

/// `{{hasExtension::name}}`. An extension nobody turned on, and one that is not
/// installed at all, both read as `false`.
fn has_extension(call: &mut Lookup) -> Option<String> {
    let wanted = call.arg(0);
    let on = call
        .context
        .extensions
        .iter()
        .any(|name| name.eq_ignore_ascii_case(wanted));
    Some(on.to_string())
}
