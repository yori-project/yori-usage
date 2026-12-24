//! A store in memory, for tests.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use jiff::civil::Date;

use super::{Store, StoreError, StoredReport};
use crate::report::UsageId;
use crate::totals::Totals;
use crate::totals::period::Period;

#[derive(Default)]
pub struct MemoryStore {
    reports: Mutex<BTreeMap<(Date, UsageId), StoredReport>>,
    totals: Mutex<BTreeMap<Period, Totals>>,
}

impl MemoryStore {
    pub fn all_reports(&self) -> Vec<StoredReport> {
        self.reports.lock().unwrap().values().cloned().collect()
    }

    pub fn all_totals(&self) -> BTreeMap<Period, Totals> {
        self.totals.lock().unwrap().clone()
    }
}

impl Store for MemoryStore {
    fn save_report(&self, report: &StoredReport) -> Result<(), StoreError> {
        self.reports.lock().unwrap().insert((report.day, report.report.install), report.clone());
        Ok(())
    }

    fn reports(&self, first: Date, last: Date) -> Result<Vec<StoredReport>, StoreError> {
        Ok(self.all_reports().into_iter().filter(|report| (first..=last).contains(&report.day)).collect())
    }

    fn with_totals(&self, periods: &BTreeSet<Period>) -> Result<BTreeSet<Period>, StoreError> {
        Ok(self.totals.lock().unwrap().keys().filter(|period| periods.contains(period)).copied().collect())
    }

    fn totals(&self, periods: &BTreeSet<Period>) -> Result<Vec<Totals>, StoreError> {
        Ok(self.all_totals().into_values().filter(|totals| periods.contains(&totals.period)).collect())
    }

    fn save_totals(&self, totals: &Totals) -> Result<(), StoreError> {
        self.totals.lock().unwrap().insert(totals.period, totals.clone());
        Ok(())
    }
}
