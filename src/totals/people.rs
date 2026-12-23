//! People, estimated: installs that reported the same machine are one
//! person's.

use std::collections::BTreeMap;

use super::activity::InstallActivity;
use crate::report::UsageId;

/// How many machines each person has, one entry a person. Added up they are
/// all the machines there are: one with an ID counts once, for the one person
/// whose installs reported it.
pub fn machines_per_person(installs: &[InstallActivity]) -> Vec<u32> {
    let mut groups = Groups::of_one_each(installs.len());
    let mut first_reporter: BTreeMap<UsageId, usize> = BTreeMap::new();
    for (index, install) in installs.iter().enumerate() {
        for machine in install.identified.keys() {
            groups.join(*first_reporter.entry(*machine).or_insert(index), index);
        }
    }

    let mut machines: BTreeMap<usize, u32> = BTreeMap::new();
    for (index, install) in installs.iter().enumerate() {
        *machines.entry(groups.leader(index)).or_default() += install.unidentified.len() as u32;
    }
    for reporter in first_reporter.into_values() {
        *machines.entry(groups.leader(reporter)).or_default() += 1;
    }
    machines.into_values().collect()
}

/// Disjoint groups of installs. Each install points to another of its group,
/// and the group's leader to itself.
struct Groups(Vec<usize>);

impl Groups {
    fn of_one_each(count: usize) -> Self {
        Self((0..count).collect())
    }

    /// Shortens the path it walks, so long chains stay cheap.
    fn leader(&mut self, mut install: usize) -> usize {
        while self.0[install] != install {
            self.0[install] = self.0[self.0[install]];
            install = self.0[install];
        }
        install
    }

    fn join(&mut self, one: usize, other: usize) {
        let (one, other) = (self.leader(one), self.leader(other));
        self.0[other] = one;
    }
}
