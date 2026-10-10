//! Borradores del editor: validar un flujo que no entra en el registro.

use crate::AppState;
use crate::proxy::error_response;
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use jevalon_flow::{Flow, parse};
use serde::Deserialize;
use serde_json::json;

/// Cuerpo de `POST /v1/flows/validate`.
#[derive(Deserialize)]
struct Validate {
    /// Nombre del flujo, tal como lo da el nombre del fichero (`tool-risk-local`).
    flow: String,
    /// El texto del YAML, tal cual está en el disco.
    yaml: String,
}

/// El flujo que el cuerpo trae, juzgado con el parser real y el catálogo de backends del daemon.
fn leer(state: &AppState, flow: &str, yaml: &str) -> Result<Flow, String> {
    let backends: Vec<&str> = state.cfg.backends.keys().map(String::as_str).collect();
    parse(flow, yaml, &backends, &state.cfg.default_backend).map_err(|e| e.to_string())
}

/// `POST /v1/flows/validate`: el veredicto del parser sobre el borrador, sin publicarlo.
pub async fn validate(State(state): State<AppState>, body: Bytes) -> Response {
    let req: Validate = match serde_json::from_slice(&body) {
        Ok(req) => req,
        Err(e) => return error_response(StatusCode::BAD_REQUEST, &format!("JSON inválido: {e}")),
    };
    match leer(&state, &req.flow, &req.yaml) {
        Ok(flow) => Json(json!({ "ok": true, "flow": flow })).into_response(),
        // Un flujo inválido no es un error de la petición: el veredicto viaja en `ok`, con el
        // mensaje del `FlowError` real, que ya viene en español.
        Err(reason) => Json(json!({ "ok": false, "error": reason })).into_response(),
    }
}
