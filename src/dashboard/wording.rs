//! How the page writes a day, a period and a count.

use jiff::civil::Date;

use crate::totals::period::{Period, PeriodKind};

pub fn period(period: Period, today: Date) -> String {
    let first = period.first();
    let name = match period.kind() {
        PeriodKind::Day => long_day(first),
        PeriodKind::Week => format!("Week of {}", long_day(first)),
        PeriodKind::Month => first.strftime("%B %Y").to_string(),
    };
    if period.contains(today) { format!("{name} so far") } else { name }
}

fn long_day(day: Date) -> String {
    day.strftime("%-d %B %Y").to_string()
}

pub fn short_day(day: Date) -> String {
    day.strftime("%-d %b").to_string()
}

pub fn counted(count: u32, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}
