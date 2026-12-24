//! The page's HTML. Everything put in it is a count, a date or a release's
//! number, so nothing needs escaping.

use jiff::civil::Date;

use super::{breakdown, trend, wording};
use crate::totals::Totals;
use crate::totals::period::PeriodKind;

/// `totals` are in the order `recent` gives.
pub fn of_totals(totals: &[Totals], today: Date) -> String {
    let days: Vec<&Totals> = totals.iter().filter(|totals| totals.period.kind() == PeriodKind::Day).collect();
    let Some(latest) = days.last() else {
        return document("<p>No report has arrived yet.</p>");
    };
    document(&format!(
        "<p>Figures are for {}, by UTC day.</p>\n{}\n{}\n{}\n{}\n{MEANING}",
        wording::period(latest.period, today),
        tiles(latest),
        trend::card(&days, today),
        breakdown::cards(latest),
        history(totals, today),
    ))
}

pub fn of_failure() -> String {
    document("<p>The totals can't be read right now. Reload to try again; the service's log says why.</p>")
}

fn document(body: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Yori usage</title>
<link rel="stylesheet" href="/style.css">
</head>
<body>
<h1>Yori usage</h1>
{body}
</body>
</html>
"#
    )
}

fn tiles(totals: &Totals) -> String {
    let tile = |name: &str, value: String| format!("<div class=\"card\"><p>{name}</p><strong>{value}</strong></div>");
    let tiles = [
        tile("People, estimated", totals.people.to_string()),
        tile("Copies of the app", totals.installs.to_string()),
        tile("Machines", totals.machines.all().to_string()),
        tile("Sessions per machine, median", median_sessions(totals)),
    ];
    format!("<section class=\"tiles\">{}</section>", tiles.concat())
}

fn median_sessions(totals: &Totals) -> String {
    totals.sessions_per_machine.median.map_or("—".to_owned(), |median| median.to_string())
}

/// Newest first, and of periods that start together the shorter first.
fn history(totals: &[Totals], today: Date) -> String {
    let mut newest_first: Vec<&Totals> = totals.iter().collect();
    newest_first.sort_by_key(|totals| std::cmp::Reverse(totals.period.first()));
    let rows: String = newest_first.into_iter().map(|totals| history_row(totals, today)).collect();
    format!(
        "<section class=\"card\"><h2>Days, weeks and months</h2><div class=\"scroll\"><table>\
         <thead><tr><th>Period</th><th>People</th><th>Copies of the app</th><th>Machines</th>\
         <th>Median sessions</th><th>Came back</th></tr></thead><tbody>{rows}</tbody></table></div></section>"
    )
}

fn history_row(totals: &Totals, today: Date) -> String {
    let came_back = match &totals.came_back {
        Some(came_back) if came_back.of > 0 => format!("{} of {}", came_back.installs, came_back.of),
        _ => "—".to_owned(),
    };
    format!(
        "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{came_back}</td></tr>\n",
        wording::period(totals.period, today),
        totals.people,
        totals.installs,
        totals.machines.all(),
        median_sessions(totals),
    )
}

const MEANING: &str = r#"<details>
<summary>What the figures mean</summary>
<p>Each copy of the app sends one report on a day it's used, unless its owner turned reports off, so real use is higher. A later report that day replaces the earlier one.</p>
<p>Copies of the app that report the same machine count as one person.</p>
<p>"Not said" is a machine that couldn't be reached, or a copy of Yori from before 0.1.31 or that isn't a release.</p>
<p>"Came back" is how many copies of the app from the period before were used again. It shows "—" where that isn't known.</p>
<p>Anyone can send a false report, so treat these as estimates.</p>
</details>"#;
