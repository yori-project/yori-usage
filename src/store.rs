//! What is kept, and the interface the two parts of the program keep it
//! through.

pub mod firestore;
#[cfg(test)]
pub mod memory;

use std::collections::BTreeSet;
use std::fmt;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use crate::report::Report;
use crate::totals::Totals;
use crate::totals::period::Period;

/// How many days after its own day a report is kept.
const DAYS_KEPT: i64 = 90;

/// A report and the UTC day it arrived.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredReport {
    pub day: Date,
    pub report: Report,
}

pub trait Store: Send + Sync {
    /// Keeps a report, replacing the one its install already has for that day.
    fn save_report(&self, report: &StoredReport) -> Result<(), StoreError>;

    /// Every report from `first` to `last`, both included, in the order of
    /// their days, and within a day of their installs' IDs.
    fn reports(&self, first: Date, last: Date) -> Result<Vec<StoredReport>, StoreError>;

    /// Those of `periods` whose totals are stored.
    fn with_totals(&self, periods: &BTreeSet<Period>) -> Result<BTreeSet<Period>, StoreError>;

    /// The stored totals of those of `periods` that have some, in no order.
    fn totals(&self, periods: &BTreeSet<Period>) -> Result<Vec<Totals>, StoreError>;

    fn save_totals(&self, totals: &Totals) -> Result<(), StoreError>;
}

/// Why the store failed. It never holds what was being stored or read, so it
/// can be logged.
#[derive(Debug)]
pub enum StoreError {
    /// The program wasn't told how to reach the store: what is missing.
    NotSetUp(String),
    /// Google didn't take the host's word for who the program is: its HTTP
    /// status.
    HostNotTrusted(u16),
    /// No answer: the reason, about the connection only.
    Unreachable(String),
    /// An answer that isn't success: its HTTP status.
    Refused(u16),
    /// An answer that isn't what was asked for.
    Unreadable(&'static str),
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSetUp(missing) => write!(formatter, "the store isn't set up: {missing}"),
            Self::HostNotTrusted(status) => {
                write!(formatter, "Google refused the host's token with status {status}: does it have the host's keys?")
            }
            Self::Unreachable(reason) => write!(formatter, "the store can't be reached: {reason}"),
            Self::Refused(status) => write!(formatter, "the store answered with status {status}"),
            Self::Unreadable(what) => write!(formatter, "the store's answer can't be read: {what}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl StoredReport {
    pub fn arrived(report: Report, now: Timestamp) -> Self {
        Self { day: utc_day(now), report }
    }

    /// The end of the last day the report is kept.
    pub fn expires(&self) -> Timestamp {
        let first_day_gone = self.day.saturating_add((DAYS_KEPT + 1).days());
        TimeZone::UTC.to_timestamp(first_day_gone.into()).expect("a day in this era is a time")
    }
}

pub fn utc_day(time: Timestamp) -> Date {
    TimeZone::UTC.to_datetime(time).date()
}

/// The oldest day whose reports are all still kept on `today`.
pub fn oldest_day_kept(today: Date) -> Date {
    today.saturating_sub(DAYS_KEPT.days())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;
    use crate::report::tests::usage_id;

    fn arrived(time: &str) -> StoredReport {
        StoredReport::arrived(
            Report { install: usage_id(1), system: None, version: None, machines: vec![] },
            time.parse().unwrap(),
        )
    }

    #[test]
    fn a_report_belongs_to_the_utc_day_it_arrived() {
        assert_eq!(arrived("2026-12-23T23:59:59Z").day, date(2026, 12, 23));
        assert_eq!(arrived("2026-12-24T00:00:00Z").day, date(2026, 12, 24));
        assert_eq!(arrived("2026-12-23T23:59:59-01:00").day, date(2026, 12, 24));
    }

    #[test]
    fn a_report_expires_once_its_day_is_no_longer_counted() {
        let report = arrived("2026-01-01T12:00:00Z");
        assert_eq!(report.expires(), "2026-04-02T00:00:00Z".parse().unwrap());
        assert_eq!(oldest_day_kept(date(2026, 4, 1)), report.day);
    }
}
