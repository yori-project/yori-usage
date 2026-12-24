//! A line chart of people and machines on each day. Pointing at a day says
//! its figures. Places are percentages of the plot, so it fits any width.

use jiff::ToSpan;
use jiff::civil::Date;

use super::wording;
use crate::totals::Totals;
use crate::totals::period::{Period, PeriodKind};

/// So that a first day or two isn't stretched over the whole plot.
const FEWEST_DAYS: usize = 7;
const MOST_DAY_LABELS: usize = 5;

/// The figures of one day, 0 for a day without a report.
struct Day {
    day: Date,
    people: u32,
    machines: u32,
}

struct Plot {
    days: Vec<Day>,
    top: u32,
}

/// `totals` are of days, in order, and at least one.
pub fn card(totals: &[&Totals], today: Date) -> String {
    let plot = Plot::of(totals);
    let latest = plot.days.last().expect("a plot has a day");
    format!(
        "<section class=\"card\"><h2>People and machines each day</h2>\
         <p class=\"key\"><span class=\"people\">People, estimated</span><span class=\"machines\">Machines</span></p>\
         <svg class=\"trend\" role=\"img\" aria-label=\"People and machines each day. On {}: {}.\">{}{}{}{}</svg></section>",
        wording::short_day(latest.day),
        latest.figures(),
        plot.scale(),
        plot.line("people", |day| day.people),
        plot.line("machines", |day| day.machines),
        plot.readouts(today),
    )
}

impl Day {
    fn figures(&self) -> String {
        let people = wording::counted(self.people, "person", "people");
        format!("{people}, {}", wording::counted(self.machines, "machine", "machines"))
    }
}

impl Plot {
    fn of(totals: &[&Totals]) -> Self {
        let first = totals.first().expect("there is a day").period.first();
        let last = totals.last().expect("there is a day").period.first();
        let figures = |day: Date| {
            let totals = totals.iter().find(|totals| totals.period.first() == day);
            totals.map_or((0, 0), |totals| (totals.people, totals.machines.all()))
        };
        let days: Vec<Day> = first
            .series(1.day())
            .take_while(|day| *day <= last)
            .map(|day| (day, figures(day)))
            .map(|(day, (people, machines))| Day { day, people, machines })
            .collect();
        let highest = days.iter().map(|day| day.people.max(day.machines)).max().unwrap_or(0);
        Self { days, top: round_up(highest) }
    }

    /// How many days wide the plot is. The last day is at its right edge.
    fn width(&self) -> usize {
        self.days.len().max(FEWEST_DAYS)
    }

    #[allow(clippy::cast_precision_loss, reason = "there are at most a few hundred days")]
    fn across(&self, days_before_last: usize) -> f64 {
        100.0 - days_before_last as f64 * 100.0 / (self.width() - 1) as f64
    }

    fn up(&self, count: u32) -> f64 {
        100.0 - f64::from(count) * 100.0 / f64::from(self.top)
    }

    fn days_from_last(&self) -> impl Iterator<Item = (usize, &Day)> {
        self.days.iter().rev().enumerate()
    }

    /// The lines and numbers behind the figures, and the days below.
    fn scale(&self) -> String {
        let counts = [0, self.top / 2, self.top].map(|count| {
            let y = self.up(count);
            format!(
                "<line class=\"grid\" x2=\"100%\" y1=\"{y:.2}%\" y2=\"{y:.2}%\"/>\
                 <text class=\"count\" x=\"-8\" y=\"{y:.2}%\">{count}</text>"
            )
        });
        let last = self.days.last().expect("a plot has a day").day;
        let step = self.width().div_ceil(MOST_DAY_LABELS);
        let days = (0..self.width()).step_by(step).map(|days_before_last| {
            let day = last.saturating_sub(i64::try_from(days_before_last).unwrap_or(i64::MAX).days());
            let x = self.across(days_before_last);
            format!("<text class=\"day\" x=\"{x:.2}%\" y=\"100%\">{}</text>", wording::short_day(day))
        });
        counts.into_iter().chain(days).collect()
    }

    fn line(&self, class: &str, count: impl Fn(&Day) -> u32) -> String {
        let place = |(before_last, day): (usize, &Day)| (self.across(before_last), self.up(count(day)));
        let points: String = self.days_from_last().map(place).map(|(x, y)| format!("{x:.2},{y:.2} ")).collect();
        let (x, y) = place((0, self.days.last().expect("a plot has a day")));
        format!(
            "<svg class=\"{class}\" viewBox=\"0 0 100 100\" preserveAspectRatio=\"none\">\
             <polyline points=\"{}\"/></svg><circle class=\"{class}\" cx=\"{x:.2}%\" cy=\"{y:.2}%\" r=\"4\"/>",
            points.trim_end()
        )
    }

    /// A strip over each day that shows its figures while pointed at.
    fn readouts(&self, today: Date) -> String {
        let strip = self.across(0) - self.across(1);
        self.days_from_last()
            .map(|(before_last, day)| {
                let x = self.across(before_last);
                let period = Period::containing(day.day, PeriodKind::Day);
                format!(
                    "<g class=\"readout\"><rect x=\"{:.2}%\" width=\"{strip:.2}%\" height=\"100%\"/>\
                     <line x1=\"{x:.2}%\" x2=\"{x:.2}%\" y2=\"100%\"/>\
                     <text x=\"100%\" y=\"-14\">{}: {}</text></g>",
                    x - strip / 2.0,
                    wording::period(period, today),
                    day.figures(),
                )
            })
            .collect()
    }
}

/// An even number at the top, so that half of it is whole: 2, 4, 6, 8, 10,
/// 20, 40 and so on.
fn round_up(highest: u32) -> u32 {
    let mut step: u32 = 2;
    while step.saturating_mul(5) < highest {
        step = step.saturating_mul(10);
    }
    highest.div_ceil(step).max(1).saturating_mul(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_is_even_and_just_above_the_highest() {
        let tops = [0, 1, 2, 3, 9, 10, 11, 101, 313].map(round_up);
        assert_eq!(tops, [2, 2, 2, 4, 10, 10, 20, 200, 400]);
    }
}
