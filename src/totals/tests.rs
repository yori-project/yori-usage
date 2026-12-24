use jiff::civil::date;

use super::*;
use crate::report::tests::usage_id;
use crate::report::{Machine, Report};
use crate::store::memory::MemoryStore;

/// A machine's ID and its sessions.
type Reported = (Option<u128>, Option<u32>);

fn stored(day: Date, install: u128, machines: &[Reported]) -> StoredReport {
    let machines = machines
        .iter()
        .map(|(id, sessions)| Machine { id: id.map(usage_id), sessions: *sessions, ..Machine::default() })
        .collect();
    StoredReport { day, report: Report { install: usage_id(install), system: None, version: None, machines } }
}

fn store_of(reports: &[StoredReport]) -> MemoryStore {
    let store = MemoryStore::default();
    for report in reports {
        store.save_report(report).unwrap();
    }
    store
}

/// What a run at 01:00 on `today` prints.
fn run_on(store: &MemoryStore, today: Date) -> String {
    let mut printed = Vec::new();
    run(store, format!("{today}T01:00:00Z").parse().unwrap(), &mut printed).unwrap();
    String::from_utf8(printed).unwrap()
}

fn totals(kind: PeriodKind, day: Date, reports: &[StoredReport]) -> Totals {
    Totals::of(Period::containing(day, kind), reports, date(2026, 1, 1)).unwrap()
}

fn machines(identified: u32, unidentified: u32) -> MachineCount {
    MachineCount { identified, unidentified }
}

const DAY: Date = date(2026, 11, 30);

#[test]
fn two_reports_from_an_install_in_a_day_count_once() {
    let store = store_of(&[stored(DAY, 1, &[(Some(7), Some(9))]), stored(DAY, 1, &[(Some(7), Some(2))])]);
    let day = totals(PeriodKind::Day, DAY, &store.all_reports());
    assert_eq!((day.installs, day.people, day.machines), (1, 1, machines(1, 0)));
    assert_eq!(day.sessions_per_machine, Spread::of(vec![2]));
}

#[test]
fn two_installs_sharing_a_machine_are_one_person_and_one_machine() {
    let day = totals(
        PeriodKind::Day,
        DAY,
        &[stored(DAY, 1, &[(Some(7), Some(1))]), stored(DAY, 2, &[(Some(7), Some(4))]), stored(DAY, 3, &[])],
    );
    assert_eq!((day.installs, day.people, day.machines), (3, 2, machines(1, 0)));
    assert_eq!(day.machines_per_person, Spread::of(vec![1, 0]));
    assert_eq!(day.sessions_per_machine, Spread::of(vec![4]));
}

#[test]
fn installs_are_one_person_through_a_chain_of_machines() {
    let reports = [
        stored(DAY, 1, &[(Some(7), None)]),
        stored(DAY, 2, &[(Some(8), None)]),
        stored(DAY, 3, &[(Some(9), None), (None, None)]),
        stored(DAY, 4, &[(Some(8), None), (Some(9), None)]),
        stored(DAY, 5, &[(Some(7), None), (Some(9), None)]),
        stored(DAY, 6, &[(Some(10), None), (Some(10), None)]),
    ];
    let day = totals(PeriodKind::Day, DAY, &reports);
    assert_eq!((day.installs, day.people, day.machines), (6, 2, machines(4, 1)));
    assert_eq!(day.machines_per_person, Spread::of(vec![4, 1]));
}

#[test]
fn a_machine_that_gained_an_id_counts_once() {
    let reports = [
        stored(DAY, 1, &[(None, Some(30)), (None, Some(5))]),
        stored(DAY.tomorrow().unwrap(), 1, &[(Some(7), Some(2)), (None, Some(4))]),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    assert_eq!(week.machines, machines(1, 1));
    assert_eq!(week.machines_per_person, Spread::of(vec![2]));
    assert_eq!(week.sessions_per_machine, Spread::of(vec![2, 4]));
}

#[test]
fn a_machine_has_its_highest_count_and_one_never_reached_is_left_out() {
    let reports = [
        stored(DAY, 1, &[(Some(7), Some(2)), (Some(8), None), (None, None)]),
        stored(DAY.tomorrow().unwrap(), 1, &[(Some(7), None), (Some(8), None), (None, None)]),
        stored(DAY.tomorrow().unwrap(), 2, &[(Some(7), Some(12))]),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    assert_eq!(week.machines, machines(2, 1));
    assert_eq!(week.sessions_per_machine, Spread::of(vec![12]));
}

#[test]
fn a_week_across_the_end_of_a_month_is_whole_and_each_month_has_its_own_days() {
    let december = DAY.tomorrow().unwrap();
    let reports = [
        stored(date(2026, 11, 2), 1, &[]),
        stored(DAY, 1, &[(Some(7), Some(1))]),
        stored(DAY, 2, &[]),
        stored(december, 2, &[]),
        stored(december, 3, &[(Some(8), Some(1))]),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    assert_eq!((week.installs, week.machines), (3, machines(2, 0)));
    let november = totals(PeriodKind::Month, DAY, &reports);
    assert_eq!((november.installs, november.machines), (2, machines(1, 0)));
    let december = totals(PeriodKind::Month, december, &reports);
    assert_eq!((december.installs, december.machines), (2, machines(1, 0)));
    assert_eq!(december.came_back, Some(CameBack { installs: 1, of: 2 }));
}

#[test]
fn who_came_back_is_unknown_once_the_period_before_is_partly_gone() {
    let reports = [stored(DAY, 1, &[]), stored(DAY.tomorrow().unwrap(), 1, &[])];
    let day = Period::containing(DAY.tomorrow().unwrap(), PeriodKind::Day);
    let came_back = |oldest_day| Totals::of(day, &reports, oldest_day).unwrap().came_back;
    assert_eq!(came_back(DAY), Some(CameBack { installs: 1, of: 1 }));
    assert_eq!(came_back(DAY.tomorrow().unwrap()), None);
}

#[test]
fn a_run_makes_what_missed_runs_left_and_nothing_twice() {
    let store = store_of(&[stored(DAY, 1, &[]), stored(date(2026, 12, 2), 1, &[]), stored(date(2026, 12, 2), 2, &[])]);
    let printed = run_on(&store, date(2026, 12, 7));
    let made: Vec<String> = store.all_totals().keys().map(Period::to_string).collect();
    assert_eq!(made, ["day-2026-11-30", "day-2026-12-02", "week-2026-11-30", "month-2026-11"]);
    assert!(made.iter().all(|period| printed.contains(period.as_str())));

    let first_run = store.all_totals();
    assert_eq!(run_on(&store, date(2026, 12, 7)), "No finished period without totals has a report.\n");
    assert_eq!(store.all_totals(), first_run);
}

#[test]
fn today_is_not_counted_yet() {
    let store = store_of(&[stored(DAY, 1, &[])]);
    run_on(&store, DAY);
    assert!(store.all_totals().is_empty());
}

#[test]
fn a_period_with_an_expired_day_is_never_computed_though_its_reports_are_there() {
    let store = store_of(&[stored(date(2026, 1, 1), 1, &[]), stored(date(2026, 1, 2), 1, &[])]);
    run_on(&store, date(2026, 4, 2));
    let made: Vec<String> = store.all_totals().keys().map(Period::to_string).collect();
    assert_eq!(made, ["day-2026-01-02"]);
}

#[test]
fn a_day_is_printed_with_its_new_installs() {
    let next = DAY.tomorrow().unwrap();
    let store = store_of(&[
        stored(DAY, 1, &[(None, Some(3))]),
        stored(next, 1, &[]),
        stored(next, 2, &[]),
        stored(next, 3, &[]),
    ]);
    let printed = run_on(&store, date(2026, 12, 2));
    let expected = "\
day-2026-12-01
  installs              3
  people, estimated     3
  machines              0 with an ID, 0 without
  machines per person   0: 3, 1: 0, 2: 0, 3-5: 0, 6-10: 0, 11-20: 0, more: 0; median 0
  sessions per machine  0: 0, 1: 0, 2: 0, 3-5: 0, 6-10: 0, 11-20: 0, more: 0; median none
  came back             1 of 1
  new installs          2
";
    assert!(printed.contains(expected), "{printed}");
}
