//! Daemon de jevalon: proxy transparente de System One, bus de eventos y WebSocket.

pub mod auth;
pub mod bus;
pub mod config;
pub mod proxy;
pub mod ws;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use bus::Bus;
use config::Config;
use std::sync::Arc;

const BODY_LIMIT: usize = 64 * 1024;
const BUS_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub bus: Bus,
    pub http: reqwest::Client,
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        Self { cfg: Arc::new(cfg), bus: Bus::new(BUS_CAPACITY), http: reqwest::Client::new() }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/{backend}/v1/systemone", post(proxy::named))
        .route("/v1/systemone", post(proxy::default))
        .route("/events", get(ws::events))
        .route("/healthz", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), auth::require_token))
        .with_state(state)
}

pub async fn serve(cfg: Config) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(cfg.addr).await?;
    axum::serve(listener, router(AppState::new(cfg)))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
