//! The ignored ones run against Google's Firestore emulator, named by
//! `FIRESTORE_EMULATOR_HOST`. Each uses days of its own, as they share the
//! emulator's database.

use jiff::civil::date;

use super::*;
use crate::report::tests::{usage_id, version};
use crate::report::{Machine, Report, System};
use crate::totals::period::PeriodKind;

fn emulator() -> Firestore {
    assert!(std::env::var_os("FIRESTORE_EMULATOR_HOST").is_some(), "FIRESTORE_EMULATOR_HOST isn't set");
    Firestore::from_environment().unwrap()
}

fn stored(day: Date, install: u128, machines: Vec<Machine>) -> StoredReport {
    StoredReport { day, report: Report { install: usage_id(install), system: None, version: None, machines } }
}

fn machine(id: Option<u128>, sessions: Option<u32>) -> Machine {
    Machine { id: id.map(usage_id), sessions, ..Machine::default() }
}

#[test]
#[ignore = "needs the Firestore emulator"]
fn a_later_report_of_the_day_replaces_the_earlier() {
    let store = emulator();
    let day = date(2001, 1, 1);
    let earlier = stored(day, 1, vec![machine(Some(7), Some(3)), machine(None, None)]);
    let later = stored(day, 1, vec![machine(Some(7), None), machine(None, Some(100_000)), machine(None, None)]);
    let next_day = stored(date(2001, 1, 2), 1, vec![]);
    for report in [&earlier, &later, &next_day] {
        store.save_report(report).unwrap();
    }
    assert_eq!(store.reports(day, day).unwrap(), std::slice::from_ref(&later));
    assert_eq!(store.reports(day, next_day.day).unwrap(), [later, next_day]);
}

#[test]
#[ignore = "needs the Firestore emulator"]
fn a_stored_document_holds_nothing_else() {
    let store = emulator();
    let day = date(2002, 1, 1);
    let ran = Machine { system: Some(System::Linux), version: version("0.1.30"), ..machine(Some(7), Some(3)) };
    let mut report = stored(day, 1, vec![ran]);
    (report.report.system, report.report.version) = (Some(System::Macos), version("0.1.31"));
    store.save_report(&report).unwrap();
    let documents = store.page_of_reports(day, day, None).unwrap();
    assert_eq!(documents.len(), 1);
    assert_eq!(documents[0]["name"], json!(store.documents.report(&report)));
    assert_eq!(documents[0]["fields"], report_fields(&report));
    assert_eq!(store.reports(day, day).unwrap(), [report]);
}

#[test]
fn a_page_of_the_fullest_reports_fits_in_an_answer() {
    let fullest = Machine {
        system: Some(System::Windows),
        version: version("99999.99999.99999"),
        ..machine(Some(7), Some(100_000))
    };
    let mut report = stored(date(2005, 1, 1), 1, vec![fullest; 256]);
    (report.report.system, report.report.version) = (Some(System::Windows), version("99999.99999.99999"));
    let name = Documents::of(&"p".repeat(30)).report(&report);
    let answer = json!([{ "document": { "name": name, "fields": report_fields(&report) } }]);
    let bytes = serde_json::to_vec_pretty(&answer).unwrap().len();
    assert!((bytes * REPORTS_A_PAGE) as u64 <= MOST_ANSWER_BYTES, "a report is {bytes} bytes");
}

#[test]
#[ignore = "needs the Firestore emulator"]
fn reports_are_read_past_the_first_page_in_the_order_of_their_days() {
    let store = emulator();
    let (first, second) = (date(2003, 1, 1), date(2003, 1, 2));
    let installs = REPORTS_A_PAGE as u128 / 2 + 1;
    let reports: Vec<StoredReport> =
        [first, second].iter().flat_map(|day| (0..installs).map(|install| stored(*day, install, vec![]))).collect();
    for report in reports.iter().rev() {
        store.save_report(report).unwrap();
    }
    assert!(store.reports(first, second).unwrap() == reports);
}

#[test]
#[ignore = "needs the Firestore emulator"]
fn totals_are_found_once_stored() {
    let store = emulator();
    let day = date(2004, 1, 1);
    store.save_report(&stored(day, 1, vec![machine(Some(7), Some(3))])).unwrap();
    crate::totals::run(&store, "2004-01-02T01:00:00Z".parse().unwrap(), &mut Vec::new()).unwrap();
    let [counted, uncounted] = [day, date(2004, 1, 2)].map(|day| Period::containing(day, PeriodKind::Day));
    assert_eq!(store.with_totals(&BTreeSet::from([counted, uncounted])).unwrap(), BTreeSet::from([counted]));
}

#[test]
#[ignore = "needs the Firestore emulator"]
fn totals_stored_without_systems_and_releases_stay_as_they_are() {
    let store = emulator();
    let [earlier, later] = [date(2006, 1, 1), date(2006, 1, 2)];
    for day in [earlier, later] {
        let mut report = stored(day, 1, vec![]);
        (report.report.system, report.report.version) = (Some(System::Macos), version("0.1.31"));
        store.save_report(&report).unwrap();
    }
    let [earlier, later] = [earlier, later].map(|day| store.documents.totals(Period::containing(day, PeriodKind::Day)));
    let without = values::fields_from_json(json!({ "period": "day-2006-01-01", "installs": 1 }));
    store.write(earlier.clone(), without.clone()).unwrap();
    crate::totals::run(&store, "2006-01-03T01:00:00Z".parse().unwrap(), &mut Vec::new()).unwrap();

    let fields = |name: &str| {
        let answers: Vec<Value> = store.call("batchGet", &json!({ "documents": [name] })).unwrap();
        values::fields_to_json(&answers[0]["found"]["fields"]).map(Value::from).unwrap()
    };
    assert_eq!(fields(&earlier), values::fields_to_json(&without).map(Value::from).unwrap());
    assert_eq!(
        fields(&later)["installs_running"],
        json!({
            "systems": { "macos": 1, "linux": 0, "windows": 0, "none": 0 },
            "releases": { "most": [{ "version": "0.1.31", "count": 1 }], "other": 0, "none": 0 },
        })
    );
}
