//! `POST /v1/decide/{flow}` y `GET /v1/flows`: conduce un flujo nodo a nodo contra sus backends.

use crate::AppState;
use crate::bus::{Tracer, new_trace_id};
use crate::proxy::{call_backend, error_response};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use jevalon_events::v2::{Endpoint, EventKind};
use jevalon_flow::{Flow, Next, Reply, Run, reply_from_response, request_body};
use serde_json::{Value, json};
use std::time::Instant;

const MAX_CLIENT_TRACE_ID: usize = 128;

pub async fn flows(State(state): State<AppState>) -> Json<Value> {
    Json(state.flows.list())
}

pub async fn decide(State(state): State<AppState>, Path(name): Path<String>, body: Bytes) -> Response {
    // Se clona el `Arc`: una recarga a mitad de camino no altera esta ejecución.
    let Some(flow) = state.flows.get(&name) else {
        return error_response(StatusCode::NOT_FOUND, &format!("flujo desconocido: {name}"));
    };
    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return error_response(StatusCode::BAD_REQUEST, &format!("JSON inválido: {e}")),
    };
    let Some(input) = req.get("state") else {
        return error_response(StatusCode::BAD_REQUEST, "falta «state»");
    };
    let client = req["client"].as_str().unwrap_or("unknown").to_string();
    // La traza es siempre propia; el identificador del cliente solo se devuelve, jamás entra en los eventos.
    let client_trace_id = match req.get("client_trace_id") {
        None => None,
        Some(Value::String(t)) if t.chars().count() <= MAX_CLIENT_TRACE_ID => Some(t.clone()),
        Some(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "«client_trace_id» debe ser un string de hasta 128 caracteres",
            );
        }
    };

    let tracer = state.bus.tracer(new_trace_id());
    tracer.emit(EventKind::RequestReceived {
        client,
        endpoint: Endpoint::Decide,
        flow: Some(name.clone()),
        backend: None,
    });
    drive(&state, &name, &flow, input, &tracer, client_trace_id).await
}

async fn drive(
    state: &AppState,
    name: &str,
    flow: &Flow,
    input: &Value,
    tracer: &Tracer,
    echo: Option<String>,
) -> Response {
    let started = Instant::now();
    let mut run = Run::new(flow, input.clone());
    loop {
        match run.next() {
            Next::Ruled(step) => {
                tracer.emit(EventKind::NodeStart {
                    flow: name.into(),
                    node: step.node.clone(),
                    node_type: "rule".into(),
                    backend: step.backend.clone(),
                    model: step.model.clone(),
                });
                tracer.emit(EventKind::NodeEnd {
                    flow: name.into(),
                    node: step.node,
                    answer: step.answer,
                    confidence: step.confidence.unwrap_or(1.0),
                    port: step.port,
                });
            }
            Next::Ask { node, backend, model, question } => {
                tracer.emit(EventKind::NodeStart {
                    flow: name.into(),
                    node: node.into(),
                    node_type: flow.nodes[node].ty.as_str().into(),
                    backend: backend.into(),
                    model: model.into(),
                });
                let body = request_body(model, input, node, &question).to_string();
                tracer.emit(EventKind::BackendRequest { backend: backend.into(), model: model.into(), questions: 1 });
                let asked = Instant::now();
                let result = call_backend(state, backend, Bytes::from(body)).await;
                let duration_ms = asked.elapsed().as_millis() as u64;
                let reply = judge(tracer, backend, flow, node, result, duration_ms);
                if let Some(step) = run.answer(reply, duration_ms) {
                    tracer.emit(EventKind::NodeEnd {
                        flow: name.into(),
                        node: node.into(),
                        answer: step.answer.clone(),
                        confidence: step.confidence.unwrap_or(0.0),
                        port: step.port.clone(),
                    });
                }
            }
            Next::Outcome { outcome, data } => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let path = run.path();
                tracer.emit(EventKind::DecisionMade {
                    flow: name.into(),
                    outcome: outcome.into(),
                    path_len: path.len() as u32,
                    duration_ms,
                });
                let mut reply =
                    json!({ "flow": name, "outcome": outcome, "trace_id": tracer.trace_id(), "path": path });
                if let Some(data) = data {
                    reply["data"] = data.clone();
                }
                if let Some(id) = echo {
                    reply["client_trace_id"] = id.into();
                }
                return Json(reply).into_response();
            }
            Next::Failed { node, error } => {
                let message = format!("{node}: {error}");
                tracer.emit(EventKind::Error { stage: "backend".into(), message: message.clone() });
                let mut reply =
                    json!({ "error": message, "flow": name, "trace_id": tracer.trace_id(), "path": run.path() });
                if let Some(id) = echo {
                    reply["client_trace_id"] = id.into();
                }
                return (StatusCode::BAD_GATEWAY, Json(reply)).into_response();
            }
        }
    }
}

/// Emite `BACKEND_RESPONSE` y traduce lo recibido en la respuesta del nodo, o en un fallo.
fn judge(
    tracer: &Tracer,
    backend: &str,
    flow: &Flow,
    node: &str,
    result: Result<(u16, Bytes), String>,
    duration_ms: u64,
) -> Result<Reply, String> {
    let response = |ok, status, input_tokens| EventKind::BackendResponse {
        backend: backend.into(),
        ok,
        status,
        duration_ms,
        input_tokens,
    };
    match result {
        Err(message) => {
            tracer.emit(response(false, 0, None));
            Err(message)
        }
        Ok((status, bytes)) => {
            let ok = (200..300).contains(&status);
            let parsed = serde_json::from_slice::<Value>(&bytes);
            let tokens = parsed.as_ref().ok().and_then(|v| v["usage"]["input_tokens"].as_u64());
            tracer.emit(response(ok, status, tokens));
            if !ok {
                return Err(format!("HTTP {status}"));
            }
            let value = parsed.map_err(|e| format!("respuesta no JSON: {e}"))?;
            reply_from_response(node, &flow.nodes[node], &value)
        }
    }
}
