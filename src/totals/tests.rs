use jiff::civil::date;

use super::software::{Running, Software};
use super::*;
use crate::report::tests::usage_id;
use crate::report::{Machine, Report, System, Version};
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

/// A system and a version, as a report says them.
type Said = (Option<System>, Option<&'static str>);

const NOTHING: Said = (None, None);

/// The report of an install that runs `said`.
fn running(day: Date, install: u128, said: Said, machines: Vec<Machine>) -> StoredReport {
    let (system, version) = said;
    let version = version.and_then(Version::parse);
    StoredReport { day, report: Report { install: usage_id(install), system, version, machines } }
}

fn machine((id, sessions): Reported, (system, version): Said) -> Machine {
    Machine { id: id.map(usage_id), sessions, system, version: version.and_then(Version::parse) }
}

fn software(said: &[Said]) -> Software {
    Software::of(
        said.iter().map(|(system, version)| Running { system: *system, version: version.and_then(Version::parse) }),
    )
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
fn an_install_runs_what_its_last_report_said_even_if_that_is_nothing() {
    let next = DAY.tomorrow().unwrap();
    let reports = [
        running(DAY, 1, (Some(System::Macos), Some("0.1.31")), vec![]),
        running(DAY, 2, (Some(System::Linux), Some("0.1.31")), vec![]),
        running(next, 1, (Some(System::Macos), Some("0.1.32")), vec![]),
        running(next, 2, NOTHING, vec![]),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    assert_eq!(week.installs_running, software(&[(Some(System::Macos), Some("0.1.32")), NOTHING]));
    assert_ne!(week.installs_running, software(&[]));
}

#[test]
fn a_machine_runs_the_release_of_the_last_report_that_reached_it() {
    let next = DAY.tomorrow().unwrap();
    let last = next.tomorrow().unwrap();
    let linux = Some(System::Linux);
    let reached = (Some(7), Some(1));
    let updated = [
        running(DAY, 1, NOTHING, vec![machine(reached, (linux, Some("0.1.31")))]),
        running(next, 2, NOTHING, vec![machine(reached, (linux, Some("0.1.32")))]),
        running(last, 1, NOTHING, vec![machine((Some(7), None), (None, Some("0.1.33")))]),
    ];
    let week = totals(PeriodKind::Week, DAY, &updated);
    assert_eq!(week.machines_running, software(&[(linux, Some("0.1.32"))]));

    let then_a_local_build = [updated[1].clone(), running(last, 1, NOTHING, vec![machine(reached, NOTHING)])];
    let week = totals(PeriodKind::Week, DAY, &then_a_local_build);
    assert_eq!(week.machines_running, software(&[(linux, None)]));
}

#[test]
fn a_machine_runs_the_last_system_any_report_said_though_it_was_not_reached() {
    let next = DAY.tomorrow().unwrap();
    let reports = [
        running(DAY, 1, NOTHING, vec![machine((Some(7), Some(1)), (Some(System::Linux), None))]),
        running(DAY, 2, NOTHING, vec![machine((Some(7), None), (Some(System::Windows), None))]),
        running(next, 1, NOTHING, vec![machine((Some(7), Some(1)), NOTHING)]),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    assert_eq!(week.machines_running, software(&[(Some(System::Windows), None)]));
}

#[test]
fn of_two_reports_of_a_machine_on_a_day_the_higher_install_id_is_the_later() {
    let said = |install, system, version| {
        running(DAY, install, NOTHING, vec![machine((Some(7), Some(1)), (Some(system), Some(version)))])
    };
    let store = store_of(&[said(2, System::Linux, "0.1.30"), said(1, System::Macos, "0.1.31")]);
    let reports = store.reports(DAY, DAY).unwrap();
    let day = totals(PeriodKind::Day, DAY, &reports);
    assert_eq!(day.machines_running, software(&[(Some(System::Linux), Some("0.1.30"))]));
}

#[test]
fn machines_without_an_id_run_what_the_last_report_of_each_install_said() {
    let next = DAY.tomorrow().unwrap();
    let (linux, windows) = (Some(System::Linux), Some(System::Windows));
    let unidentified = |sessions, said| machine((None, sessions), said);
    let reports = [
        running(DAY, 1, NOTHING, vec![unidentified(Some(1), (windows, Some("0.1.30")))]),
        running(DAY, 2, NOTHING, vec![unidentified(Some(1), (windows, Some("0.1.31")))]),
        running(
            next,
            1,
            NOTHING,
            vec![unidentified(Some(1), (linux, Some("0.1.32"))), unidentified(None, (linux, Some("0.1.33")))],
        ),
    ];
    let week = totals(PeriodKind::Week, DAY, &reports);
    let expected = [(windows, Some("0.1.31")), (linux, Some("0.1.32")), (linux, None)];
    assert_eq!(week.machines_running, software(&expected));
}

#[test]
fn reports_that_never_say_a_system_or_release_are_counted_as_none_said() {
    let reports = [
        stored(DAY, 1, &[(Some(7), Some(1)), (None, None)]),
        running(DAY, 2, (Some(System::Macos), Some("0.1.31")), vec![]),
    ];
    let day = totals(PeriodKind::Day, DAY, &reports);
    assert_eq!((day.installs, day.machines), (2, machines(1, 1)));
    assert_eq!(day.installs_running, software(&[NOTHING, (Some(System::Macos), Some("0.1.31"))]));
    assert_eq!(day.machines_running.systems.none, 2);
    assert_eq!(day.machines_running.releases.none, 2);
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
        running(next, 1, (Some(System::Macos), Some("0.1.31")), vec![]),
        running(next, 2, (Some(System::Linux), Some("0.1.32")), vec![]),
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
  installs by system    macOS: 1, Linux: 1, Windows: 0, none said: 1
  installs by release   0.1.32: 1, 0.1.31: 1, other: 0, none said: 1
  machines by system    macOS: 0, Linux: 0, Windows: 0, none said: 0
  machines by release   other: 0, none said: 0
  came back             1 of 1
  new installs          2
";
    assert!(printed.contains(expected), "{printed}");
}

fn recent_on(store: &MemoryStore, time: &str) -> Vec<(String, u32)> {
    let recent = recent(store, time.parse().unwrap()).unwrap();
    recent.iter().map(|totals| (totals.period.to_string(), totals.installs)).collect()
}

fn named(expected: &[(&str, u32)]) -> Vec<(String, u32)> {
    expected.iter().map(|(name, installs)| ((*name).to_owned(), *installs)).collect()
}

#[test]
fn recent_totals_include_the_day_week_and_month_so_far() {
    let store = store_of(&[stored(DAY, 1, &[]), stored(date(2026, 12, 1), 2, &[])]);
    assert_eq!(
        recent_on(&store, "2026-12-01T09:00:00Z"),
        named(&[
            ("day-2026-11-30", 1),
            ("day-2026-12-01", 1),
            ("week-2026-11-30", 2),
            ("month-2026-11", 1),
            ("month-2026-12", 1)
        ]),
    );
}

#[test]
fn stored_totals_are_shown_as_stored() {
    let store = store_of(&[stored(DAY, 1, &[])]);
    run_on(&store, date(2026, 12, 1));
    store.save_report(&stored(DAY, 2, &[])).unwrap();
    assert_eq!(recent_on(&store, "2026-12-01T09:00:00Z")[0], ("day-2026-11-30".to_owned(), 1));
}

#[test]
fn stored_totals_are_shown_after_their_reports_are_gone() {
    let store = store_of(&[stored(DAY, 1, &[])]);
    run_on(&store, date(2026, 12, 7));
    let totals_only = MemoryStore::default();
    for totals in store.all_totals().values() {
        totals_only.save_totals(totals).unwrap();
    }
    assert_eq!(
        recent_on(&totals_only, "2027-04-01T09:00:00Z"),
        named(&[("week-2026-11-30", 1), ("month-2026-11", 1)]),
        "the day itself is older than the days shown",
    );
}

#[test]
fn recent_totals_say_who_came_back_since_the_period_before() {
    let store = store_of(&[stored(DAY, 1, &[]), stored(date(2026, 12, 6), 1, &[]), stored(date(2026, 12, 8), 1, &[])]);
    let recent = recent(&store, "2026-12-08T09:00:00Z".parse().unwrap()).unwrap();
    let came_back = |name: &str| {
        let totals = recent.iter().find(|totals| totals.period.to_string() == name).unwrap();
        totals.came_back.clone()
    };
    for period in ["week-2026-12-07", "month-2026-12"] {
        assert_eq!(came_back(period), Some(CameBack { installs: 1, of: 1 }), "{period}");
    }
}

#[test]
fn a_finished_period_the_nightly_run_missed_is_shown() {
    let store = store_of(&[stored(DAY, 1, &[])]);
    let periods = recent_on(&store, "2027-01-02T09:00:00Z");
    assert_eq!(periods, named(&[("day-2026-11-30", 1), ("week-2026-11-30", 1), ("month-2026-11", 1)]));
}
