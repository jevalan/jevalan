//! Backend System One de mentirijillas: respuestas coherentes con cada tipo de pregunta, latencia y fallos a gusto.

use crate::config::{Backend, Config};
use crate::rng::Rng;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

struct Mock {
    rng: Mutex<Rng>,
    latency_ms: (u64, u64),
    fail_rate: f64,
}

/// Levanta el mock en `127.0.0.1:0` y devuelve su URL base.
pub async fn spawn_mock(seed: u64, latency_ms: (u64, u64), fail_rate: f64) -> std::io::Result<String> {
    let mock = Arc::new(Mock { rng: Mutex::new(Rng::new(seed)), latency_ms, fail_rate });
    let app = Router::new().route("/v1/systemone", post(answer)).with_state(mock);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move { axum::serve(listener, app).await });
    Ok(url)
}

/// Configuración de demostración: `typesafe` (con clave ficticia) y `ollama` apuntan a sendos mocks.
pub async fn demo_config(addr: SocketAddr, seed: u64) -> std::io::Result<Config> {
    let mut backends = BTreeMap::new();
    for (i, name) in ["typesafe", "ollama"].into_iter().enumerate() {
        let url = spawn_mock(seed.wrapping_add(i as u64), (30, 400), 0.05).await?;
        let api_key = (name == "typesafe").then(|| "demo-key".to_string());
        backends.insert(name.to_string(), Backend { url, api_key, timeout: Duration::from_secs(5) });
    }
    Ok(Config { addr, token: None, backends, default_backend: "ollama".into(), flows_dir: PathBuf::from("./flows") })
}

async fn answer(State(mock): State<Arc<Mock>>, body: Bytes) -> Response {
    // Todo lo aleatorio se decide antes del primer `await`: el cerrojo no cruza esperas.
    let (delay, fail, reply) = {
        let mut rng = mock.rng.lock().unwrap_or_else(PoisonError::into_inner);
        let delay = rng.range(mock.latency_ms.0, mock.latency_ms.1);
        let fail = rng.unit() < mock.fail_rate;
        (delay, fail, build_reply(&body, &mut rng))
    };
    tokio::time::sleep(Duration::from_millis(delay)).await;
    if fail {
        return reply_json(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "mock failure" }));
    }
    match reply {
        Ok(v) => reply_json(StatusCode::OK, v),
        Err(e) => reply_json(StatusCode::BAD_REQUEST, json!({ "error": e })),
    }
}

fn reply_json(status: StatusCode, v: Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response()
}

fn build_reply(body: &[u8], rng: &mut Rng) -> Result<Value, String> {
    let req: Value = serde_json::from_slice(body).map_err(|e| format!("JSON inválido: {e}"))?;
    let questions = req["questions"].as_object().filter(|q| !q.is_empty()).ok_or("faltan «questions»")?;
    let mut answers = Map::new();
    for (name, q) in questions {
        answers.insert(name.clone(), answer_to(name, q, rng)?);
    }
    let n = questions.len() as u64;
    let usage = json!({ "input_tokens": req["state"].to_string().len() as u64 / 4 + 12 * n, "output_tokens": 4 * n });
    Ok(json!({ "model": req["model"], "answers": answers, "usage": usage }))
}

fn answer_to(name: &str, q: &Value, rng: &mut Rng) -> Result<Value, String> {
    match q["type"].as_str() {
        Some("noul") => {
            // Casi siempre inocuo, de vez en cuando rotundo: así los flujos recorren todas sus ramas.
            let p = if rng.unit() < 0.85 { rng.between(0.0, 0.4) } else { rng.between(0.85, 1.0) };
            Ok(json!({ "type": "noul", "noul": round(p), "confidence": confidence(rng) }))
        }
        Some("choice") => {
            let options = q["criteria"].as_object().filter(|c| !c.is_empty());
            let keys: Vec<&String> = options.ok_or_else(|| format!("«{name}»: falta criteria"))?.keys().collect();
            let weights: Vec<f64> = keys.iter().map(|_| rng.between(0.05, 1.0)).collect();
            let total: f64 = weights.iter().sum();
            let probs: Vec<f64> = weights.iter().map(|w| w / total).collect();
            let mut draw = rng.unit();
            let mut chosen = keys.len() - 1;
            for (i, p) in probs.iter().enumerate() {
                if draw < *p {
                    chosen = i;
                    break;
                }
                draw -= p;
            }
            let probabilities: Map<String, Value> =
                keys.iter().zip(&probs).map(|(k, p)| ((*k).clone(), json!(p))).collect();
            let confidence = confidence(rng);
            Ok(
                json!({ "type": "choice", "choice": keys[chosen], "probabilities": probabilities, "confidence": confidence }),
            )
        }
        Some("score") => {
            let levels = q["criteria"].as_array().map_or(0, Vec::len);
            if levels == 0 {
                return Err(format!("«{name}»: falta criteria"));
            }
            let score = rng.between(0.0, (levels - 1) as f64);
            Ok(json!({ "type": "score", "score": round(score), "confidence": confidence(rng) }))
        }
        other => Err(format!("«{name}»: tipo desconocido {other:?}")),
    }
}

fn confidence(rng: &mut Rng) -> f64 {
    round(rng.between(0.4, 0.99))
}

fn round(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
