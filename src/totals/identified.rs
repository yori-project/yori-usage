//! What each machine with an ID ran, whichever installs reported it.

use std::collections::BTreeMap;

use super::software::Running;
use crate::report::UsageId;
use crate::store::StoredReport;

/// A machine's release is the one in the last report that reached it, even if
/// that says none: a local build after a release is a local build. Its system
/// is the last one any report says. `reports` are in the order of their days
/// and then of their installs' IDs, so two installs' word about one machine
/// always has the same answer.
pub fn identified_machines<'a>(reports: impl Iterator<Item = &'a StoredReport>) -> BTreeMap<UsageId, Running> {
    let mut machines: BTreeMap<UsageId, Running> = BTreeMap::new();
    for machine in reports.flat_map(|stored| &stored.report.machines) {
        let Some(id) = machine.id else { continue };
        let said = Running::on_machine(machine);
        let running = machines.entry(id).or_default();
        running.system = said.system.or(running.system);
        if machine.sessions.is_some() {
            running.version = said.version;
        }
    }
    machines
}
