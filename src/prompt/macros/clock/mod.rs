//! What the time macros read: a clock the caller sets, written and
//! differenced the way moment 2.30.1 does it for the English locale, which is
//! the library SillyTavern's time macros call.

mod civil;
mod format;
mod humanize;

use super::context::Clock;

pub(super) use civil::instant;
pub(super) use format::write;
pub(super) use humanize::span;

/// What moment writes for a span it could not read, which is what
/// `{{timeDiff}}` answers when either side is no date.
pub(super) const INVALID: &str = "Invalid date";

impl Clock {
    /// This moment, in the zone the server runs in.
    #[must_use]
    pub fn now() -> Self {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        Self {
            now: now.timestamp().as_millisecond(),
            offset: now.offset().seconds() / 60,
        }
    }
}

/// The same instant read at another offset, as `{{time::UTC+2}}` reads it.
pub(super) fn at(clock: Clock, offset: i32) -> Clock {
    Clock {
        now: clock.now,
        offset,
    }
}

/// The offset `{{time::UTC±(offset)}}` names, in minutes east of UTC.
///
/// SillyTavern hands the number to moment's `utcOffset`, which reads anything
/// under 16 as hours and everything else as minutes, so `UTC+2` is two hours
/// and `UTC+30` is half an hour. The `UTC` has to be upper case: the macro's
/// own pattern is case-sensitive, even though the one that rewrites
/// `{{time_UTC+2}}` into it is not.
pub(super) fn utc_offset(spec: &str) -> Option<i32> {
    let digits = spec.strip_prefix("UTC")?;
    let rest = digits.strip_prefix(['+', '-'])?;
    if !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let size: i32 = rest.parse().ok()?;
    let signed = if digits.starts_with('-') { -size } else { size };
    Some(if signed.abs() < 16 {
        signed * 60
    } else {
        signed
    })
}
