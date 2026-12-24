//! Totals as the owner reads them.

use super::Totals;
use super::software::{Releases, Systems};
use super::spread::Spread;

/// `new_installs` is given for a day only.
pub fn describe(totals: &Totals, new_installs: Option<u32>) -> String {
    let mut lines = vec![
        totals.period.to_string(),
        format!("  installs              {}", totals.installs),
        format!("  people, estimated     {}", totals.people),
        format!(
            "  machines              {} with an ID, {} without",
            totals.machines.identified, totals.machines.unidentified
        ),
        format!("  machines per person   {}", describe_spread(&totals.machines_per_person)),
        format!("  sessions per machine  {}", describe_spread(&totals.sessions_per_machine)),
        format!("  installs by system    {}", describe_systems(&totals.installs_running.systems)),
        format!("  installs by release   {}", describe_releases(&totals.installs_running.releases)),
        format!("  machines by system    {}", describe_systems(&totals.machines_running.systems)),
        format!("  machines by release   {}", describe_releases(&totals.machines_running.releases)),
        match &totals.came_back {
            Some(came_back) => format!("  came back             {} of {}", came_back.installs, came_back.of),
            None => "  came back             unknown: the period before is no longer kept".to_owned(),
        },
    ];
    if let Some(new_installs) = new_installs {
        lines.push(format!("  new installs          {new_installs}"));
    }
    lines.join("\n")
}

fn describe_spread(spread: &Spread) -> String {
    let median = spread.median.map_or("none".to_owned(), |median| median.to_string());
    format!(
        "0: {}, 1: {}, 2: {}, 3-5: {}, 6-10: {}, 11-20: {}, more: {}; median {median}",
        spread.none,
        spread.one,
        spread.two,
        spread.three_to_five,
        spread.six_to_ten,
        spread.eleven_to_twenty,
        spread.more
    )
}

fn describe_systems(systems: &Systems) -> String {
    let Systems { macos, linux, windows, none } = systems;
    format!("macOS: {macos}, Linux: {linux}, Windows: {windows}, none said: {none}")
}

fn describe_releases(releases: &Releases) -> String {
    let listed: String =
        releases.most.iter().map(|release| format!("{}: {}, ", release.version, release.count)).collect();
    format!("{listed}other: {}, none said: {}", releases.other, releases.none)
}
