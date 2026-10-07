#![allow(dead_code)]

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use jevalon_daemon::config::{Backend, Config};
use jevalon_daemon::{AppState, router};
use std::collections::BTreeMap;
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
    let log = Log::default();
    let fake = Fake { status: reply_status, body: reply_body, log: log.clone() };
    let app = Router::new().route("/v1/systemone", post(record)).with_state(fake);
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
    }
}
