//! Bucle de ejecución de un flujo, compartido por `/v1/decide` y por el proveedor `flow` del hub.

use crate::AppState;
use crate::bus::Tracer;
use crate::hub::transport::Io;
use axum::body::Bytes;
use jevalon_events::v2::EventKind;
use jevalon_flow::{Flow, Next, PathStep, Reply, Run, reply_from_response, request_body};
use serde_json::Value;
use std::time::Instant;

pub enum Finish {
    Done { outcome: String, data: Option<Value> },
    Failed { message: String },
}

pub struct Ran {
    pub finish: Finish,
    pub path: Vec<PathStep>,
}

/// Conduce `flow` nodo a nodo contra sus backends, emitiendo los eventos de la traza.
pub async fn run_flow(state: &AppState, name: &str, flow: &Flow, input: &Value, tracer: &Tracer, io: &Io<'_>) -> Ran {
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
                let result = io.backend(state, backend, node, Bytes::from(body)).await;
                let duration_ms = asked.elapsed().as_millis() as u64;
                let reply = judge(tracer, backend, flow, node, result, duration_ms);
                if let Some(step) = run.answer(reply, duration_ms) {
                    // Un fallo de backend no aporta confianza: jamás se inventa una.
                    if let Some(confidence) = step.confidence {
                        io.note_confidence(confidence);
                    }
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
                let path = run.path().to_vec();
                tracer.emit(EventKind::DecisionMade {
                    flow: name.into(),
                    outcome: outcome.into(),
                    path_len: path.len() as u32,
                    duration_ms: started.elapsed().as_millis() as u64,
                });
                return Ran { finish: Finish::Done { outcome: outcome.into(), data }, path };
            }
            Next::Failed { node, error, rule } => {
                let message = format!("{node}: {error}");
                // El error de una regla puede citar la entrada: al bus solo llega una frase genérica.
                let (stage, public) = if rule {
                    ("rule", format!("la regla {node} no pudo evaluarse"))
                } else {
                    ("backend", message.clone())
                };
                tracer.emit(EventKind::Error { stage: stage.into(), message: public });
                return Ran { finish: Finish::Failed { message }, path: run.path().to_vec() };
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
