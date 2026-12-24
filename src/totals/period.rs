//! The days, weeks (Monday to Sunday) and months totals are made for.

use std::collections::BTreeSet;
use std::fmt;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PeriodKind {
    Day,
    Week,
    Month,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Period {
    kind: PeriodKind,
    first: Date,
}

impl Period {
    pub fn containing(day: Date, kind: PeriodKind) -> Self {
        let first = match kind {
            PeriodKind::Day => day,
            PeriodKind::Week => day.saturating_sub(day.weekday().to_monday_zero_offset().days()),
            PeriodKind::Month => day.first_of_month(),
        };
        Self { kind, first }
    }

    pub fn kind(self) -> PeriodKind {
        self.kind
    }

    pub fn first(self) -> Date {
        self.first
    }

    pub fn last(self) -> Date {
        match self.kind {
            PeriodKind::Day => self.first,
            PeriodKind::Week => self.first.saturating_add(6.days()),
            PeriodKind::Month => self.first.last_of_month(),
        }
    }

    pub fn before(self) -> Self {
        Self::containing(self.first.saturating_sub(1.day()), self.kind)
    }

    /// The period `Display` writes as `name`.
    fn named(name: &str) -> Option<Self> {
        let (kind, first) = name.split_once('-')?;
        let period = match kind {
            "day" => Self::containing(first.parse().ok()?, PeriodKind::Day),
            "week" => Self::containing(first.parse().ok()?, PeriodKind::Week),
            "month" => Self::containing(format!("{first}-01").parse().ok()?, PeriodKind::Month),
            _ => return None,
        };
        (period.to_string() == name).then_some(period)
    }

    pub fn contains(self, day: Date) -> bool {
        (self.first..=self.last()).contains(&day)
    }
}

/// The name its totals are stored under: `day-2026-12-23`,
/// `week-2026-12-21` (its Monday) or `month-2026-12`.
impl fmt::Display for Period {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            PeriodKind::Day => write!(formatter, "day-{}", self.first),
            PeriodKind::Week => write!(formatter, "week-{}", self.first),
            PeriodKind::Month => write!(formatter, "month-{}", self.first.strftime("%Y-%m")),
        }
    }
}

impl Serialize for Period {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Period {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::named(&String::deserialize(deserializer)?).ok_or_else(|| de::Error::custom("not a period's name"))
    }
}

/// Every period that has ended before `today` and has no day before
/// `oldest_day`.
pub fn finished_periods(oldest_day: Date, today: Date) -> BTreeSet<Period> {
    oldest_day
        .series(1.day())
        .take_while(|day| *day < today)
        .flat_map(|day| {
            [PeriodKind::Day, PeriodKind::Week, PeriodKind::Month].map(|kind| Period::containing(day, kind))
        })
        .filter(|period| period.first() >= oldest_day && period.last() < today)
        .collect()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn names(oldest_day: Date, today: Date) -> Vec<String> {
        finished_periods(oldest_day, today).iter().map(Period::to_string).collect()
    }

    #[test]
    fn a_week_runs_from_monday_to_sunday() {
        let week = Period::containing(date(2026, 12, 23), PeriodKind::Week);
        assert_eq!((week.first(), week.last()), (date(2026, 12, 21), date(2026, 12, 27)));
        assert_eq!(Period::containing(week.first(), PeriodKind::Week), week);
        assert_eq!(Period::containing(week.last(), PeriodKind::Week), week);
        assert_eq!(week.before().first(), date(2026, 12, 14));
    }

    #[test]
    fn a_month_runs_to_its_own_last_day() {
        let march = Period::containing(date(2028, 3, 31), PeriodKind::Month);
        assert_eq!((march.first(), march.last()), (date(2028, 3, 1), date(2028, 3, 31)));
        assert_eq!(march.before().last(), date(2028, 2, 29));
    }

    #[test]
    fn a_period_is_read_back_from_its_name() {
        for kind in [PeriodKind::Day, PeriodKind::Week, PeriodKind::Month] {
            let period = Period::containing(date(2026, 12, 23), kind);
            assert_eq!(Period::named(&period.to_string()), Some(period));
        }
        for name in ["day-2026-02-30", "week-2026-12-23", "month-2026-12-01", "year-2026", "day", ""] {
            assert_eq!(Period::named(name), None, "{name}");
        }
    }

    #[test]
    fn only_whole_periods_that_have_ended_are_finished() {
        // 30 November 2026 is a Monday.
        assert_eq!(names(date(2026, 11, 30), date(2026, 12, 2)), ["day-2026-11-30", "day-2026-12-01"]);
        assert!(!names(date(2026, 11, 30), date(2026, 12, 6)).contains(&"week-2026-11-30".into()));
        assert!(names(date(2026, 11, 30), date(2026, 12, 7)).contains(&"week-2026-11-30".into()));
        assert!(!names(date(2026, 12, 1), date(2026, 12, 7)).contains(&"week-2026-11-30".into()));
        assert!(names(date(2026, 12, 1), date(2027, 1, 1)).contains(&"month-2026-12".into()));
        assert!(!names(date(2026, 12, 2), date(2027, 1, 1)).contains(&"month-2026-12".into()));
        assert!(!names(date(2026, 12, 1), date(2026, 12, 31)).contains(&"month-2026-12".into()));
    }
}
