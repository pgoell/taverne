use super::super::clock;
use super::{Def, Lookup, TEXT, TWO_TEXTS};

/// The clock, which the legacy engine read after its env object.
pub(super) const DEFS: &[Def] = &[
    Def {
        names: &["time"],
        args: TEXT,
        look_up: time,
        ..Def::PLAIN
    },
    Def {
        names: &["date"],
        look_up: |call| Some(clock::write(call.context.clock, "LL")),
        ..Def::PLAIN
    },
    Def {
        names: &["weekday"],
        look_up: |call| Some(clock::write(call.context.clock, "dddd")),
        ..Def::PLAIN
    },
    Def {
        names: &["isotime"],
        look_up: |call| Some(clock::write(call.context.clock, "HH:mm")),
        ..Def::PLAIN
    },
    Def {
        names: &["isodate"],
        look_up: |call| Some(clock::write(call.context.clock, "YYYY-MM-DD")),
        ..Def::PLAIN
    },
    Def {
        names: &["datetimeformat"],
        min_args: 1,
        args: TEXT,
        look_up: |call| Some(clock::write(call.context.clock, call.arg(0))),
        ..Def::PLAIN
    },
    Def {
        names: &["timeDiff"],
        min_args: 2,
        args: TWO_TEXTS,
        look_up: time_diff,
        ..Def::PLAIN
    },
    Def {
        names: &["idleDuration", "idle_duration"],
        look_up: idle_duration,
        ..Def::PLAIN
    },
];

/// `{{time}}` and `{{time::UTC+2}}`. An offset the macro cannot read leaves the
/// clock where it is, as SillyTavern's own pattern does.
fn time(call: &mut Lookup) -> Option<String> {
    let clock = clock::utc_offset(call.arg(0)).map_or(call.context.clock, |offset| {
        clock::at(call.context.clock, offset)
    });
    Some(clock::write(clock, "LT"))
}

/// `{{timeDiff::left::right}}`, in either order, which is why the words carry
/// `in` or `ago` rather than a sign.
fn time_diff(call: &mut Lookup) -> Option<String> {
    let clock = call.context.clock;
    let left = clock::instant(call.arg(0), clock);
    let right = clock::instant(call.arg(1), clock);
    let Some((left, right)) = left.zip(right) else {
        return Some(clock::INVALID.to_owned());
    };
    Some(clock::span(left - right, true))
}

/// `{{idle_duration}}`: how long the persona had been quiet when it last wrote.
fn idle_duration(call: &mut Lookup) -> Option<String> {
    let Some(sent) = call.context.idle_since() else {
        return Some("just now".to_owned());
    };
    Some(clock::span(call.context.clock.now - sent, false))
}
