use crate::{at_offset, check_calls, fixture};

/// The macros that stand for one fixed moment.js format, with the output
/// SillyTavern 1.19.0 gives for the clock under UTC.
const MACROS: &[(&str, &str)] = &[
    ("{{time}}", "10:13 PM"),
    ("{{date}}", "November 14, 2023"),
    ("{{weekday}}", "Tuesday"),
    ("{{isotime}}", "22:13"),
    ("{{isodate}}", "2023-11-14"),
];

/// Every format token taverne reads, with what moment 2.30.1 writes for it.
const FORMATS: &[(&str, &str)] = &[
    ("{{datetimeformat::LT}}", "10:13 PM"),
    ("{{datetimeformat::LTS}}", "10:13:20 PM"),
    ("{{datetimeformat::L}}", "11/14/2023"),
    ("{{datetimeformat::LL}}", "November 14, 2023"),
    ("{{datetimeformat::LLL}}", "November 14, 2023 10:13 PM"),
    (
        "{{datetimeformat::LLLL}}",
        "Tuesday, November 14, 2023 10:13 PM",
    ),
    ("{{datetimeformat::dddd}}", "Tuesday"),
    ("{{datetimeformat::HH:mm}}", "22:13"),
    ("{{datetimeformat::YYYY-MM-DD}}", "2023-11-14"),
    (
        "{{datetimeformat::YYYY-MM-DD HH:mm:ss}}",
        "2023-11-14 22:13:20",
    ),
    ("{{datetimeformat::YY/M/D}}", "23/11/14"),
    ("{{datetimeformat::MMMM D, YYYY}}", "November 14, 2023"),
    ("{{datetimeformat::MMM Do YY}}", "Nov 14th 23"),
    ("{{datetimeformat::ddd}}", "Tue"),
    ("{{datetimeformat::h:mm a}}", "10:13 pm"),
    ("{{datetimeformat::hh:mm:ss.SSS A}}", "10:13:20.123 PM"),
    (
        "{{datetimeformat::dddd, MMMM Do YYYY, h:mm:ss a}}",
        "Tuesday, November 14th 2023, 10:13:20 pm",
    ),
    ("{{datetimeformat::X}}", "1700000000"),
    ("{{datetimeformat::x}}", "1700000000123"),
    ("{{datetimeformat::Z}}", "+00:00"),
    ("{{datetimeformat::ZZ}}", "+0000"),
    (
        "{{datetimeformat::[on] YYYY [at] HH:mm}}",
        "on 2023 at 22:13",
    ),
    (
        "{{datetimeformat::D/M/YYYY, H:m:s}}",
        "14/11/2023, 22:13:20",
    ),
    ("{{datetimeformat::A}}", "PM"),
    ("{{datetimeformat::a}}", "pm"),
    ("{{datetimeformat::d}}", "2"),
    ("{{datetimeformat::M}}", "11"),
    ("{{datetimeformat::D}}", "14"),
    ("{{datetimeformat::H}}", "22"),
    ("{{datetimeformat::m}}", "13"),
    ("{{datetimeformat::s}}", "20"),
    ("{{datetimeformat::SSS}}", "123"),
];

/// The same tokens at +05:30, where the offset carries the hour over midnight
/// and the day, weekday and month with it.
const FORMATS_AT_OFFSET: &[(&str, &str)] = &[
    ("{{datetimeformat::LT}}", "3:43 AM"),
    ("{{datetimeformat::LTS}}", "3:43:20 AM"),
    ("{{datetimeformat::L}}", "11/15/2023"),
    ("{{datetimeformat::LL}}", "November 15, 2023"),
    ("{{datetimeformat::LLL}}", "November 15, 2023 3:43 AM"),
    (
        "{{datetimeformat::LLLL}}",
        "Wednesday, November 15, 2023 3:43 AM",
    ),
    ("{{datetimeformat::dddd}}", "Wednesday"),
    ("{{datetimeformat::HH:mm}}", "03:43"),
    ("{{datetimeformat::YYYY-MM-DD}}", "2023-11-15"),
    (
        "{{datetimeformat::YYYY-MM-DD HH:mm:ss}}",
        "2023-11-15 03:43:20",
    ),
    ("{{datetimeformat::YY/M/D}}", "23/11/15"),
    ("{{datetimeformat::MMMM D, YYYY}}", "November 15, 2023"),
    ("{{datetimeformat::MMM Do YY}}", "Nov 15th 23"),
    ("{{datetimeformat::ddd}}", "Wed"),
    ("{{datetimeformat::h:mm a}}", "3:43 am"),
    ("{{datetimeformat::hh:mm:ss.SSS A}}", "03:43:20.123 AM"),
    (
        "{{datetimeformat::dddd, MMMM Do YYYY, h:mm:ss a}}",
        "Wednesday, November 15th 2023, 3:43:20 am",
    ),
    ("{{datetimeformat::X}}", "1700000000"),
    ("{{datetimeformat::x}}", "1700000000123"),
    ("{{datetimeformat::Z}}", "+05:30"),
    ("{{datetimeformat::ZZ}}", "+0530"),
    (
        "{{datetimeformat::[on] YYYY [at] HH:mm}}",
        "on 2023 at 03:43",
    ),
    ("{{datetimeformat::D/M/YYYY, H:m:s}}", "15/11/2023, 3:43:20"),
    ("{{datetimeformat::A}}", "AM"),
    ("{{datetimeformat::a}}", "am"),
    ("{{datetimeformat::d}}", "3"),
    ("{{datetimeformat::M}}", "11"),
    ("{{datetimeformat::D}}", "15"),
    ("{{datetimeformat::H}}", "3"),
    ("{{datetimeformat::m}}", "43"),
    ("{{datetimeformat::s}}", "20"),
    ("{{datetimeformat::SSS}}", "123"),
];

/// `{{time::UTC±(offset)}}`. moment's `utcOffset` reads a number under 16 as
/// hours and everything else as minutes, which is why `UTC+15` moves the clock
/// by fifteen hours and `UTC+16` by sixteen minutes.
const OFFSETS: &[(&str, &str)] = &[
    ("{{time::UTC+0}}", "10:13 PM"),
    ("{{time::UTC+2}}", "12:13 AM"),
    ("{{time::UTC-7}}", "3:13 PM"),
    ("{{time::UTC+30}}", "10:43 PM"),
    ("{{time::UTC-90}}", "8:43 PM"),
    ("{{time::UTC+15}}", "1:13 PM"),
    ("{{time::UTC-15}}", "7:13 AM"),
    ("{{time::UTC+16}}", "10:29 PM"),
];

#[test]
fn every_time_macro_reads_the_clock() {
    check_calls(&fixture(), MACROS);
}

#[test]
fn the_format_tokens_write_what_moment_writes() {
    check_calls(&fixture(), FORMATS);
    check_calls(&at_offset(), FORMATS_AT_OFFSET);
}

#[test]
fn a_utc_offset_moves_the_clock() {
    check_calls(&fixture(), OFFSETS);
}

/// SillyTavern rewrites `{{time_UTC-7}}` into `{{time::UTC-7}}` before it
/// parses anything, and the rewrite keeps the case it found. The macro's own
/// pattern wants an upper-case `UTC`, so the lower-case spelling arrives as an
/// offset it cannot read and answers the local time.
#[test]
fn the_legacy_time_utc_macro_is_the_time_macro() {
    check_calls(
        &fixture(),
        &[
            ("{{time_UTC-7}}", "3:13 PM"),
            ("{{time_utc-7}}", "10:13 PM"),
            ("{{time_UTC}}", "{{time_UTC}}"),
            ("{{time_UTC-7 }}", "{{time_UTC-7 }}"),
            ("{{time::UTC}}", "10:13 PM"),
            ("{{time::nonsense}}", "10:13 PM"),
        ],
    );
}

/// Text in brackets goes out as it stands, and so does a character that is no
/// token, which is how a pattern carries words of its own. An empty pattern
/// leaves moment's own `defaultFormat`.
#[test]
fn a_format_carries_text_of_its_own() {
    check_calls(
        &fixture(),
        &[
            ("{{datetimeformat::[it is] HH:mm}}", "it is 22:13"),
            ("{{datetimeformat::}}", "2023-11-14T22:13:20+00:00"),
            ("{{datetimeformat:: }}", "2023-11-14T22:13:20+00:00"),
        ],
    );
}

/// A macro the registry knows but whose arguments do not fit stays in the text,
/// as issue #18 settled for every other macro.
#[test]
fn a_time_macro_with_the_wrong_arguments_stays_in_the_text() {
    check_calls(
        &fixture(),
        &[
            ("{{datetimeformat}}", "{{datetimeformat}}"),
            ("{{date::LL}}", "{{date::LL}}"),
            ("{{isodate::now}}", "{{isodate::now}}"),
        ],
    );
}
