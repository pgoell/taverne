use serde_json::{Map, Value};

use crate::format::chat::date::Timestamp;
use crate::format::chat::message::is_truthy;

/// The keys a `SwipeInfo` carries over from the message it belongs to, in the
/// order `public/script.js` writes them.
const CARRIED: [&str; 3] = ["send_date", "gen_started", "gen_finished"];

/// Maximum length in bytes of a timestamp string copied into seeded
/// `swipe_info` entries.
const MAX_STAMP_BYTES: usize = 128;

/// Maximum number of `swipe_info` slots allocated when seeding missing
/// metadata for a message with many swipes.
const MAX_SWIPE_INFO: usize = 4096;

type Fields = Map<String, Value>;

/// Gives a message the `swipes`, `swipe_id` and `swipe_info` it is missing, as
/// `ensureSwipes` in `public/script.js` does. A user message and a small system
/// message get none, because SillyTavern does not swipe those.
pub(crate) fn ensure(fields: &mut Fields) {
    if skips_swipes(fields) {
        return;
    }
    let needs_swipes = match fields.get("swipes") {
        Some(Value::Array(items)) => items.is_empty(),
        _ => true,
    };
    if needs_swipes {
        let text = Value::String(text_of(fields));
        fields.insert("swipes".to_owned(), Value::Array(vec![text]));
    }
    if let Some(clamped) = shown_index(fields) {
        let valid_stored = fields
            .get("swipe_id")
            .and_then(Value::as_u64)
            .is_some_and(|stored| usize::try_from(stored) == Ok(clamped));
        if !valid_stored {
            fields.insert("swipe_id".to_owned(), Value::from(clamped));
        }
    }
    blank_non_strings(fields);
    fill_info(fields);
}

/// Writes the shown message back into its own swipe, as `syncMesToSwipe` in
/// `public/script.js` does. `keep_text` is that function's guard on a pristine
/// chat: it leaves `swipes` alone so a greeting's macros resolve again.
pub(crate) fn sync_from_mes(fields: &mut Fields, keep_text: bool) -> bool {
    let Some(shown) = shown_index(fields) else {
        return false;
    };
    if swipe_text(fields, shown).is_none() {
        return false;
    }
    if keep_text {
        let text = text_of(fields);
        set_swipe(fields, shown, text);
    }
    if info_of(fields, shown).is_none() {
        return false;
    }
    let carried: Vec<Option<Value>> = CARRIED
        .into_iter()
        .map(|key| fields.get(key).cloned())
        .collect();
    let extra = fields.get("extra").cloned();
    let Some(info) = info_mut(fields, shown) else {
        return false;
    };
    for (key, value) in CARRIED.into_iter().zip(carried) {
        set_or_remove(info, key, value);
    }
    set_or_remove(info, "extra", extra);
    true
}

/// Shows one swipe, as `syncSwipeToMes` in `public/script.js` does: `mes` and
/// `swipe_id` move, and `send_date`, `gen_started`, `gen_finished` and `extra`
/// come from that swipe's `swipe_info`. Unlike SillyTavern's, this changes
/// nothing when the swipe is not there.
pub(crate) fn sync_to_mes(fields: &mut Fields, swipe: usize) -> bool {
    let Some(text) = swipe_text(fields, swipe).map(str::to_owned) else {
        return false;
    };
    backfill_info(fields);
    let info = info_of(fields, swipe);
    let carried: Vec<Option<Value>> = CARRIED
        .into_iter()
        .map(|key| info.and_then(|info| info.get(key)).cloned())
        .collect();
    let extra = info
        .and_then(|info| info.get("extra"))
        .filter(|extra| !extra.is_null())
        .cloned()
        .unwrap_or_else(|| Value::Object(Fields::new()));
    fields.insert("swipe_id".to_owned(), Value::from(swipe));
    fields.insert("mes".to_owned(), Value::String(text));
    for (key, value) in CARRIED.into_iter().zip(carried) {
        set_or_remove(fields, key, value);
    }
    fields.insert("extra".to_owned(), extra);
    true
}

/// Appends a swipe and its `swipe_info`, leaving the shown swipe where it is.
/// Returns the new swipe's index.
pub(crate) fn add(fields: &mut Fields, text: &str, sent_at: Timestamp) -> Option<usize> {
    if skips_swipes(fields)
        || !fields.get("swipes").is_some_and(Value::is_array)
        || !fields.get("swipe_info").is_some_and(Value::is_array)
    {
        return None;
    }
    let mut info = Fields::new();
    info.insert("send_date".to_owned(), Value::String(sent_at.to_iso()));
    info.insert("extra".to_owned(), Value::Object(Fields::new()));
    push(fields, "swipe_info", Value::Object(info));
    push(fields, "swipes", Value::String(text.to_owned()));
    swipe_count(fields).checked_sub(1)
}

/// Takes one swipe out, shows the one `deleteSwipe` in `public/script.js`
/// picks instead, and returns it: the swipe before the one that went when an
/// earlier one went, the same one when a later one went, and the next one, or
/// the new last, when the shown swipe itself went
/// (<https://github.com/SillyTavern/SillyTavern/blob/1.19.0/public/script.js#L9339>).
/// `None` for a message holding one swipe or none, or for no such swipe, which
/// SillyTavern refuses too.
pub(crate) fn remove(fields: &mut Fields, swipe: Option<usize>) -> Option<usize> {
    let count = swipe_count(fields);
    let last = count.checked_sub(1).filter(|&last| last > 0)?;
    let shown = shown_index(fields).unwrap_or(0).min(last);
    let gone = swipe.unwrap_or(shown);
    if gone > last {
        return None;
    }
    take_out(fields, "swipes", gone);
    take_out(fields, "swipe_info", gone);
    let newly = match gone.cmp(&shown) {
        std::cmp::Ordering::Less => shown - 1,
        std::cmp::Ordering::Greater => shown,
        std::cmp::Ordering::Equal => gone.min(last - 1),
    };
    if gone == shown {
        let _shown = sync_to_mes(fields, newly);
    } else {
        fields.insert("swipe_id".to_owned(), Value::from(newly));
    }
    Some(newly)
}

/// Takes the item at `index` out of the list `key` holds, where it holds one.
fn take_out(fields: &mut Fields, key: &str, index: usize) {
    if let Some(Value::Array(items)) = fields.get_mut(key)
        && index < items.len()
    {
        items.remove(index);
    }
}

/// Writes text into the shown swipe, as editing a message does in
/// `public/script.js`.
pub(crate) fn set_shown_text(fields: &mut Fields, text: &str) {
    if let Some(shown) = shown_index(fields) {
        set_swipe(fields, shown, text.to_owned());
    }
}

fn skips_swipes(fields: &Fields) -> bool {
    fields.get("is_user").is_some_and(is_truthy)
        || fields
            .get("extra")
            .and_then(Value::as_object)
            .and_then(|extra| extra.get("isSmallSys"))
            .is_some_and(is_truthy)
}

fn blank_non_strings(fields: &mut Fields) {
    if let Some(swipes) = fields.get_mut("swipes").and_then(Value::as_array_mut) {
        for swipe in swipes.iter_mut() {
            if !swipe.is_string() {
                *swipe = Value::String(String::new());
            }
        }
    }
}

fn fill_info(fields: &mut Fields) {
    let count = swipe_count(fields).min(MAX_SWIPE_INFO);
    let seed = new_info(fields);
    let Some(info) = fields.get_mut("swipe_info").and_then(Value::as_array_mut) else {
        fields.insert("swipe_info".to_owned(), Value::Array(vec![seed; count]));
        return;
    };
    while info.len() < count {
        info.push(seed.clone());
    }
    for entry in info.iter_mut().take(count) {
        if !entry.is_object() {
            *entry = seed.clone();
        }
    }
}

/// The `swipe_info` `ensureSwipes` seeds a swipe with.
fn new_info(fields: &Fields) -> Value {
    let mut info = Fields::new();
    for key in CARRIED {
        if let Some(value) = fields.get(key).filter(|value| is_carried_stamp(value)) {
            info.insert(key.to_owned(), value.clone());
        }
    }
    info.insert("extra".to_owned(), Value::Object(Fields::new()));
    Value::Object(info)
}

/// The `swipe_info` `syncSwipeToMes` builds when a message has none, which
/// carries only `send_date`.
fn backfill_info(fields: &mut Fields) {
    if fields.get("swipe_info").is_some_and(Value::is_array) {
        return;
    }
    let count = swipe_count(fields).min(MAX_SWIPE_INFO);
    let mut seed = Fields::new();
    if let Some(date) = fields
        .get("send_date")
        .filter(|value| is_carried_stamp(value))
    {
        seed.insert("send_date".to_owned(), date.clone());
    }
    seed.insert("extra".to_owned(), Value::Object(Fields::new()));
    fields.insert(
        "swipe_info".to_owned(),
        Value::Array(vec![Value::Object(seed); count]),
    );
}

fn is_carried_stamp(value: &Value) -> bool {
    match value {
        Value::Number(_) => true,
        Value::String(text) => text.len() <= MAX_STAMP_BYTES,
        _ => false,
    }
}

/// The shown swipe index clamped into `0..swipes.len()`, matching both read
/// and edit paths even when `swipe_id` is negative, float, huge, or wrong-typed.
pub(crate) fn shown_index(fields: &Fields) -> Option<usize> {
    let last = swipe_count(fields).checked_sub(1)?;
    let clamped = match fields.get("swipe_id") {
        Some(Value::Number(number)) => {
            if let Some(signed) = number.as_i64() {
                usize::try_from(signed).unwrap_or(0).min(last)
            } else if let Some(unsigned) = number.as_u64() {
                usize::try_from(unsigned).unwrap_or(last).min(last)
            } else if let Some(float) = number.as_f64() {
                if float <= 0.0 || !float.is_finite() {
                    0
                } else {
                    (float.trunc() as usize).min(last)
                }
            } else {
                0
            }
        }
        _ => 0,
    };
    Some(clamped)
}

fn swipe_count(fields: &Fields) -> usize {
    fields
        .get("swipes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

fn swipe_text(fields: &Fields, index: usize) -> Option<&str> {
    fields.get("swipes")?.as_array()?.get(index)?.as_str()
}

fn info_of(fields: &Fields, index: usize) -> Option<&Fields> {
    fields
        .get("swipe_info")?
        .as_array()?
        .get(index)?
        .as_object()
}

fn info_mut(fields: &mut Fields, index: usize) -> Option<&mut Fields> {
    fields
        .get_mut("swipe_info")?
        .as_array_mut()?
        .get_mut(index)?
        .as_object_mut()
}

fn text_of(fields: &Fields) -> String {
    fields
        .get("mes")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn set_swipe(fields: &mut Fields, index: usize, text: String) {
    if let Some(slot) = fields
        .get_mut("swipes")
        .and_then(Value::as_array_mut)
        .and_then(|swipes| swipes.get_mut(index))
    {
        *slot = Value::String(text);
    }
}

fn push(fields: &mut Fields, key: &str, value: Value) {
    if let Some(list) = fields.get_mut(key).and_then(Value::as_array_mut) {
        list.push(value);
    }
}

/// Mirrors a JavaScript assignment of a possibly absent value: `undefined`
/// drops the key, and the keys that stay keep their place in the file.
fn set_or_remove(fields: &mut Fields, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            fields.insert(key.to_owned(), value);
        }
        None => {
            fields.shift_remove(key);
        }
    }
}
