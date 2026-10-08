//! `POST /v1/hub` y `GET /v1/hub/capabilities`.

use crate::AppState;
use crate::bus::{Tracer, new_trace_id};
use crate::hub::provider::{Invoked, invoke};
use crate::proxy::error_response;
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use jevalon_events::v2::EventKind;
use jevalon_hub::capability::{Capability, Provider, valid_capability_name};
use jevalon_hub::classify::{ErrorCode, Status, response_body};
use jevalon_hub::envelope::{HubRequest, effective_deadline, parse_request};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub async fn capabilities(State(state): State<AppState>) -> Json<Value> {
    Json(state.capabilities.list())
}

pub async fn hub(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let req = match parse_request(&body) {
        Ok(req) => req,
        Err(e) => return error_response(StatusCode::BAD_REQUEST, &e),
    };
    let started = Instant::now();
    let client = headers.get("x-jevalon-client").and_then(|v| v.to_str().ok()).unwrap_or("unknown").to_string();
    let cap = state.capabilities.get(&req.capability);
    let provider_id = cap.as_ref().map_or("-", |c| c.provider_id.as_str()).to_string();
    let tracer = state.bus.tracer(new_trace_id());
    // Al bus solo llegan nombres con forma de capacidad: nada de cadenas arbitrarias del cliente.
    let label = if req.capability.len() <= 128 && valid_capability_name(&req.capability) {
        req.capability.as_str()
    } else {
        "?"
    };
    tracer.emit(EventKind::HubRequest {
        capability: label.into(),
        capability_version: req.capability_version.clone(),
        provider: provider_id.clone(),
        client,
    });

    let Invoked { status, path } = match &cap {
        Some(cap) => resolve(&state, &req, cap, &tracer).await,
        None => {
            let msg = format!("capacidad desconocida: {}", req.capability);
            Invoked { status: Status::error(ErrorCode::UnknownCapability, msg), path: None }
        }
    };

    let elapsed_ms = started.elapsed().as_millis() as u64;
    let code = match &status {
        Status::Error { code, .. } => Some(code.as_str().to_string()),
        _ => None,
    };
    tracer.emit(EventKind::HubResponse {
        capability: label.into(),
        provider: provider_id.clone(),
        status: status.as_str().into(),
        code,
        elapsed_ms,
    });
    let mut trace = json!({ "trace_id": tracer.trace_id(), "elapsed_ms": elapsed_ms, "cost": "not_measured" });
    if let Some(path) = path {
        trace["path"] = json!(path);
    }
    let version = cap.as_deref().map_or("-".to_string(), provider_version);
    Json(response_body(&req, &status, &provider_id, &version, trace)).into_response()
}

/// Versión, entrada, plazo, proveedor y decisión, por ese orden.
async fn resolve(state: &AppState, req: &HubRequest, cap: &Capability, tracer: &Tracer) -> Invoked {
    let reject = |code, message: String| Invoked { status: Status::error(code, message), path: None };
    if req.capability_version != cap.version {
        return reject(ErrorCode::VersionMismatch, format!("la capacidad está en la versión {}", cap.version));
    }
    if let Err(e) = cap.check_input(&req.input) {
        return reject(ErrorCode::InvalidInput, e);
    }
    let deadline = Duration::from_millis(effective_deadline(req.constraints.deadline_ms, cap.deadline_ms));
    let mut invoked = invoke(state, cap, &req.input, tracer, deadline).await;
    if let Status::Ok(decision) = &invoked.status
        && let Err(e) = cap.check_decision(decision)
    {
        invoked.status = Status::error(ErrorCode::InvalidDecision, e);
    }
    invoked
}

fn provider_version(cap: &Capability) -> String {
    match cap.provider {
        Provider::Flow { .. } => env!("CARGO_PKG_VERSION").to_string(),
        _ => cap.provider_version.clone().unwrap_or_else(|| "unconfigured".into()),
    }
}
