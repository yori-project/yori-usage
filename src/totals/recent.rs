//! The latest days, weeks and months, up to this moment.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;

use super::Totals;
use super::period::{Period, PeriodKind};
use crate::store::{Store, StoreError, oldest_day_kept, utc_day};

const DAYS: usize = 90;
const WEEKS: usize = 26;
const MONTHS: usize = 24;

/// The totals of the latest periods that have any, in order. Those not stored,
/// such as today's, are computed from the reports still kept.
pub fn recent(store: &dyn Store, now: Timestamp) -> Result<Vec<Totals>, StoreError> {
    let today = utc_day(now);
    let periods = latest_periods(today);
    let ended = periods.iter().filter(|period| period.last() < today).copied().collect();
    let mut totals = store.totals(&ended)?;

    let stored: BTreeSet<Period> = totals.iter().map(|totals| totals.period).collect();
    let oldest_day = oldest_day_kept(today);
    let reports = store.reports(oldest_day, today)?;
    let uncounted = periods.difference(&stored).filter(|period| period.first() >= oldest_day);
    totals.extend(uncounted.filter_map(|period| Totals::of(*period, &reports, oldest_day)));
    totals.sort_unstable_by_key(|totals| totals.period);
    Ok(totals)
}

fn latest_periods(today: Date) -> BTreeSet<Period> {
    [(PeriodKind::Day, DAYS), (PeriodKind::Week, WEEKS), (PeriodKind::Month, MONTHS)]
        .into_iter()
        .flat_map(|(kind, count)| {
            std::iter::successors(Some(Period::containing(today, kind)), |period| Some(period.before())).take(count)
        })
        .collect()
}
