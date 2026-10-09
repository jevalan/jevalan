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
                let (reply, given) = judge(tracer, backend, flow, node, result, duration_ms);
                if let Some(step) = run.answer(reply, duration_ms) {
                    // Un fallo de backend no aporta confianza: jamás se inventa una.
                    if let (Some(_), Some(p)) = (step.confidence, given) {
                        io.note_confidence(p);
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

/// Probabilidad que el modelo dio a la respuesta que dio (no la concentración de su distribución):
/// `max(p, 1 − p)` en noul; `probabilities[choice]` en choice si vinieron, y si no la `confidence`; la `confidence` en score.
fn given_probability(ty: &str, entry: &Value, reply: &Reply) -> f64 {
    match ty {
        "noul" => reply.answer.as_f64().map_or(reply.confidence, |p| p.max(1.0 - p)),
        "choice" => reply.answer.as_str().and_then(|c| entry["probabilities"][c].as_f64()).unwrap_or(reply.confidence),
        _ => reply.confidence,
    }
}

/// Emite `BACKEND_RESPONSE` y traduce lo recibido en la respuesta del nodo, o en un fallo; la segunda pieza
/// es la probabilidad de la respuesta dada (ver `given_probability`).
fn judge(
    tracer: &Tracer,
    backend: &str,
    flow: &Flow,
    node: &str,
    result: Result<(u16, Bytes), String>,
    duration_ms: u64,
) -> (Result<Reply, String>, Option<f64>) {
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
            (Err(message), None)
        }
        Ok((status, bytes)) => {
            let ok = (200..300).contains(&status);
            let parsed = serde_json::from_slice::<Value>(&bytes);
            let tokens = parsed.as_ref().ok().and_then(|v| v["usage"]["input_tokens"].as_u64());
            tracer.emit(response(ok, status, tokens));
            if !ok {
                return (Err(format!("HTTP {status}")), None);
            }
            let value = match parsed {
                Ok(v) => v,
                Err(e) => return (Err(format!("respuesta no JSON: {e}")), None),
            };
            let n = &flow.nodes[node];
            match reply_from_response(node, n, &value) {
                Ok(reply) => {
                    let p = given_probability(n.ty.as_str(), &value["answers"][node], &reply);
                    (Ok(reply), Some(p))
                }
                Err(e) => (Err(e), None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reply(answer: Value, confidence: f64) -> Reply {
        Reply { answer, confidence }
    }

    #[test]
    fn noul_confidence_is_probability_of_given_answer() {
        let p = |x: f64| given_probability("noul", &json!({}), &reply(json!(x), 0.99));
        assert!((p(0.2) - 0.8).abs() < 1e-12);
        assert!((p(0.9) - 0.9).abs() < 1e-12);
    }

    #[test]
    fn choice_confidence_uses_probability_of_choice() {
        let with = json!({ "probabilities": { "a": 0.3, "b": 0.7 } });
        assert_eq!(given_probability("choice", &with, &reply(json!("b"), 0.4)), 0.7);
        assert_eq!(given_probability("choice", &json!({}), &reply(json!("b"), 0.4)), 0.4);
        assert_eq!(given_probability("score", &with, &reply(json!(0.5), 0.6)), 0.6);
    }
}
