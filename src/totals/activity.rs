//! What each install reported over a period, taken together.

use std::collections::BTreeMap;

use super::software::Running;
use crate::report::{Machine, Report, UsageId};
use crate::store::StoredReport;

#[derive(Default)]
pub struct InstallActivity {
    /// Machines with an ID in any report, each with its highest session
    /// count, or None if it was never reached.
    pub identified: BTreeMap<UsageId, Option<u32>>,
    /// The machines without an ID in the last report. Only the last, so a
    /// machine that gained an ID meanwhile isn't counted twice.
    pub unidentified: Vec<Machine>,
    /// What the install ran by the last report.
    pub running: Running,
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
        self.running = Running::on_install(report);
        self.unidentified.clear();
        for machine in &report.machines {
            match machine.id {
                Some(id) => {
                    let highest = self.identified.entry(id).or_default();
                    *highest = (*highest).max(machine.sessions);
                }
                None => self.unidentified.push(machine.clone()),
            }
        }
    }
}
