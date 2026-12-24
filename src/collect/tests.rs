use std::collections::BTreeSet;
use std::net::Ipv4Addr;

use axum::body::Body;
use axum::http::{Method, Request};
use jiff::civil::Date;
use tower::ServiceExt;

use super::*;
use crate::store::memory::MemoryStore;
use crate::store::{StoreError, utc_day};
use crate::totals::Totals;
use crate::totals::period::Period;

const REPORT: &str = r#"{"install":"9f2c0000000000000000000000000001","machines":[{"id":"41ab0000000000000000000000000001","sessions":3}]}"#;

const REPORT_V2: &str = r#"{"install":"9f2c0000000000000000000000000001","system":"macos","version":"0.1.31","machines":[{"id":"41ab0000000000000000000000000001","sessions":3,"system":"linux","version":"0.1.31"}]}"#;

fn post_report(body: impl Into<Body>) -> Request<Body> {
    from("203.0.113.7", body)
}

fn post_report_v2(body: impl Into<Body>) -> Request<Body> {
    to("/v2/report", "203.0.113.7", body)
}

fn from(forwarded_for: &str, body: impl Into<Body>) -> Request<Body> {
    to("/v1/report", forwarded_for, body)
}

fn to(path: &str, forwarded_for: &str, body: impl Into<Body>) -> Request<Body> {
    Request::post(path).header("x-forwarded-for", forwarded_for).body(body.into()).unwrap()
}

/// The answers to `requests`, one service taking them in turn.
async fn answers(store: Arc<MemoryStore>, requests: impl IntoIterator<Item = Request<Body>>) -> Vec<u16> {
    let service = routes(store);
    let mut answers = Vec::new();
    for request in requests {
        answers.push(service.clone().oneshot(request).await.unwrap().status().as_u16());
    }
    answers
}

async fn assert_refused(request: Request<Body>, status: u16) {
    let store = Arc::new(MemoryStore::default());
    assert_eq!(answers(store.clone(), [request]).await, [status]);
    assert_eq!(store.all_reports(), []);
}

#[tokio::test]
async fn an_accepted_report_is_stored_under_today() {
    let store = Arc::new(MemoryStore::default());
    let before = utc_day(Timestamp::now());
    assert_eq!(answers(store.clone(), [post_report(REPORT)]).await, [204]);
    let after = utc_day(Timestamp::now());
    let [stored] = store.all_reports().try_into().unwrap();
    assert_eq!(stored.report, Report::parse(REPORT.as_bytes()).unwrap());
    assert!((before..=after).contains(&stored.day));
}

#[tokio::test]
async fn a_body_that_is_not_a_report_stores_nothing() {
    assert_refused(post_report(Body::empty()), 400).await;
    assert_refused(post_report(REPORT.replace("sessions", "windows")), 400).await;
}

#[tokio::test]
async fn each_route_takes_its_own_shape() {
    assert_refused(post_report(REPORT_V2), 400).await;
    let store = Arc::new(MemoryStore::default());
    assert_eq!(answers(store.clone(), [post_report_v2(REPORT_V2)]).await, [204]);
    let [stored] = store.all_reports().try_into().unwrap();
    assert_eq!(stored.report, Report::parse(REPORT_V2.as_bytes()).unwrap());
    assert_eq!(answers(store, [post_report_v2(REPORT)]).await, [204]);
}

#[tokio::test]
async fn a_bad_system_or_version_stores_nothing() {
    assert_refused(post_report_v2(REPORT_V2.replace("linux", "plan9")), 400).await;
    assert_refused(post_report_v2(REPORT_V2.replace("0.1.31", "0.1.31-dirty")), 400).await;
}

#[tokio::test]
async fn an_install_has_one_record_a_day_whichever_route_it_used() {
    for (requests, last) in [
        ([post_report(REPORT), post_report_v2(REPORT_V2)], REPORT_V2),
        ([post_report_v2(REPORT_V2), post_report(REPORT)], REPORT),
    ] {
        let store = Arc::new(MemoryStore::default());
        let day_before = utc_day(Timestamp::now());
        assert_eq!(answers(store.clone(), requests).await, [204, 204]);
        if utc_day(Timestamp::now()) == day_before {
            let [stored] = store.all_reports().try_into().unwrap();
            assert_eq!(stored.report, Report::parse(last.as_bytes()).unwrap());
        }
    }
}

#[tokio::test]
async fn the_routes_share_one_limit() {
    let store = Arc::new(MemoryStore::default());
    let requests = (0..300).map(|_| post_report("{}")).chain([post_report_v2(REPORT_V2)]);
    assert_eq!(answers(store.clone(), requests).await.last(), Some(&429));
    assert_eq!(store.all_reports(), []);
}

#[tokio::test]
async fn the_fullest_report_fits_in_a_body() {
    let machine = r#"{"id":"41ab0000000000000000000000000001","sessions":100000,"system":"windows","version":"99999.99999.99999"}"#;
    let machines = vec![machine; 256].join(",");
    let report = format!(
        r#"{{"install":"9f2c0000000000000000000000000001","system":"windows","version":"99999.99999.99999","machines":[{machines}]}}"#
    );
    assert_eq!(answers(Arc::default(), [post_report_v2(report)]).await, [204]);
}

#[tokio::test]
async fn a_body_over_32_kib_stores_nothing() {
    let padded = |length: usize| format!("{REPORT}{}", " ".repeat(length - REPORT.len()));
    assert_refused(post_report(padded(32 * 1024 + 1)), 413).await;
    let store = Arc::new(MemoryStore::default());
    assert_eq!(answers(store, [post_report(padded(32 * 1024))]).await, [204]);
}

#[tokio::test]
async fn the_301st_report_stores_nothing_whatever_the_sender_wrote_in_the_header() {
    let store = Arc::new(MemoryStore::default());
    let report = |number: u32| REPORT.replace("9f2c0000000000000000000000000001", &format!("{number:032x}"));
    let mut requests: Vec<_> =
        (0..301).map(|number| from(&format!("{}, 203.0.113.7", Ipv4Addr::from_bits(number)), report(number))).collect();
    requests.push(from("203.0.113.8", report(301)));
    let answers = answers(store.clone(), requests).await;
    assert!(answers[..300].iter().all(|status| *status == 204));
    assert_eq!(answers[300..], [429, 204]);
    let last = format!("{:032x}", 300);
    assert_eq!(store.all_reports().len(), 301);
    assert!(store.all_reports().iter().all(|stored| stored.report.install.to_string() != last));
}

#[tokio::test]
async fn refused_reports_count_towards_the_limit() {
    let store = Arc::new(MemoryStore::default());
    let requests = (0..300).map(|_| post_report("{}")).chain([post_report(REPORT)]);
    assert_eq!(answers(store.clone(), requests).await.last(), Some(&429));
    assert_eq!(store.all_reports(), []);
}

#[tokio::test]
async fn nothing_else_is_served() {
    for (method, path, status) in [
        (Method::GET, "/v1/report", 405),
        (Method::DELETE, "/v1/report", 405),
        (Method::GET, "/v2/report", 405),
        (Method::GET, "/", 404),
        (Method::GET, "/v1/totals", 404),
        (Method::POST, "/v3/report", 404),
    ] {
        assert_refused(Request::builder().method(method).uri(path).body(REPORT.into()).unwrap(), status).await;
    }
}

#[tokio::test]
async fn a_report_that_could_not_be_stored_is_not_accepted() {
    let answer = routes(Arc::new(BrokenStore)).oneshot(post_report(REPORT)).await.unwrap();
    assert_eq!(answer.status(), StatusCode::SERVICE_UNAVAILABLE);
}

struct BrokenStore;

impl Store for BrokenStore {
    fn save_report(&self, _: &StoredReport) -> Result<(), StoreError> {
        Err(StoreError::Refused(500))
    }

    fn reports(&self, _: Date, _: Date) -> Result<Vec<StoredReport>, StoreError> {
        unimplemented!("the web service never reads")
    }

    fn with_totals(&self, _: &BTreeSet<Period>) -> Result<BTreeSet<Period>, StoreError> {
        unimplemented!("the web service never reads")
    }

    fn totals(&self, _: &BTreeSet<Period>) -> Result<Vec<Totals>, StoreError> {
        unimplemented!("the web service never reads")
    }

    fn save_totals(&self, _: &Totals) -> Result<(), StoreError> {
        unimplemented!("the web service never makes totals")
    }
}
