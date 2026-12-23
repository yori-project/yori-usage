//! Totals as the owner reads them.

use super::Totals;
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
