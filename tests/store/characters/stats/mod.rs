use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use jiff::civil::date;
use jiff::tz::TimeZone;
use taverne::store::characters::stats::{Stats, Usage};

use crate::Scratch;

/// The last change every chat file of the fixture is given, in milliseconds.
const CHANGED: i64 = 1_700_000_000_123;

/// `new Date('9999-12-31T23:59:59.999Z').getTime()`.
const NO_CHAT_YET: i64 = 253_402_300_799_999;

/// A copy of the fixture folder beside this file, every chat file changed
/// last at [`CHANGED`].
fn fixture(scratch: &Scratch) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/store/characters/stats/data");
    copy(&from, &scratch.data());
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("a folder");
    for entry in fs::read_dir(from).expect("the fixture is readable") {
        let path = entry.expect("an entry").path();
        let target = to.join(path.file_name().expect("a name"));
        if path.is_dir() {
            copy(&path, &target);
            continue;
        }
        fs::copy(&path, &target).expect("the file copies");
        if target.extension().is_some_and(|found| found == "jsonl") {
            File::options()
                .write(true)
                .open(&target)
                .and_then(|file| {
                    file.set_modified(UNIX_EPOCH + Duration::from_millis(CHANGED as u64))
                })
                .expect("the time is set");
        }
    }
}

fn counted(counts: [i64; 9]) -> Usage {
    let [
        gen_time,
        user_words,
        other_words,
        user_messages,
        other_messages,
        swipes,
        size,
        last,
        first,
    ] = counts;
    Usage {
        total_gen_time: Some(gen_time),
        user_word_count: Some(user_words),
        non_user_word_count: Some(other_words),
        user_msg_count: Some(user_messages),
        non_user_msg_count: Some(other_messages),
        total_swipe_count: Some(swipes),
        chat_size: Some(size),
        date_last_chat: Some(last),
        date_first_chat: Some(first),
    }
}

/// The numbers SillyTavern 1.19.0's `calculateStats` in
/// `src/endpoints/stats.js` comes to for the fixture, worked through line by
/// line; the dates and word counts are what Node 22 itself gives for
/// `new Date(...)` and `str.match(/\b\w+\b/g)` on those values.
///
/// - Ada: a message the first chat holds already is counted once; every
///   swipe counts as a message; a reply with swipes and no `swipe_info`
///   counts its time once more per swipe; a `mes` that is a number, a swipe
///   that is a number and a `null` in `swipe_info` end their line; a time
///   that is no date makes the second chat's whole generation time 0; the
///   earliest user message is the humanized `2023-12-30@08h05m09s`.
/// - Bea: `October 19, 2023 2:20pm` is read in the local zone.
/// - Cal: a user message without a `send_date` makes the first chat 0.
/// - Dee: no chats.
/// - Eve: `June 1, 2020 1:00am` reads as `NaN`, as every month before October
///   does, and so does a month in lower case; `NaN` is written as `null`.
/// - `Fay.PNG` is left out, its extension not being `.png`.
fn expected() -> Vec<(String, Usage)> {
    let bea_first = TimeZone::system()
        .to_timestamp(date(2023, 10, 19).at(14, 20, 0, 0))
        .expect("a local time")
        .as_millisecond();
    let mut eve = counted([0, 11, 0, 3, 0, 0, 409, CHANGED, 0]);
    eve.date_first_chat = None;
    vec![
        (
            "Ada.png".to_owned(),
            counted([35_125, 14, 42, 3, 12, 7, 2_128, CHANGED, 1_703_923_509_000]),
        ),
        (
            "Bea.png".to_owned(),
            counted([30_000, 9, 4, 2, 1, 0, 637, CHANGED, bea_first]),
        ),
        (
            "Cal.png".to_owned(),
            counted([0, 5, 0, 2, 0, 0, 257, CHANGED, 0]),
        ),
        (
            "Dee.png".to_owned(),
            counted([0, 0, 0, 0, 0, 0, 0, 0, NO_CHAT_YET]),
        ),
        ("Eve.png".to_owned(), eve),
    ]
}

#[test]
fn recalculating_matches_sillytaverns_numbers_for_the_fixture() {
    let scratch = Scratch::new("stats-recalculate");
    fixture(&scratch);
    let data = scratch.open();
    let stats = Stats::recalculate(&data, 42).expect("the stats are worked out");
    assert_eq!(stats.characters, expected());
    assert_eq!(stats.timestamp, Some(42));
}

#[test]
fn recalculating_writes_stats_json_as_sillytavern_does() {
    let scratch = Scratch::new("stats-written");
    fixture(&scratch);
    let data = scratch.open();
    let stats = Stats::recalculate(&data, 42).expect("the stats are worked out");
    let written = fs::read_to_string(data.stats()).expect("stats.json is written");
    assert_eq!(written, stats.render());
    assert!(written.starts_with(r#"{"Ada.png":{"total_gen_time":35125,"user_word_count":14,"#));
    assert!(written.ends_with(r#""date_first_chat":null},"timestamp":42}"#));
}

#[test]
fn a_folder_without_stats_json_gets_one_worked_out_on_reading() {
    let scratch = Scratch::new("stats-missing");
    fixture(&scratch);
    let data = scratch.open();
    let stats = Stats::read(&data).expect("the stats are read");
    assert_eq!(stats.characters, expected());
    assert!(data.stats().is_file());
}

#[test]
fn reading_keeps_what_sillytavern_wrote_with_gaps_and_nulls() {
    let scratch = Scratch::new("stats-read");
    let data = scratch.open();
    let stored = r#"{"Ada.png":{"total_gen_time":12.5,"user_word_count":3,"non_user_word_count":null,"user_msg_count":1,"non_user_msg_count":0,"total_swipe_count":0,"date_first_chat":5,"date_last_chat":9},"timestamp":77}"#;
    data.write(&data.stats(), &mut stored.as_bytes())
        .expect("stats.json is written");
    let stats = Stats::read(&data).expect("the stats are read");
    let ada = Usage {
        total_gen_time: Some(12),
        user_word_count: Some(3),
        non_user_word_count: None,
        user_msg_count: Some(1),
        non_user_msg_count: Some(0),
        total_swipe_count: Some(0),
        chat_size: None,
        date_last_chat: Some(9),
        date_first_chat: Some(5),
    };
    assert_eq!(stats.characters, vec![("Ada.png".to_owned(), ada)]);
    assert_eq!(stats.timestamp, Some(77));
}
