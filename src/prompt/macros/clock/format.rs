use super::super::context::Clock;
use super::civil::Civil;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The English locale's `longDateFormat`, which moment expands before it reads
/// any other token.
const LONG: [(&str, &str); 6] = [
    ("LLLL", "dddd, MMMM D, YYYY h:mm A"),
    ("LLL", "MMMM D, YYYY h:mm A"),
    ("LTS", "h:mm:ss A"),
    ("LL", "MMMM D, YYYY"),
    ("LT", "h:mm A"),
    ("L", "MM/DD/YYYY"),
];

type Expand = fn(&Civil, Clock) -> String;

/// The format tokens taverne reads, longest first, so that `MMMM` is never
/// read as `MMM`. moment knows more of them; one that is missing here stays in
/// the output as the letters it is written with, which is also what moment does
/// with a letter that is no token at all.
const TOKENS: [(&str, Expand); 30] = [
    ("YYYY", |at, _| format!("{:04}", at.year)),
    ("MMMM", |at, _| MONTHS[at.month as usize - 1].to_owned()),
    ("dddd", |at, _| WEEKDAYS[at.weekday as usize].to_owned()),
    ("MMM", |at, _| short(MONTHS[at.month as usize - 1], 3)),
    ("ddd", |at, _| short(WEEKDAYS[at.weekday as usize], 3)),
    ("SSS", |at, _| format!("{:03}", at.millisecond)),
    ("YY", |at, _| format!("{:02}", at.year.rem_euclid(100))),
    ("MM", |at, _| format!("{:02}", at.month)),
    ("DD", |at, _| format!("{:02}", at.day)),
    ("Do", |at, _| ordinal(at.day)),
    ("dd", |at, _| short(WEEKDAYS[at.weekday as usize], 2)),
    ("HH", |at, _| format!("{:02}", at.hour)),
    ("hh", |at, _| format!("{:02}", half_day(at.hour))),
    ("mm", |at, _| format!("{:02}", at.minute)),
    ("ss", |at, _| format!("{:02}", at.second)),
    ("SS", |at, _| format!("{:02}", at.millisecond / 10)),
    ("ZZ", |_, clock| zone(clock, "")),
    ("M", |at, _| at.month.to_string()),
    ("D", |at, _| at.day.to_string()),
    ("d", |at, _| at.weekday.to_string()),
    ("H", |at, _| at.hour.to_string()),
    ("h", |at, _| half_day(at.hour).to_string()),
    ("m", |at, _| at.minute.to_string()),
    ("s", |at, _| at.second.to_string()),
    ("S", |at, _| (at.millisecond / 100).to_string()),
    ("A", |at, _| meridiem(at.hour).to_uppercase()),
    ("a", |at, _| meridiem(at.hour).to_owned()),
    ("Z", |_, clock| zone(clock, ":")),
    ("X", |_, clock| clock.now.div_euclid(1000).to_string()),
    ("x", |_, clock| clock.now.to_string()),
];

/// What moment's `format` writes when it is handed no format at all, its
/// `defaultFormat`.
const DEFAULT: &str = "YYYY-MM-DDTHH:mm:ssZ";

/// Writes the clock the way moment's `format` writes it. Text in `[...]` goes
/// out as it stands, every other character that is no token with it.
pub(crate) fn write(clock: Clock, pattern: &str) -> String {
    let pattern = if pattern.is_empty() { DEFAULT } else { pattern };
    let at = Civil::of(clock);
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(read) = literal(rest, &mut out) {
            rest = &rest[read..];
            continue;
        }
        if let Some((token, long)) = LONG.iter().find(|(token, _)| rest.starts_with(token)) {
            out.push_str(&write(clock, long));
            rest = &rest[token.len()..];
            continue;
        }
        match TOKENS.iter().find(|(token, _)| rest.starts_with(token)) {
            Some((token, expand)) => {
                out.push_str(&expand(&at, clock));
                rest = &rest[token.len()..];
            }
            None => {
                let character = rest.chars().next().expect("the pattern is not empty");
                out.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
    }
    out
}

/// Copies what `[...]` wraps, answering how much of the pattern it took. An
/// opening bracket with no closing one is text like any other.
fn literal(pattern: &str, out: &mut String) -> Option<usize> {
    let inside = pattern.strip_prefix('[')?;
    let end = inside.find(']')?;
    out.push_str(&inside[..end]);
    Some(end + 2)
}

fn short(name: &str, letters: usize) -> String {
    name.chars().take(letters).collect()
}

fn half_day(hour: u32) -> u32 {
    match hour % 12 {
        0 => 12,
        hour => hour,
    }
}

fn meridiem(hour: u32) -> &'static str {
    if hour < 12 { "am" } else { "pm" }
}

/// The day of the month with moment's English ordinal ending.
fn ordinal(day: u32) -> String {
    let ending = match (day % 10, day % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{ending}")
}

fn zone(clock: Clock, between: &str) -> String {
    let sign = if clock.offset < 0 { '-' } else { '+' };
    let minutes = clock.offset.abs();
    format!("{sign}{:02}{between}{:02}", minutes / 60, minutes % 60)
}
