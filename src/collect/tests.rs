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

fn post_report(body: impl Into<Body>) -> Request<Body> {
    from("203.0.113.7", body)
}

fn from(forwarded_for: &str, body: impl Into<Body>) -> Request<Body> {
    Request::post("/v1/report").header("x-forwarded-for", forwarded_for).body(body.into()).unwrap()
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
        (Method::GET, "/", 404),
        (Method::GET, "/v1/totals", 404),
        (Method::POST, "/v2/report", 404),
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

    fn with_totals(
        &self,
        _: &std::collections::BTreeSet<Period>,
    ) -> Result<std::collections::BTreeSet<Period>, StoreError> {
        unimplemented!("the web service never reads")
    }

    fn save_totals(&self, _: &Totals) -> Result<(), StoreError> {
        unimplemented!("the web service never makes totals")
    }
}
