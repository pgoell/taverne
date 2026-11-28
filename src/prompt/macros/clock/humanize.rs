/// The English locale's `relativeTime` words, each with the span it stands for
/// and the largest rounded count that still falls to it. moment's own
/// thresholds are `ss` 44, `s` 45, `m` 45, `h` 22, `d` 26 and `M` 11; `ss`,
/// which would write `%d seconds`, is unreachable because 44 and 45 leave no
/// whole number between them.
const STEPS: &[(Unit, u32, &str)] = &[
    (Unit::Second, 44, "a few seconds"),
    (Unit::Minute, 1, "a minute"),
    (Unit::Minute, 44, "%d minutes"),
    (Unit::Hour, 1, "an hour"),
    (Unit::Hour, 21, "%d hours"),
    (Unit::Day, 1, "a day"),
    (Unit::Day, 25, "%d days"),
    (Unit::Month, 1, "a month"),
    (Unit::Month, 10, "%d months"),
    (Unit::Year, 1, "a year"),
];

#[derive(Clone, Copy)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Month,
    Year,
}

impl Unit {
    /// How many of this unit a span holds, rounded as moment rounds. Months and
    /// years come from moment's `daysToMonths`, which divides the year into
    /// 146097/4800 days a month rather than into calendar months.
    fn count(self, millis: f64) -> f64 {
        let months = millis / 86_400_000.0 * 4800.0 / 146_097.0;
        match self {
            Self::Second => millis / 1000.0,
            Self::Minute => millis / 60_000.0,
            Self::Hour => millis / 3_600_000.0,
            Self::Day => millis / 86_400_000.0,
            Self::Month => months,
            Self::Year => months / 12.0,
        }
        .round()
    }
}

/// Writes a span in words, as moment's `duration.humanize` does. `with_suffix`
/// adds the `in ...` or `... ago` that `{{timeDiff}}` asks for and
/// `{{idle_duration}}` does not.
pub(crate) fn span(millis: i64, with_suffix: bool) -> String {
    let words = words(millis.unsigned_abs() as f64);
    if !with_suffix {
        return words;
    }
    if millis > 0 {
        format!("in {words}")
    } else {
        format!("{words} ago")
    }
}

/// The words of the first step the span's rounded count still falls inside.
/// Past the last step every span is some number of years.
fn words(millis: f64) -> String {
    for &(unit, most, template) in STEPS {
        let count = unit.count(millis);
        if count <= f64::from(most) {
            return template.replace("%d", &count.to_string());
        }
    }
    let years = Unit::Year.count(millis);
    format!("{years} years")
}
