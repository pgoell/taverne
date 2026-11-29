use serde_json::Value;

/// A moment in time, as milliseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    /// A moment from milliseconds since the Unix epoch.
    #[must_use]
    pub const fn from_unix_millis(millis: i64) -> Self {
        Self(millis)
    }

    /// Milliseconds since the Unix epoch.
    #[must_use]
    pub const fn unix_millis(self) -> i64 {
        self.0
    }

    /// The text SillyTavern writes into `send_date`: the form of JavaScript's
    /// `Date.prototype.toISOString`, as `getMessageTimeStamp` in
    /// `public/scripts/RossAscends-mods.js` returns it.
    #[must_use]
    pub fn to_iso(self) -> String {
        let days = self.0.div_euclid(MILLIS_PER_DAY);
        let mut rest = self.0.rem_euclid(MILLIS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let milli = rest % 1_000;
        rest /= 1_000;
        let (hour, minute, second) = (rest / 3_600, rest / 60 % 60, rest % 60);
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z")
    }
}

/// Which of SillyTavern's `send_date` forms a value is written in. The forms are
/// the ones `parseTimestamp` in `public/scripts/utils.js` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DateForm {
    /// Milliseconds since the Unix epoch, as a JSON number or a string of digits.
    UnixMillis,
    /// ISO 8601, which is what SillyTavern writes today.
    Iso,
    /// A month by name, as in `November 28, 2026 9:50pm`.
    Meridiem,
    /// One of the older humanized strings `humanizedDateTime` wrote, as in
    /// `2024-07-12@01h31m37s123ms` or `2024-6-5 @14h 56m 50s 682ms`.
    Humanized,
}

/// A `send_date` read the way SillyTavern reads it.
///
/// A form that names no zone is read as UTC. SillyTavern reads the humanized
/// forms as UTC too, but reads [`DateForm::Meridiem`] and a zoneless ISO string
/// in the browser's local zone, which a file alone does not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SendDate {
    /// The form the file holds it in.
    pub form: DateForm,
    /// The moment it names.
    pub time: Timestamp,
}

/// Reads a `send_date`, `gen_started` or any other of SillyTavern's timestamps.
/// Returns `None` for a value `parseTimestamp` rejects, which includes `0` and
/// the empty string, and for a date outside the forms above.
pub(crate) fn read(value: &Value) -> Option<SendDate> {
    match value {
        Value::Number(number) => {
            number
                .as_i64()
                .filter(|millis| *millis > 0)
                .map(|millis| SendDate {
                    form: DateForm::UnixMillis,
                    time: Timestamp(millis),
                })
        }
        Value::String(text) => read_text(text),
        _ => None,
    }
}

fn read_text(text: &str) -> Option<SendDate> {
    if text.is_empty() {
        return None;
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        return text
            .parse::<i64>()
            .ok()
            .filter(|millis| *millis > 0)
            .map(|millis| SendDate {
                form: DateForm::UnixMillis,
                time: Timestamp(millis),
            });
    }
    read_iso(text)
        .or_else(|| read_meridiem(text))
        .or_else(|| read_humanized(text))
}

/// Reads the forms `moment`'s strict `ISO_8601` accepts and SillyTavern writes,
/// which is a calendar date with an optional time and zone.
fn read_iso(text: &str) -> Option<SendDate> {
    let mut scan = Scan::new(text);
    let year = scan.number(4, 4)?;
    scan.byte(b'-')?;
    let month = scan.number(2, 2)?;
    scan.byte(b'-')?;
    let mut civil = Civil::new(year, month, scan.number(2, 2)?);
    let mut offset = 0;
    if !scan.done() {
        if !(scan.eat(b'T') || scan.eat(b't')) {
            return None;
        }
        civil.hour = scan.number(2, 2)?;
        scan.byte(b':')?;
        civil.minute = scan.number(2, 2)?;
        if scan.eat(b':') {
            civil.second = scan.number(2, 2)?;
            if scan.eat(b'.') {
                civil.milli = scan.fraction_millis()?;
            }
        }
        offset = scan.zone()?;
    }
    scan.end(civil, offset, DateForm::Iso)
}

fn read_meridiem(text: &str) -> Option<SendDate> {
    let mut scan = Scan::new(text);
    let month = month_of_name(scan.word()?)?;
    scan.byte(b' ')?;
    let day = scan.number(1, 2)?;
    scan.byte(b',')?;
    scan.byte(b' ')?;
    let year = scan.number(4, 4)?;
    scan.byte(b' ')?;
    let hour = scan.number(1, 2)?;
    scan.byte(b':')?;
    let minute = scan.number(1, 2)?;
    let afternoon = match scan.word()?.to_ascii_lowercase().as_str() {
        "am" => false,
        "pm" => true,
        _ => return None,
    };
    let mut civil = Civil::new(year, month, day);
    civil.hour = hour % 12 + i64::from(afternoon) * 12;
    civil.minute = minute;
    scan.end(civil, 0, DateForm::Meridiem)
}

fn read_humanized(text: &str) -> Option<SendDate> {
    let mut scan = Scan::new(text);
    let mut civil = Civil::new(scan.number(4, 4)?, scan.dashed()?, scan.dashed()?);
    scan.eat(b' ');
    scan.byte(b'@')?;
    civil.hour = scan.unit(b'h')?;
    civil.minute = scan.unit(b'm')?;
    civil.second = scan.unit(b's')?;
    if !scan.done() {
        scan.eat(b' ');
        civil.milli = scan.number(1, 3)?;
        scan.byte(b'm')?;
        scan.byte(b's')?;
    }
    scan.end(civil, 0, DateForm::Humanized)
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The month a name stands for, full or abbreviated to three letters, as
/// moment's `en` locale reads it for `moment().month(name)`.
fn month_of_name(name: &str) -> Option<i64> {
    let name = name.to_ascii_lowercase();
    let short = name.len() == 3;
    MONTHS
        .iter()
        .position(|month| *month == name || (short && month.starts_with(&name)))
        .map(|index| index as i64 + 1)
}

const MILLIS_PER_DAY: i64 = 86_400_000;

struct Civil {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    milli: i64,
}

impl Civil {
    fn new(year: i64, month: i64, day: i64) -> Self {
        Self {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            milli: 0,
        }
    }

    fn to_timestamp(&self, offset_minutes: i64) -> Option<Timestamp> {
        if !(1..=12).contains(&self.month)
            || !(1..=days_in_month(self.year, self.month)).contains(&self.day)
            || self.hour > 23
            || self.minute > 59
            || self.second > 59
        {
            return None;
        }
        let day_millis = ((self.hour * 60 + self.minute) * 60 + self.second) * 1_000 + self.milli;
        Some(Timestamp(
            days_from_civil(self.year, self.month, self.day) * MILLIS_PER_DAY + day_millis
                - offset_minutes * 60_000,
        ))
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    const LENGTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    if month == 2 && leap {
        29
    } else {
        LENGTHS[(month - 1) as usize]
    }
}

/// Days from 1970-01-01 to a civil date, by Howard Hinnant's `days_from_civil`:
/// <https://howardhinnant.github.io/date_algorithms.html#days_from_civil>
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date a day count stands for, by Howard Hinnant's `civil_from_days`:
/// <https://howardhinnant.github.io/date_algorithms.html#civil_from_days>
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    (year + i64::from(month <= 2), month, day)
}

struct Scan<'a> {
    rest: &'a [u8],
}

impl<'a> Scan<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            rest: text.as_bytes(),
        }
    }

    fn done(&self) -> bool {
        self.rest.is_empty()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.rest.first() == Some(&byte);
        if found {
            self.rest = &self.rest[1..];
        }
        found
    }

    fn byte(&mut self, byte: u8) -> Option<()> {
        self.eat(byte).then_some(())
    }

    fn number(&mut self, least: usize, most: usize) -> Option<i64> {
        let digits = self
            .rest
            .iter()
            .take(most)
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits < least {
            return None;
        }
        let (head, tail) = self.rest.split_at(digits);
        self.rest = tail;
        head.iter().try_fold(0i64, |value, byte| {
            value.checked_mul(10)?.checked_add(i64::from(byte - b'0'))
        })
    }

    /// A `-` and the one or two digits after it.
    fn dashed(&mut self) -> Option<i64> {
        self.byte(b'-')?;
        self.number(1, 2)
    }

    /// One or two digits, a unit letter, and an optional space after it.
    fn unit(&mut self, letter: u8) -> Option<i64> {
        let value = self.number(1, 2)?;
        self.byte(letter)?;
        self.eat(b' ');
        Some(value)
    }

    /// A run of letters.
    fn word(&mut self) -> Option<&'a str> {
        let letters = self
            .rest
            .iter()
            .take_while(|byte| byte.is_ascii_alphabetic())
            .count();
        if letters == 0 {
            return None;
        }
        let (head, tail) = self.rest.split_at(letters);
        self.rest = tail;
        str::from_utf8(head).ok()
    }

    /// A decimal fraction of a second, as whole milliseconds.
    fn fraction_millis(&mut self) -> Option<i64> {
        let digits = self.rest.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let (head, tail) = self.rest.split_at(digits);
        self.rest = tail;
        let mut millis = 0;
        for place in 0..3 {
            millis = millis * 10 + i64::from(head.get(place).map_or(b'0', |b| *b) - b'0');
        }
        Some(millis)
    }

    /// A zone offset in minutes. Nothing left to read means UTC.
    fn zone(&mut self) -> Option<i64> {
        if self.done() || self.eat(b'Z') || self.eat(b'z') {
            return Some(0);
        }
        let sign = if self.eat(b'+') {
            1
        } else if self.eat(b'-') {
            -1
        } else {
            return None;
        };
        let hours = self.number(2, 2)?;
        self.eat(b':');
        let minutes = if self.done() { 0 } else { self.number(2, 2)? };
        Some(sign * (hours * 60 + minutes))
    }

    fn end(&self, civil: Civil, offset: i64, form: DateForm) -> Option<SendDate> {
        if !self.done() {
            return None;
        }
        civil
            .to_timestamp(offset)
            .map(|time| SendDate { form, time })
    }
}
