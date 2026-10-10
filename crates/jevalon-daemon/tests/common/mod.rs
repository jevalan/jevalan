#![allow(dead_code)]

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use jevalon_daemon::config::{Backend, Config};
use jevalon_daemon::{AppState, router};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Captured {
    pub headers: HeaderMap,
    pub body: Bytes,
}

pub type Log = Arc<Mutex<Vec<Captured>>>;

#[derive(Clone)]
struct Fake {
    status: u16,
    body: &'static str,
    log: Log,
}

async fn record(State(fake): State<Fake>, headers: HeaderMap, body: Bytes) -> impl IntoResponse {
    fake.log.lock().unwrap().push(Captured { headers, body });
    let status = StatusCode::from_u16(fake.status).unwrap();
    (status, [(header::CONTENT_TYPE, "application/json")], fake.body)
}

/// Backend de mentirijillas: guarda lo que recibe en `/v1/systemone` y responde lo indicado.
pub async fn fake_backend(reply_status: u16, reply_body: &'static str) -> (String, Log) {
    fake_backend_at("/v1/systemone", reply_status, reply_body).await
}

/// Como `fake_backend`, pero escuchando en `path`.
pub async fn fake_backend_at(path: &str, reply_status: u16, reply_body: &'static str) -> (String, Log) {
    let log = Log::default();
    let fake = Fake { status: reply_status, body: reply_body, log: log.clone() };
    let app = Router::new().route(path, post(record)).with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, log)
}

pub async fn start_daemon(cfg: Config) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(AppState::new(cfg));
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}")
}

/// El primer backend de la lista es el predeterminado.
pub fn cfg_with(backends: &[(&str, &str, Option<&str>)], token: Option<&str>) -> Config {
    let map: BTreeMap<String, Backend> = backends
        .iter()
        .map(|(name, url, key)| {
            let backend = Backend {
                url: url.to_string(),
                path: "/v1/systemone".into(),
                api_key: key.map(str::to_string),
                timeout: Duration::from_millis(2000),
            };
            (name.to_string(), backend)
        })
        .collect();
    Config {
        addr: "127.0.0.1:0".parse().unwrap(),
        token: token.map(str::to_string),
        backends: map,
        default_backend: backends[0].0.to_string(),
        flows_dir: "./flows".into(),
        hub: Default::default(),
    }
}

pub const GUARD: &str = include_str!("../../../../flows/agent-guard.yaml");
pub const ROUTE: &str = include_str!("../../../../flows/model-route.yaml");

/// Directorio temporal que se borra al soltarse.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn with(files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("jevalon-test-{}", jevalon_daemon::bus::new_trace_id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Guion del backend: nodo (nombre de la única pregunta) -> (status, body). Lo no guionizado da 500.
pub type Script = Arc<Mutex<HashMap<String, (u16, String)>>>;

async fn scripted(State(script): State<Script>, body: Bytes) -> impl IntoResponse {
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let node = json["questions"].as_object().and_then(|q| q.keys().next().cloned()).unwrap_or_default();
    let (status, text) = script.lock().unwrap().get(&node).cloned().unwrap_or((500, String::new()));
    (StatusCode::from_u16(status).unwrap(), [(header::CONTENT_TYPE, "application/json")], text)
}

pub async fn scripted_backend() -> (String, Script) {
    let script = Script::default();
    let app = Router::new().route("/v1/systemone", post(scripted)).with_state(script.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, script)
}

pub fn say(script: &Script, node: &str, status: u16, body: String) {
    script.lock().unwrap().insert(node.into(), (status, body));
}

/// Respuesta System One válida a la pregunta `node`.
pub fn answer(node: &str, ty: &str, value: serde_json::Value, confidence: f64) -> String {
    serde_json::json!({ "answers": { node: { "type": ty, ty: value, "confidence": confidence } } }).to_string()
}

/// Daemon con los flujos de `dir` cargados y vigilados; ambos backends de los ejemplos apuntan a `backend`.
pub async fn start_with_flows(backend: &str, dir: &TempDir) -> String {
    let mut cfg =
        cfg_with(&[("ollama", backend, None), ("typesafe", backend, None), ("openrouter", backend, None)], None);
    cfg.flows_dir = dir.0.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = AppState::new(cfg);
    let watcher = state.load_flows().unwrap();
    tokio::spawn(async move {
        let _watcher = watcher;
        axum::serve(listener, router(state)).await
    });
    format!("http://{addr}")
}

/// Repite `check` cada 100 ms hasta 3 s; sin sleeps fijos.
pub async fn eventually<F, Fut>(mut check: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..30 {
        if check().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}
