use std::time::Duration;

use taverne::format::chat::Timestamp;
use taverne::store::chats::{Backups, Chats, Overwrite, backup_time};

use super::{CARD, Fixture, GREETING, header_of, kept, shape_of};

/// The first moment the saves below run at.
const START: i64 = 1_767_603_900_000;

const MINUTE: i64 = 60_000;

fn at(offset: i64) -> Timestamp {
    Timestamp::from_unix_millis(START + offset)
}

fn named(when: Timestamp, key: &str) -> String {
    format!("chat_{key}_{}.jsonl", backup_time(when))
}

/// Saves `card`'s chat once per moment in `offsets`, each save a different
/// chat so that a failed save would show up as a missing file.
fn saves(chats: &Chats, fixture: &Fixture, card: &str, offsets: &[i64]) {
    for offset in offsets {
        let held = header_of(GREETING);
        chats
            .save(card, "greeting", &held, Overwrite::Forced, at(*offset))
            .unwrap_or_else(|error| panic!("the save at {offset}: {error}"));
        assert_eq!(fixture.stored_at(card, "greeting"), held.render());
    }
}

#[test]
fn names_a_backup_as_sillytavern_names_it() {
    let fixture = Fixture::new("backups-name");
    let when = at(0);

    saves(&fixture.chats(), &fixture, CARD, &[0]);

    assert_eq!(kept(&fixture.backups()), [named(when, "ada")]);
    let stamp = backup_time(when);
    assert_eq!(shape_of(&stamp), "dddddddd-dddddd", "{stamp}");
    let iso = when.to_iso();
    assert!(stamp.ends_with(&iso[17..19]), "{stamp} and {iso}");
}

#[test]
fn backs_a_chat_up_under_its_characters_name() {
    let fixture = Fixture::new("backups-body");
    let held = header_of(GREETING);

    fixture
        .chats()
        .save(CARD, "greeting", &held, Overwrite::Forced, at(0))
        .expect("the save");

    let backup = fixture.backups().join(named(at(0), "ada"));
    assert_eq!(
        std::fs::read_to_string(&backup).expect("the backup is readable"),
        held.render()
    );
}

/// `removeOldBackups` keeps `backups.common.numberOfBackups` per character and
/// drops the oldest beyond that.
#[test]
fn drops_the_oldest_backups_of_one_character_past_the_limit() {
    let fixture = Fixture::new("backups-prune");
    let limits = Backups {
        total_per_card: 3,
        throttle: Duration::ZERO,
        ..Backups::default()
    };
    let offsets = [0, MINUTE, 2 * MINUTE, 3 * MINUTE, 4 * MINUTE];

    saves(&fixture.limited(limits), &fixture, CARD, &offsets);

    let want: Vec<String> = offsets[2..]
        .iter()
        .map(|offset| named(at(*offset), "ada"))
        .collect();
    assert_eq!(kept(&fixture.backups()), want);
}

/// `backups.chat.maxTotalBackups` counts every chat backup in the folder, so
/// the oldest goes whichever character it belongs to.
#[test]
fn drops_the_oldest_backups_of_every_character_past_the_total() {
    let fixture = Fixture::new("backups-total");
    let limits = Backups {
        total: Some(2),
        throttle: Duration::ZERO,
        ..Backups::default()
    };
    let chats = fixture.limited(limits);

    saves(&chats, &fixture, CARD, &[0, MINUTE]);
    saves(&chats, &fixture, "Bo", &[2 * MINUTE]);

    assert_eq!(
        kept(&fixture.backups()),
        [named(at(MINUTE), "ada"), named(at(2 * MINUTE), "bo")]
    );
}

/// Age comes from the timestamp in the name, not from the name itself, so the
/// folder-wide limit drops the backup that was taken first even when another
/// character's name sorts before it.
#[test]
fn weighs_the_backups_of_two_characters_by_their_timestamps() {
    let fixture = Fixture::new("backups-order");
    let limits = Backups {
        total: Some(1),
        throttle: Duration::ZERO,
        ..Backups::default()
    };
    let chats = fixture.limited(limits);

    saves(&chats, &fixture, "Zoe", &[0]);
    saves(&chats, &fixture, CARD, &[MINUTE]);

    assert_eq!(kept(&fixture.backups()), [named(at(MINUTE), "ada")]);
}

/// `_.throttle` lets the first save of a character through and holds the next
/// ones until the interval has passed.
#[test]
fn writes_no_backup_again_inside_the_throttle_interval() {
    let fixture = Fixture::new("backups-throttle");
    let limits = Backups {
        throttle: Duration::from_millis(10_000),
        ..Backups::default()
    };

    saves(
        &fixture.limited(limits),
        &fixture,
        CARD,
        &[0, 5_000, 9_999, 10_000],
    );

    assert_eq!(
        kept(&fixture.backups()),
        [named(at(0), "ada"), named(at(10_000), "ada")]
    );
}

#[test]
fn throttles_each_character_on_its_own() {
    let fixture = Fixture::new("backups-per-card");
    let limits = Backups {
        throttle: Duration::from_millis(10_000),
        ..Backups::default()
    };
    let chats = fixture.limited(limits);

    saves(&chats, &fixture, CARD, &[0]);
    saves(&chats, &fixture, "Bo", &[1_000]);

    assert_eq!(
        kept(&fixture.backups()),
        [named(at(0), "ada"), named(at(1_000), "bo")]
    );
}

#[test]
fn writes_no_backups_at_all_when_they_are_off() {
    let fixture = Fixture::new("backups-off");
    let limits = Backups {
        enabled: false,
        ..Backups::default()
    };

    saves(&fixture.limited(limits), &fixture, CARD, &[0, MINUTE]);

    assert!(kept(&fixture.backups()).is_empty());
}

/// `getBackupKey` folds a name to lowercase letters, digits and underscores,
/// and hangs the start of the name's SHA-256 behind it when the name holds
/// anything outside printable ASCII, so that two such names keep their own
/// quotas. The fold runs over UTF-16 units, so an astral character counts
/// twice, and it runs after `sanitize-filename`, so a character a file name
/// cannot hold leaves no underscore behind.
#[test]
fn keys_a_name_outside_printable_ascii_by_its_digest() {
    let fixture = Fixture::new("backups-key");
    let chats = fixture.chats();

    for card in ["Ada \u{7dbe}", "Ada \u{1f600}", "Ada Lovelace", "B/o?"] {
        chats
            .save(
                card,
                "greeting",
                &header_of(GREETING),
                Overwrite::Forced,
                at(0),
            )
            .unwrap_or_else(|error| panic!("the save for {card:?}: {error}"));
    }

    assert_eq!(
        kept(&fixture.backups()),
        [
            named(at(0), "ada___832ce0f0"),
            named(at(0), "ada____447176dd"),
            named(at(0), "ada_lovelace"),
            named(at(0), "bo"),
        ]
    );
}

#[test]
fn never_drops_the_backups_of_a_character_whose_name_starts_the_same() {
    let fixture = Fixture::new("backups-prefix");
    let limits = Backups {
        total_per_card: 1,
        throttle: Duration::ZERO,
        ..Backups::default()
    };
    let chats = fixture.limited(limits);

    saves(&chats, &fixture, "Mira Bell", &[0]);
    saves(&chats, &fixture, "Mira", &[MINUTE, 2 * MINUTE]);

    assert_eq!(
        kept(&fixture.backups()),
        [named(at(2 * MINUTE), "mira"), named(at(0), "mira_bell")]
    );
}

#[test]
fn keeps_the_backups_of_two_long_names_listed_and_apart() {
    let fixture = Fixture::new("backups-long");
    let limits = Backups {
        total_per_card: 1,
        throttle: Duration::ZERO,
        ..Backups::default()
    };
    let chats = fixture.limited(limits);
    let first = format!("{}a", "m".repeat(240));
    let second = format!("{}b", "m".repeat(240));

    saves(&chats, &fixture, &first, &[0, MINUTE]);
    saves(&chats, &fixture, &second, &[0]);

    for (card, stamp) in [(&first, at(MINUTE)), (&second, at(0))] {
        let listed = chats.backups(card).expect("the backups");
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!(listed[0].stamp, Some(backup_time(stamp)));
    }
}
