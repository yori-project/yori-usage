//! Bars of what ran on the latest day: systems, releases and sessions.

use crate::totals::Totals;
use crate::totals::software::{Releases, Systems};
use crate::totals::spread::Spread;

const NOT_SAID: &str = "Not said";

type Bar = (String, u32);

pub fn cards(totals: &Totals) -> String {
    let (installs, machines) = (&totals.installs_running, &totals.machines_running);
    let cards = [
        card("Machines by system", systems(&machines.systems)),
        card("Machines by Yori version", releases(&machines.releases)),
        card("Machines by number of sessions", sessions(&totals.sessions_per_machine)),
        card("App by system", systems(&installs.systems)),
        card("App by Yori version", releases(&installs.releases)),
    ];
    format!("<section class=\"cards\">{}</section>", cards.concat())
}

fn card(title: &str, bars: Vec<Bar>) -> String {
    let longest = bars.iter().map(|(_, count)| *count).max().unwrap_or(0).max(1);
    let rows: String = bars.iter().map(|bar| row(bar, longest)).collect();
    format!("<div class=\"card\"><h2>{title}</h2><dl>{rows}</dl></div>")
}

fn row((name, count): &Bar, longest: u32) -> String {
    let percent = f64::from(*count) * 100.0 / f64::from(longest);
    let class = if name == NOT_SAID { "bar unsaid" } else { "bar" };
    format!(
        "<div><dt>{name}</dt><dd><svg class=\"{class}\" aria-hidden=\"true\">\
         <rect width=\"{percent:.1}%\" height=\"100%\" rx=\"3\"/></svg><b>{count}</b></dd></div>"
    )
}

fn systems(systems: &Systems) -> Vec<Bar> {
    let Systems { macos, linux, windows, none } = *systems;
    let mut bars = vec![("macOS".to_owned(), macos), ("Linux".to_owned(), linux), ("Windows".to_owned(), windows)];
    bars.extend(if_any(NOT_SAID, none));
    bars
}

fn releases(releases: &Releases) -> Vec<Bar> {
    let mut bars: Vec<Bar> = releases.most.iter().map(|release| (release.version.to_string(), release.count)).collect();
    bars.extend(if_any("Other", releases.other));
    bars.extend(if_any(NOT_SAID, releases.none));
    bars
}

fn sessions(spread: &Spread) -> Vec<Bar> {
    let Spread { none, one, two, three_to_five, six_to_ten, eleven_to_twenty, more, median: _ } = *spread;
    let names = ["0", "1", "2", "3–5", "6–10", "11–20", "More"];
    let counts = [none, one, two, three_to_five, six_to_ten, eleven_to_twenty, more];
    names.map(str::to_owned).into_iter().zip(counts).collect()
}

fn if_any(name: &str, count: u32) -> Option<Bar> {
    (count > 0).then(|| (name.to_owned(), count))
}
