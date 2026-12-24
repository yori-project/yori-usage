//! The totals of finished days, weeks and months.

mod activity;
mod identified;
mod people;
pub mod period;
mod recent;
pub mod software;
pub mod spread;
mod text;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use anyhow::Context;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use self::activity::{InstallActivity, by_install};
use self::identified::identified_machines;
use self::people::machines_per_person;
use self::period::{Period, PeriodKind, finished_periods};
pub use self::recent::recent;
use self::software::{Running, Software};
use self::spread::Spread;
use crate::report::UsageId;
use crate::store::{Store, StoredReport, oldest_day_kept, utc_day};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Totals {
    pub period: Period,
    pub installs: u32,
    /// An estimate: installs that reported the same machine are one person's.
    pub people: u32,
    pub machines: MachineCount,
    pub machines_per_person: Spread,
    /// Each machine's highest count. Machines never reached are left out.
    pub sessions_per_machine: Spread,
    /// What each install ran by its last report.
    pub installs_running: Software,
    pub machines_running: Software,
    /// None when the period before is no longer kept whole.
    pub came_back: Option<CameBack>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct MachineCount {
    pub identified: u32,
    pub unidentified: u32,
}

impl MachineCount {
    pub fn all(&self) -> u32 {
        self.identified + self.unidentified
    }
}

/// Of the installs in the period before, how many are in this one.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct CameBack {
    pub installs: u32,
    pub of: u32,
}

/// Computes, stores and prints the totals of every finished period that has
/// none and still has its reports.
pub fn run(store: &dyn Store, now: Timestamp, output: &mut dyn Write) -> anyhow::Result<()> {
    let today = utc_day(now);
    let oldest_day = oldest_day_kept(today);
    let finished = finished_periods(oldest_day, today);
    let stored = store.with_totals(&finished).context("looking for stored totals")?;
    let missing: Vec<Period> = finished.difference(&stored).copied().collect();
    if missing.is_empty() {
        writeln!(output, "Every finished period has its totals.")?;
        return Ok(());
    }

    let reports = store.reports(oldest_day, today.saturating_sub(1.day())).context("reading reports")?;
    let new_installs = new_installs_by_day(&reports);
    let mut made = 0;
    for totals in missing.into_iter().filter_map(|period| Totals::of(period, &reports, oldest_day)) {
        store.save_totals(&totals).with_context(|| format!("storing the totals of {}", totals.period))?;
        let new_installs = match totals.period.kind() {
            PeriodKind::Day => new_installs.get(&totals.period.first()).copied().or(Some(0)),
            PeriodKind::Week | PeriodKind::Month => None,
        };
        writeln!(output, "{}", text::describe(&totals, new_installs))?;
        made += 1;
    }
    if made == 0 {
        writeln!(output, "No finished period without totals has a report.")?;
    }
    Ok(())
}

impl Totals {
    /// None when the period has no report. `reports` are all those from
    /// `oldest_day` on, in the order `Store::reports` gives.
    fn of(period: Period, reports: &[StoredReport], oldest_day: Date) -> Option<Self> {
        let installs = by_install(reports_in(period, reports));
        if installs.is_empty() {
            return None;
        }
        let came_back = came_back(&installs, period.before(), reports, oldest_day);
        let installs: Vec<InstallActivity> = installs.into_values().collect();
        let sessions = highest_sessions(&installs);
        let machines_per_person = machines_per_person(&installs);
        let unidentified = || installs.iter().flat_map(|install| &install.unidentified);
        Some(Self {
            period,
            installs: count(installs.len()),
            people: count(machines_per_person.len()),
            machines: MachineCount { identified: count(sessions.len()), unidentified: count(unidentified().count()) },
            machines_per_person: Spread::of(machines_per_person),
            sessions_per_machine: Spread::of(
                sessions.into_values().chain(unidentified().map(|machine| machine.sessions)).flatten().collect(),
            ),
            installs_running: Software::of(installs.iter().map(|install| install.running)),
            machines_running: Software::of(
                identified_machines(reports_in(period, reports))
                    .into_values()
                    .chain(unidentified().map(Running::on_machine)),
            ),
            came_back,
        })
    }
}

fn came_back(
    installs: &BTreeMap<UsageId, InstallActivity>,
    before: Period,
    reports: &[StoredReport],
    oldest_day: Date,
) -> Option<CameBack> {
    if before.first() < oldest_day {
        return None;
    }
    let earlier: BTreeSet<UsageId> = reports_in(before, reports).map(|stored| stored.report.install).collect();
    let returned = earlier.iter().filter(|install| installs.contains_key(install)).count();
    Some(CameBack { installs: count(returned), of: count(earlier.len()) })
}

/// Each identified machine once, with its highest session count from any
/// install.
fn highest_sessions(installs: &[InstallActivity]) -> BTreeMap<UsageId, Option<u32>> {
    let mut machines = BTreeMap::new();
    for (machine, sessions) in installs.iter().flat_map(|install| &install.identified) {
        let highest: &mut Option<u32> = machines.entry(*machine).or_default();
        *highest = (*highest).max(*sessions);
    }
    machines
}

/// How many installs reported for the first time on each day, as far as the
/// kept reports tell.
fn new_installs_by_day(reports: &[StoredReport]) -> BTreeMap<Date, u32> {
    let mut seen = BTreeSet::new();
    let mut new_installs = BTreeMap::new();
    for stored in reports {
        if seen.insert(stored.report.install) {
            *new_installs.entry(stored.day).or_default() += 1;
        }
    }
    new_installs
}

fn reports_in(period: Period, reports: &[StoredReport]) -> impl Iterator<Item = &StoredReport> {
    reports.iter().filter(move |stored| period.contains(stored.day))
}

fn count(length: usize) -> u32 {
    u32::try_from(length).expect("fewer than four billion were reported")
}

#[cfg(test)]
mod tests;
