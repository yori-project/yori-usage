use axum::body::{Body, to_bytes};
use axum::http::Request;
use jiff::civil::date;
use tower::ServiceExt;

use super::*;
use crate::report::tests::{usage_id, version};
use crate::report::{Machine, Report, System};
use crate::store::StoredReport;
use crate::store::memory::MemoryStore;
use crate::totals::Totals;

const INSTALL: u128 = 0x9f2c_0000_0000_0000_0000_0000_0000_0001;
const MACHINE: u128 = 0x41ab_0000_0000_0000_0000_0000_0000_0001;

fn report() -> Report {
    let machine = |id: u128, sessions, system| Machine {
        id: Some(usage_id(id)),
        sessions,
        system,
        version: sessions.and(version("0.1.31")),
    };
    Report {
        install: usage_id(INSTALL),
        system: Some(System::Macos),
        version: version("0.1.31"),
        machines: vec![machine(MACHINE, Some(3), Some(System::Linux)), machine(MACHINE + 1, None, None)],
    }
}

fn totals_on(days: &[(i16, i8, i8)], now: &str) -> Vec<Totals> {
    let store = MemoryStore::default();
    for (year, month, day) in days {
        store.save_report(&StoredReport { day: date(*year, *month, *day), report: report() }).unwrap();
    }
    recent(&store, now.parse().unwrap()).unwrap()
}

async fn get_page(store: MemoryStore, path: &str) -> (Response, String) {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let answer = routes(Arc::new(store)).oneshot(request).await.unwrap();
    let (parts, body) = answer.into_parts();
    let body = String::from_utf8(to_bytes(body, usize::MAX).await.unwrap().to_vec()).unwrap();
    (Response::from_parts(parts, Body::empty()), body)
}

#[tokio::test]
async fn the_page_shows_counts_and_no_id() {
    let store = MemoryStore::default();
    store.save_report(&StoredReport::arrived(report(), Timestamp::now())).unwrap();
    let (answer, page) = get_page(store, "/").await;
    assert_eq!(answer.status(), StatusCode::OK);
    assert!(page.contains("<p>Machines</p><strong>2</strong>"), "{page}");
    assert!(page.contains("<dt>0.1.31</dt>"), "{page}");
    for id in [usage_id(INSTALL), usage_id(MACHINE), usage_id(MACHINE + 1)] {
        assert!(!page.contains(&id.to_string()), "{id} is on the page");
    }
}

#[tokio::test]
async fn nothing_runs_on_the_page_or_is_kept_by_the_browser() {
    let (answer, page) = get_page(MemoryStore::default(), "/").await;
    assert!(page.contains("No report has arrived yet."), "{page}");
    assert!(answer.headers()["content-security-policy"].to_str().unwrap().starts_with("default-src 'none'"));
    assert_eq!(answer.headers()["cache-control"], "no-store");
    assert!(!page.contains("<script") && !page.contains("style=\""), "the policy would block it: {page}");
}

#[test]
fn a_day_without_a_report_is_drawn_as_none() {
    let totals = totals_on(&[(2026, 12, 21), (2026, 12, 23)], "2026-12-23T12:00:00Z");
    let page = page::of_totals(&totals, date(2026, 12, 23));
    assert!(page.contains("22 December 2026: 0 people, 0 machines"), "{page}");
    assert!(page.contains("23 December 2026 so far: 1 person, 2 machines"), "{page}");
    assert!(page.contains(r#"points="100.00,50.00 83.33,100.00 66.67,50.00""#), "{page}");
}

#[test]
fn the_newest_period_is_listed_first() {
    let totals = totals_on(&[(2026, 12, 22), (2026, 12, 23)], "2026-12-24T12:00:00Z");
    let page = page::of_totals(&totals, date(2026, 12, 24));
    let names = [
        "<td>23 December 2026</td>",
        "<td>22 December 2026</td>",
        "<td>Week of 21 December 2026 so far</td>",
        "<td>December 2026 so far</td>",
    ];
    let places = names.map(|name| page.find(name).unwrap_or_else(|| panic!("{name} isn't on the page")));
    assert!(places.is_sorted(), "{places:?}");
}
