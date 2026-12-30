use taverne::prompt::macros::context::variables::Variables;
use taverne::prompt::macros::context::{Context, Message};
use taverne::prompt::macros::engine::evaluate;

use crate::{NOW, at_offset, check_calls, fixture};

/// `{{timeDiff}}`, which carries `in` or `ago` rather than a sign. The rows
/// walk both sides of every count moment changes its words at.
const DIFFS: &[(&str, &str)] = &[
    (
        "{{timeDiff::2023-01-01 12:00:00::2023-01-01 15:00:00}}",
        "3 hours ago",
    ),
    (
        "{{timeDiff::2023-01-01 15:00:00::2023-01-01 12:00:00}}",
        "in 3 hours",
    ),
    (
        "{{timeDiff::2023-01-01T00:00:00Z::2023-01-08T00:00:00Z}}",
        "7 days ago",
    ),
    ("{{timeDiff::2024-02-29::2024-03-01}}", "a day ago"),
    (
        "{{timeDiff::2023-01-01T12:00:00+02:00::2023-01-01T12:00:00Z}}",
        "2 hours ago",
    ),
    (
        "{{timeDiff::2023-01-01 12:00:00::2023-01-01 12:00:30}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::not a date::2023-01-01 12:00:00}}",
        "Invalid date",
    ),
    ("{{timeDiff::2023-06-19::2024-06-19}}", "a year ago"),
    (
        "{{timeDiff::2023-11-14T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:20.124Z::2023-11-14T22:13:20.123Z}}",
        "in a few seconds",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:20.122Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:21.122Z::2023-11-14T22:13:20.123Z}}",
        "in a few seconds",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:19.124Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:21.123Z::2023-11-14T22:13:20.123Z}}",
        "in a few seconds",
    ),
    (
        "{{timeDiff::2023-11-14T22:13:19.123Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:04.123Z::2023-11-14T22:13:20.123Z}}",
        "in a few seconds",
    ),
    (
        "{{timeDiff::2023-11-14T22:12:36.123Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:04.622Z::2023-11-14T22:13:20.123Z}}",
        "in a few seconds",
    ),
    (
        "{{timeDiff::2023-11-14T22:12:35.624Z::2023-11-14T22:13:20.123Z}}",
        "a few seconds ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:04.623Z::2023-11-14T22:13:20.123Z}}",
        "in a minute",
    ),
    (
        "{{timeDiff::2023-11-14T22:12:35.623Z::2023-11-14T22:13:20.123Z}}",
        "a minute ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:05.123Z::2023-11-14T22:13:20.123Z}}",
        "in a minute",
    ),
    (
        "{{timeDiff::2023-11-14T22:12:35.123Z::2023-11-14T22:13:20.123Z}}",
        "a minute ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a minute",
    ),
    (
        "{{timeDiff::2023-11-14T22:12:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a minute ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:50.122Z::2023-11-14T22:13:20.123Z}}",
        "in a minute",
    ),
    (
        "{{timeDiff::2023-11-14T22:11:50.124Z::2023-11-14T22:13:20.123Z}}",
        "a minute ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:14:50.123Z::2023-11-14T22:13:20.123Z}}",
        "in 2 minutes",
    ),
    (
        "{{timeDiff::2023-11-14T22:11:50.123Z::2023-11-14T22:13:20.123Z}}",
        "2 minutes ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:57:40.123Z::2023-11-14T22:13:20.123Z}}",
        "in 44 minutes",
    ),
    (
        "{{timeDiff::2023-11-14T21:29:00.123Z::2023-11-14T22:13:20.123Z}}",
        "44 minutes ago",
    ),
    (
        "{{timeDiff::2023-11-14T22:58:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in an hour",
    ),
    (
        "{{timeDiff::2023-11-14T21:28:20.123Z::2023-11-14T22:13:20.123Z}}",
        "an hour ago",
    ),
    (
        "{{timeDiff::2023-11-14T23:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in an hour",
    ),
    (
        "{{timeDiff::2023-11-14T21:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "an hour ago",
    ),
    (
        "{{timeDiff::2023-11-14T23:43:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in 2 hours",
    ),
    (
        "{{timeDiff::2023-11-14T20:43:20.123Z::2023-11-14T22:13:20.123Z}}",
        "2 hours ago",
    ),
    (
        "{{timeDiff::2023-11-14T23:43:20.122Z::2023-11-14T22:13:20.123Z}}",
        "in an hour",
    ),
    (
        "{{timeDiff::2023-11-14T20:43:20.124Z::2023-11-14T22:13:20.123Z}}",
        "an hour ago",
    ),
    (
        "{{timeDiff::2023-11-15T20:13:20.122Z::2023-11-14T22:13:20.123Z}}",
        "in a day",
    ),
    (
        "{{timeDiff::2023-11-14T00:13:20.124Z::2023-11-14T22:13:20.123Z}}",
        "a day ago",
    ),
    (
        "{{timeDiff::2023-11-15T20:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a day",
    ),
    (
        "{{timeDiff::2023-11-14T00:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a day ago",
    ),
    (
        "{{timeDiff::2023-11-15T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a day",
    ),
    (
        "{{timeDiff::2023-11-13T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a day ago",
    ),
    (
        "{{timeDiff::2023-11-16T10:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in 2 days",
    ),
    (
        "{{timeDiff::2023-11-13T10:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "2 days ago",
    ),
    (
        "{{timeDiff::2023-12-10T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a month",
    ),
    (
        "{{timeDiff::2023-10-19T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a month ago",
    ),
    (
        "{{timeDiff::2023-12-10T22:23:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a month",
    ),
    (
        "{{timeDiff::2023-10-19T22:03:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a month ago",
    ),
    (
        "{{timeDiff::2024-10-02T01:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a year",
    ),
    (
        "{{timeDiff::2022-12-27T19:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a year ago",
    ),
    (
        "{{timeDiff::2024-10-09T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a year",
    ),
    (
        "{{timeDiff::2022-12-19T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a year ago",
    ),
    (
        "{{timeDiff::2024-11-13T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a year",
    ),
    (
        "{{timeDiff::2022-11-14T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a year ago",
    ),
    (
        "{{timeDiff::2025-05-15T10:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in a year",
    ),
    (
        "{{timeDiff::2022-05-16T10:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "a year ago",
    ),
    (
        "{{timeDiff::2025-11-13T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in 2 years",
    ),
    (
        "{{timeDiff::2021-11-14T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "2 years ago",
    ),
    (
        "{{timeDiff::2033-11-11T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "in 10 years",
    ),
    (
        "{{timeDiff::2013-11-16T22:13:20.123Z::2023-11-14T22:13:20.123Z}}",
        "10 years ago",
    ),
];

/// `{{idle_duration}}`: how long the persona had been quiet before the message
/// that answered it, in milliseconds, and the words moment puts on that span.
const IDLE: &[(i64, &str)] = &[
    (0, "a few seconds"),
    (1, "a few seconds"),
    (999, "a few seconds"),
    (1000, "a few seconds"),
    (44000, "a few seconds"),
    (44499, "a few seconds"),
    (44500, "a minute"),
    (45000, "a minute"),
    (60000, "a minute"),
    (89999, "a minute"),
    (90000, "2 minutes"),
    (2660000, "44 minutes"),
    (2700000, "an hour"),
    (3600000, "an hour"),
    (5400000, "2 hours"),
    (5399999, "an hour"),
    (79199999, "a day"),
    (79200000, "a day"),
    (86400000, "a day"),
    (129600000, "2 days"),
    (2246400000, "a month"),
    (2247000000, "a month"),
    (27831600000, "a year"),
    (28512000000, "a year"),
    (31536000000, "a year"),
    (47304000000, "a year"),
    (63072000000, "2 years"),
    (315360000000, "10 years"),
];

/// A chat the persona opened `millis` before the clock and the character
/// answered at it, which is the shape `{{idle_duration}}` measures.
fn answered(millis: i64) -> Context {
    Context {
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                send_date: Some(NOW - millis),
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                send_date: Some(NOW),
                ..Message::default()
            },
        ]
        .into(),
        ..fixture()
    }
}

#[test]
fn time_diff_puts_the_span_between_two_dates_into_words() {
    check_calls(&fixture(), DIFFS);
}

#[test]
fn idle_duration_measures_from_the_persona_message_before_the_newest() {
    let wrong: Vec<String> = IDLE
        .iter()
        .filter_map(|&(millis, want)| {
            let got = evaluate(
                "{{idle_duration}}",
                &answered(millis),
                &mut Variables::default(),
            );
            (got != want).then(|| format!("{millis} ms\n  want {want:?}\n  got  {got:?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows differ:\n{}",
        wrong.len(),
        IDLE.len(),
        wrong.join("\n")
    );
}

/// The newest message is the one being answered, so SillyTavern passes over it
/// and measures from the persona's message before it. A chat whose persona
/// wrote a second ago therefore still reads an hour.
#[test]
fn idle_duration_passes_over_the_newest_message() {
    let context = Context {
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                send_date: Some(NOW - 3_600_000),
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                send_date: Some(NOW - 1_800_000),
                ..Message::default()
            },
            Message {
                text: "Are you there?".to_owned(),
                is_user: true,
                send_date: Some(NOW - 1000),
                ..Message::default()
            },
        ]
        .into(),
        ..fixture()
    };
    check_calls(&context, &[("{{idleDuration}}", "an hour")]);
}

/// A system note is no message, so one at the end of the chat is not the
/// newest message either.
#[test]
fn idle_duration_passes_over_system_notes() {
    let context = Context {
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                send_date: Some(NOW - 3_600_000),
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                send_date: Some(NOW - 1_800_000),
                ..Message::default()
            },
            Message {
                text: "a note".to_owned(),
                is_system: true,
                send_date: Some(NOW - 1000),
                ..Message::default()
            },
        ]
        .into(),
        ..fixture()
    };
    check_calls(&context, &[("{{idle_duration}}", "an hour")]);
}

/// With no message to measure from, SillyTavern says so rather than reading
/// the epoch.
#[test]
fn an_idle_duration_with_nothing_to_measure_is_just_now() {
    let empty = Context {
        messages: Vec::new().into(),
        ..fixture()
    };
    let undated = Context {
        messages: vec![
            Message {
                text: "Hi".to_owned(),
                is_user: true,
                ..Message::default()
            },
            Message {
                text: "Hello".to_owned(),
                ..Message::default()
            },
        ]
        .into(),
        ..fixture()
    };
    check_calls(&empty, &[("{{idle_duration}}", "just now")]);
    check_calls(&undated, &[("{{idle_duration}}", "just now")]);
}

/// A date that moment's ISO 8601 parser cannot read leaves moment's own words
/// for it. SillyTavern then falls back to the browser's `Date`, which it warns
/// about itself; taverne stops at ISO 8601.
#[test]
fn a_date_that_cannot_be_read_is_invalid() {
    check_calls(
        &fixture(),
        &[
            ("{{timeDiff::never::2023-01-01}}", "Invalid date"),
            ("{{timeDiff::2023-01-01::tomorrow}}", "Invalid date"),
            ("{{timeDiff::2023-02-30::2023-01-01}}", "Invalid date"),
            (
                "{{timeDiff::2023-01-01T25:00:00::2023-01-01}}",
                "Invalid date",
            ),
            ("{{timeDiff::2023-01-01::}}", "Invalid date"),
        ],
    );
}

/// A time with no zone is read at the clock's own offset, as moment reads one
/// in the browser's zone, so the same two texts stand a different span apart
/// under a different offset.
#[test]
fn a_date_with_no_zone_follows_the_clock() {
    let call = "{{timeDiff::2023-01-01 12:00:00::2023-01-01T09:00:00Z}}";
    check_calls(&fixture(), &[(call, "in 3 hours")]);
    check_calls(&at_offset(), &[(call, "3 hours ago")]);
}

/// `{{timeDiff}}` needs both sides, and takes no more than two.
#[test]
fn time_diff_with_the_wrong_arguments_stays_in_the_text() {
    check_calls(
        &fixture(),
        &[
            ("{{timeDiff::2023-01-01}}", "{{timeDiff::2023-01-01}}"),
            ("{{idle_duration::now}}", "{{idle_duration::now}}"),
        ],
    );
}
