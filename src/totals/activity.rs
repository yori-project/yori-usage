//! What each install reported over a period, taken together.

use std::collections::BTreeMap;

use crate::report::{Machine, Report, UsageId};
use crate::store::StoredReport;

#[derive(Default)]
pub struct InstallActivity {
    /// Machines with an ID in any report, each with its highest session
    /// count, or None if it was never reached.
    pub identified: BTreeMap<UsageId, Option<u32>>,
    /// The session counts of machines without an ID in the last report. Only
    /// the last, so a machine that gained an ID meanwhile isn't counted twice.
    pub unidentified: Vec<Option<u32>>,
}

/// `reports` are in the order of their days.
pub fn by_install<'a>(reports: impl Iterator<Item = &'a StoredReport>) -> BTreeMap<UsageId, InstallActivity> {
    let mut installs: BTreeMap<UsageId, InstallActivity> = BTreeMap::new();
    for StoredReport { report, .. } in reports {
        installs.entry(report.install).or_default().add(report);
    }
    installs
}

impl InstallActivity {
    fn add(&mut self, report: &Report) {
        self.unidentified.clear();
        for Machine { id, sessions, .. } in &report.machines {
            match id {
                Some(id) => {
                    let highest = self.identified.entry(*id).or_default();
                    *highest = (*highest).max(*sessions);
                }
                None => self.unidentified.push(*sessions),
            }
        }
    }
}
