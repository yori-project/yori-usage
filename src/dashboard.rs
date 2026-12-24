//! The owner's page of totals. It holds counts only, never an ID, and it is
//! for a private network: anyone who reaches it can read it.

mod breakdown;
mod page;
mod trend;
mod wording;

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use jiff::Timestamp;

use crate::serve_on_port::serve_on_port;
use crate::store::{Store, utc_day};
use crate::totals::recent;

const STYLE: &str = include_str!("dashboard/style.css");

/// Nothing runs on the page and nothing comes from elsewhere.
const HEADERS: [(HeaderName, &str); 4] = [
    (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'self'; base-uri 'none'; frame-ancestors 'none'"),
    (header::CACHE_CONTROL, "no-store"),
    (header::REFERRER_POLICY, "no-referrer"),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
];

/// Shows the totals on `$PORT` until told to stop.
pub fn serve(store: Arc<dyn Store>) -> anyhow::Result<()> {
    serve_on_port("showing totals", routes(store))
}

fn routes(store: Arc<dyn Store>) -> Router {
    Router::new()
        .route("/", get(show_totals))
        .route("/style.css", get(([(header::CONTENT_TYPE, "text/css")], STYLE)))
        .route("/healthy", get("yes"))
        .with_state(store)
}

async fn show_totals(State(store): State<Arc<dyn Store>>) -> Response {
    let now = Timestamp::now();
    let (status, page) = match tokio::task::spawn_blocking(move || recent(store.as_ref(), now)).await {
        Ok(Ok(totals)) => (StatusCode::OK, page::of_totals(&totals, utc_day(now))),
        Ok(Err(error)) => {
            eprintln!("the totals weren't shown: {error}");
            (StatusCode::SERVICE_UNAVAILABLE, page::of_failure())
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, page::of_failure()),
    };
    (status, HEADERS, Html(page)).into_response()
}

#[cfg(test)]
mod tests;
