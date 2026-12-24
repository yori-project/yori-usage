//! The web service. It only takes reports: `POST /v2/report` in the shape they
//! have now, and `POST /v1/report` in their first, for the releases that send
//! it. Both are stored alike and count towards one limit.

mod rate_limit;
mod sender;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use jiff::Timestamp;

use self::rate_limit::RateLimiter;
use self::sender::Sender;
use crate::report::{NotAReport, Report};
use crate::serve_on_port::serve_on_port;
use crate::store::{Store, StoredReport};

const MOST_BODY_BYTES: usize = 32 * 1024;

/// How a route reads a body: its shape of a report, or a refusal.
type ParseReport = fn(&[u8]) -> Result<Report, NotAReport>;

struct Collector {
    store: Arc<dyn Store>,
    limiter: Mutex<RateLimiter>,
    started: Instant,
}

/// Takes reports on `$PORT` until told to stop.
pub fn serve(store: Arc<dyn Store>) -> anyhow::Result<()> {
    serve_on_port("taking reports", routes(store))
}

fn routes(store: Arc<dyn Store>) -> Router {
    let collector = Collector { store, limiter: Mutex::default(), started: Instant::now() };
    Router::new()
        .route("/v1/report", post(|state, headers, body| take_report(Report::parse_v1, state, headers, body)))
        .route("/v2/report", post(|state, headers, body| take_report(Report::parse, state, headers, body)))
        .layer(DefaultBodyLimit::max(MOST_BODY_BYTES))
        .with_state(Arc::new(collector))
}

async fn take_report(
    parse: ParseReport,
    State(collector): State<Arc<Collector>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> StatusCode {
    if !collector.allows(Sender::of(&headers)) {
        return StatusCode::TOO_MANY_REQUESTS;
    }
    let body = match body {
        Ok(body) => body,
        Err(rejection) => return rejection.status(),
    };
    let Ok(report) = parse(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    let report = StoredReport::arrived(report, Timestamp::now());
    match tokio::task::spawn_blocking(move || collector.store.save_report(&report)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT,
        Ok(Err(error)) => {
            eprintln!("a report wasn't stored: {error}");
            StatusCode::SERVICE_UNAVAILABLE
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl Collector {
    fn allows(&self, sender: Sender) -> bool {
        let mut limiter = self.limiter.lock().expect("the rate limiter never panics");
        limiter.allows(sender, self.started.elapsed())
    }
}

#[cfg(test)]
mod tests;
