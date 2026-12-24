//! Which systems and releases ran, counted over installs or over machines.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::report::{Machine, Report, System, Version};

/// How many releases are counted by name.
const MOST_RELEASES: usize = 20;

/// What one install or one machine ran, as far as it was said.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Running {
    pub system: Option<System>,
    pub version: Option<Version>,
}

impl Running {
    pub fn on_install(report: &Report) -> Self {
        Self { system: report.system, version: report.version }
    }

    /// A machine that wasn't reached has no release: its report can only have
    /// repeated an old one.
    pub fn on_machine(machine: &Machine) -> Self {
        Self { system: machine.system, version: machine.version.filter(|_| machine.sessions.is_some()) }
    }
}

/// Each install or machine counts once by its system and once by its release.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Software {
    pub systems: Systems,
    pub releases: Releases,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Systems {
    pub macos: u32,
    pub linux: u32,
    pub windows: u32,
    /// Those that said none.
    pub none: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Releases {
    /// The releases with the most, newest first. Chosen by count and not by
    /// age, so made-up releases can't push the real ones out.
    pub most: Vec<Release>,
    /// Those of every other release, added up.
    pub other: u32,
    /// Those that said none.
    pub none: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Release {
    pub version: Version,
    pub count: u32,
}

impl Software {
    pub fn of(running: impl IntoIterator<Item = Running>) -> Self {
        let mut systems = Systems::default();
        let mut versions: BTreeMap<Version, u32> = BTreeMap::new();
        let mut no_version = 0;
        for Running { system, version } in running {
            *systems.count_of(system) += 1;
            match version {
                Some(version) => *versions.entry(version).or_default() += 1,
                None => no_version += 1,
            }
        }
        Self { systems, releases: Releases::of(versions, no_version) }
    }
}

impl Systems {
    fn count_of(&mut self, system: Option<System>) -> &mut u32 {
        match system {
            Some(System::Macos) => &mut self.macos,
            Some(System::Linux) => &mut self.linux,
            Some(System::Windows) => &mut self.windows,
            None => &mut self.none,
        }
    }
}

impl Releases {
    /// Of releases with as many, the newer is listed first.
    fn of(versions: BTreeMap<Version, u32>, none: u32) -> Self {
        let mut most: Vec<Release> = versions.into_iter().map(|(version, count)| Release { version, count }).collect();
        most.sort_unstable_by_key(|release| Reverse((release.count, release.version)));
        let other = most.iter().skip(MOST_RELEASES).map(|release| release.count).sum();
        most.truncate(MOST_RELEASES);
        most.sort_unstable_by_key(|release| Reverse(release.version));
        Self { most, other, none }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tests::version;

    fn releases(counts: impl IntoIterator<Item = (Option<Version>, usize)>) -> Releases {
        let running = counts.into_iter().flat_map(|(version, count)| vec![Running { system: None, version }; count]);
        Software::of(running).releases
    }

    fn patch(number: usize) -> Option<Version> {
        version(&format!("0.1.{number}"))
    }

    #[test]
    fn each_system_and_none_said_are_counted() {
        let systems = [Some(System::Macos), Some(System::Linux), Some(System::Windows), None, Some(System::Linux)];
        let software = Software::of(systems.map(|system| Running { system, version: None }));
        assert_eq!(software.systems, Systems { macos: 1, linux: 2, windows: 1, none: 1 });
    }

    #[test]
    fn releases_are_listed_newest_first() {
        let releases = releases([(patch(9), 3), (None, 2), (patch(31), 1), (patch(10), 2)]);
        let listed: Vec<_> = releases.most.iter().map(|release| (Some(release.version), release.count)).collect();
        assert_eq!(listed, [(patch(31), 1), (patch(10), 2), (patch(9), 3)]);
        assert_eq!((releases.other, releases.none), (0, 2));
    }

    #[test]
    fn made_up_releases_do_not_push_out_those_with_more() {
        let real = (1..=19).map(|number| (patch(number), 2));
        let made_up = (100..105).map(|number| (patch(number), 1));
        let releases = releases(real.chain(made_up));
        assert_eq!(releases.most.len(), 20);
        assert_eq!(Some(releases.most[0].version), patch(104), "of releases with as many, the newest is listed");
        assert_eq!(Some(releases.most[1].version), patch(19));
        assert_eq!(Some(releases.most[19].version), patch(1));
        assert_eq!(releases.other, 4);
    }

    #[test]
    fn twenty_releases_leave_no_other() {
        let releases = releases((1..=20).map(|number| (patch(number), 1)));
        assert_eq!((releases.most.len(), releases.other), (20, 0));
    }
}
