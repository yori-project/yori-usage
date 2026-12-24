//! A web service on `$PORT` until its host tells it to stop.

use std::net::{Ipv4Addr, SocketAddr};

use anyhow::Context;
use axum::Router;
use tokio::signal::unix::{SignalKind, signal};

/// `doing` is what the log says the program does on the port.
#[tokio::main]
pub async fn serve_on_port(doing: &str, routes: Router) -> anyhow::Result<()> {
    let port = std::env::var("PORT").context("PORT isn't set")?.parse().context("PORT isn't a port")?;
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)))
        .await
        .with_context(|| format!("listening on port {port}"))?;
    let mut stop = signal(SignalKind::terminate()).context("waiting for SIGTERM")?;
    eprintln!("{doing} on port {}", listener.local_addr()?.port());
    axum::serve(listener, routes)
        .with_graceful_shutdown(async move {
            stop.recv().await;
        })
        .await
        .context("serving")
}
