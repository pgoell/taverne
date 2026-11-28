use super::super::context::Clock;

/// A date and time with no zone of its own: what the clock reads at its own
/// offset, which is what every time macro formats.
pub(super) struct Civil {
    pub(super) year: i64,
    /// January is 1.
    pub(super) month: u32,
    pub(super) day: u32,
    /// Sunday is 0, as moment's `d` counts.
    pub(super) weekday: u32,
    pub(super) hour: u32,
    pub(super) minute: u32,
    pub(super) second: u32,
    pub(super) millisecond: u32,
}

const DAY: i64 = 86_400_000;

/// The epoch fell on a Thursday, which moment's `d` counts as 4.
const EPOCH_WEEKDAY: i64 = 4;

impl Civil {
    pub(super) fn of(clock: Clock) -> Self {
        let local = clock.now + i64::from(clock.offset) * 60_000;
        let days = local.div_euclid(DAY);
        let rest = local.rem_euclid(DAY);
        let (year, month, day) = civil_from_days(days);
        Self {
            year,
            month,
            day,
            weekday: (days + EPOCH_WEEKDAY).rem_euclid(7) as u32,
            hour: (rest / 3_600_000) as u32,
            minute: (rest / 60_000 % 60) as u32,
            second: (rest / 1000 % 60) as u32,
            millisecond: (rest % 1000) as u32,
        }
    }
}

/// Reads a date and time in ISO 8601, which is the one shape moment parses
/// without falling back to the browser's own `Date`: `YYYY`, `YYYY-MM` or
/// `YYYY-MM-DD`, then an optional time after a `T` or a space, then an optional
/// `Z` or `±HH:mm` zone. A time with no zone is read at the clock's offset, as
/// moment reads it in the browser's. The answer counts milliseconds since the
/// epoch.
pub(crate) fn instant(text: &str, clock: Clock) -> Option<i64> {
    let mut reader = Reader { rest: text };
    let (year, month, day) = reader.date()?;
    let (hour, minute, second, millisecond) = reader.time()?;
    let offset = reader.zone(clock.offset)?;
    if !reader.rest.is_empty() {
        return None;
    }
    let time = i64::from(hour) * 3_600_000
        + i64::from(minute) * 60_000
        + i64::from(second) * 1000
        + i64::from(millisecond);
    Some(days_from_civil(year, month, day) * DAY + time - i64::from(offset) * 60_000)
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn digits(&mut self, count: usize) -> Option<u32> {
        let read = self.rest.get(..count)?;
        if !read.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        self.rest = &self.rest[count..];
        read.parse().ok()
    }

    fn take(&mut self, what: char) -> bool {
        let found = self.rest.starts_with(what);
        if found {
            self.rest = &self.rest[what.len_utf8()..];
        }
        found
    }

    fn date(&mut self) -> Option<(i64, u32, u32)> {
        let year = i64::from(self.digits(4)?);
        if !self.take('-') {
            return Some((year, 1, 1));
        }
        let month = self.digits(2).filter(|month| (1..=12).contains(month))?;
        if !self.take('-') {
            return Some((year, month, 1));
        }
        let day = self
            .digits(2)
            .filter(|day| (1..=days_in_month(year, month)).contains(day))?;
        Some((year, month, day))
    }

    fn time(&mut self) -> Option<(u32, u32, u32, u32)> {
        if !self.take('T') && !self.take(' ') {
            return Some((0, 0, 0, 0));
        }
        let hour = self.digits(2).filter(|hour| *hour <= 24)?;
        if !self.take(':') {
            return Some((hour, 0, 0, 0));
        }
        let minute = self.digits(2).filter(|minute| *minute < 60)?;
        if !self.take(':') {
            return Some((hour, minute, 0, 0));
        }
        let second = self.digits(2).filter(|second| *second < 60)?;
        Some((hour, minute, second, self.fraction()))
    }

    /// A fraction of a second, which moment reads as thousandths and cuts
    /// rather than rounds.
    fn fraction(&mut self) -> u32 {
        if !self.take('.') && !self.take(',') {
            return 0;
        }
        let kept = self
            .rest
            .trim_start_matches(|byte: char| byte.is_ascii_digit());
        let digits = self.rest.len() - kept.len();
        let read = &self.rest[..digits];
        self.rest = &self.rest[digits..];
        let scaled: f64 = format!("0.{read}").parse().unwrap_or(0.0);
        (scaled * 1000.0) as u32
    }

    /// The zone the text names, in minutes east of UTC, or the clock's own when
    /// it names none.
    fn zone(&mut self, local: i32) -> Option<i32> {
        if self.take('Z') || self.take('z') {
            return Some(0);
        }
        if self.rest.is_empty() {
            return Some(local);
        }
        let sign = if self.take('+') {
            1
        } else if self.take('-') {
            -1
        } else {
            return Some(local);
        };
        let hours = self.digits(2)?;
        self.take(':');
        let minutes = self.digits(2).unwrap_or(0);
        Some(sign * (hours * 60 + minutes) as i32)
    }
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    const LENGTHS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if month == 2 && is_leap(year) {
        return 29;
    }
    LENGTHS[month as usize - 1]
}

/// Howard Hinnant's `days_from_civil`, counting days from 1970-01-01.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let shifted = year - i64::from(month <= 2);
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let month_of_year = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * month_of_year + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Howard Hinnant's `civil_from_days`, the other way round.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_of_year = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_of_year + 2) / 5 + 1;
    let month = if month_of_year < 10 {
        month_of_year + 3
    } else {
        month_of_year - 9
    };
    (year + i64::from(month <= 2), month as u32, day as u32)
}
