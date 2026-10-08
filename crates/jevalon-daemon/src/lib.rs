//! Daemon de jevalon: proxy transparente de System One, bus de eventos y WebSocket.

pub mod auth;
pub mod bus;
pub mod config;
pub mod decide;
pub mod flowrun;
pub mod flows;
pub mod hub;
pub mod mock;
pub mod probe;
pub mod proxy;
mod rng;
pub mod simulate;
pub mod ws;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};
use bus::Bus;
use config::Config;
use flows::Registry;
use std::future::Future;
use std::sync::Arc;

const BODY_LIMIT: usize = 64 * 1024;
const BUS_CAPACITY: usize = 1024;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub bus: Bus,
    pub http: reqwest::Client,
    pub flows: Arc<Registry>,
    pub capabilities: Arc<hub::CapRegistry>,
    /// Identifica este arranque del proceso en el `trace_id` de `BACKENDS`.
    pub boot: Arc<str>,
}

impl AppState {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg: Arc::new(cfg),
            bus: Bus::new(BUS_CAPACITY),
            http: reqwest::Client::new(),
            flows: Arc::new(Registry::new()),
            capabilities: Arc::new(hub::CapRegistry::new()),
            boot: bus::new_trace_id().into(),
        }
    }

    /// Carga `flows_dir` y vigila los cambios mientras viva el vigilante devuelto.
    pub fn load_flows(&self) -> notify::Result<notify::RecommendedWatcher> {
        self.flows.load_dir(&self.cfg.flows_dir, &self.cfg, &self.bus);
        self.flows.clone().watch(self.cfg.clone(), self.bus.clone())
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/{backend}/v1/systemone", post(proxy::named))
        .route("/v1/systemone", post(proxy::default))
        .route("/v1/decide/{flow}", post(decide::decide))
        .route("/v1/flows", get(decide::flows))
        .route("/v1/hub", post(hub::route::hub))
        .route("/v1/hub/capabilities", get(hub::route::capabilities))
        .route("/events", get(ws::events))
        .route("/healthz", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), auth::require_token))
        .with_state(state)
}

pub async fn serve(cfg: Config) -> std::io::Result<()> {
    run(cfg, false, async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
}

/// Como `serve`, pero sin escribir en stdout ni stderr (no estropea una TUI) y con parada a voluntad.
pub async fn serve_quiet(cfg: Config, shutdown: impl Future<Output = ()> + Send + 'static) -> std::io::Result<()> {
    run(cfg, true, shutdown).await
}

async fn run(cfg: Config, quiet: bool, shutdown: impl Future<Output = ()> + Send + 'static) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(cfg.addr).await?;
    let addr = listener.local_addr()?;
    let state = AppState::new(cfg);
    let watcher = state.load_flows();
    if !quiet {
        let _ = watcher.as_ref().map_err(|e| eprintln!("sin recarga en caliente: {e}"));
        report_flows(&state);
        println!("jevalon escuchando en http://{addr}");
    }
    let _watcher = watcher.ok();
    axum::serve(listener, router(state)).with_graceful_shutdown(shutdown).await
}

/// Una línea por flujo cargado o inválido, y aviso si falta el directorio. Nunca claves ni tokens.
fn report_flows(state: &AppState) {
    let dir = &state.cfg.flows_dir;
    if !dir.is_dir() {
        eprintln!("aviso: no existe el directorio de flujos {}", dir.display());
    }
    let list = state.flows.list();
    for (name, flow) in list["flows"].as_object().into_iter().flatten() {
        let nodes = flow["nodes"].as_object().map_or(0, |n| n.len());
        println!("flujo cargado: {name} ({nodes} nodos)");
    }
    for (name, reason) in list["invalid"].as_object().into_iter().flatten() {
        println!("flujo inválido: {name}: {}", reason.as_str().unwrap_or_default());
    }
}
