//! Por dónde salen las llamadas al exterior: en vivo, reproducidas de una grabación o grabadas al vuelo.

use crate::AppState;
use crate::proxy::call_backend;
use axum::body::Bytes;
use jevalon_hub::classify::{ErrorCode, Status};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

/// Clave: nombre de nodo (`{status, body}` del backend) o `provider.id` (JSON del especialista).
pub type Recordings = BTreeMap<String, Value>;

#[derive(Clone)]
pub enum Transport {
    Live,
    /// Jamás lanza procesos ni abre conexiones.
    Replay(Arc<Recordings>),
    /// Llama en vivo y guarda solo la respuesta: nunca cabeceras ni la petición.
    Record(Arc<Mutex<Recordings>>),
}

/// Respuesta System One de `node` tal como la grabaría un backend; sirve para repetir a mano.
pub fn system_one_reply(node: &str, node_type: &str, answer: &Value, confidence: f64) -> Value {
    json!({ "status": 200, "body": { "answers": { node: { "type": node_type, node_type: answer, "confidence": confidence } } } })
}

#[derive(Default)]
struct Tally {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    confidence: Option<f64>,
    missing: Option<String>,
    /// Llamadas a backends y, de ellas, las que no devolvieron los dos contadores de `usage`.
    calls: u32,
    unmetered: u32,
}

/// Transporte más lo que se mide durante una ejecución.
pub struct Io<'a> {
    transport: &'a Transport,
    tally: Mutex<Tally>,
}

impl<'a> Io<'a> {
    pub fn new(transport: &'a Transport) -> Self {
        Self { transport, tally: Mutex::default() }
    }

    fn tally(&self) -> std::sync::MutexGuard<'_, Tally> {
        self.tally.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_replay(&self) -> bool {
        matches!(self.transport, Transport::Replay(_))
    }

    /// Confianza del último nodo no `rule`.
    pub fn note_confidence(&self, confidence: f64) {
        self.tally().confidence = Some(confidence);
    }

    pub fn missing(&self) -> Option<String> {
        self.tally().missing.clone()
    }

    pub fn measured(&self) -> (Option<u64>, Option<u64>, Option<f64>) {
        let t = self.tally();
        (t.input_tokens, t.output_tokens, t.confidence)
    }

    /// (llamadas a backends, llamadas sin `usage` completo).
    pub fn calls(&self) -> (u32, u32) {
        let t = self.tally();
        (t.calls, t.unmetered)
    }

    fn miss(&self, key: &str) -> String {
        self.tally().missing.get_or_insert_with(|| key.to_string());
        format!("missing_recording:{key}")
    }

    /// Llamada a un backend por el transporte; `node` es la clave de la grabación.
    pub async fn backend(
        &self,
        state: &AppState,
        backend: &str,
        node: &str,
        body: Bytes,
    ) -> Result<(u16, Bytes), String> {
        let result = match self.transport {
            Transport::Replay(rec) => {
                let hit = rec.get(node).ok_or_else(|| self.miss(node))?;
                let status = hit["status"].as_u64().unwrap_or(0) as u16;
                Ok((status, Bytes::from(hit["body"].to_string())))
            }
            _ => call_backend(state, backend, body).await,
        };
        // Una llamada fallida o sin `usage` no se puede tasar: el coste de la ejecución deja de ser conocido.
        let mut metered = false;
        if let Ok((status, bytes)) = &result {
            let parsed = serde_json::from_slice::<Value>(bytes).ok();
            if let Some(usage) = parsed.as_ref().map(|v| &v["usage"]) {
                metered = usage["input_tokens"].is_u64() && usage["output_tokens"].is_u64();
                let mut guard = self.tally();
                let t = &mut *guard;
                for (slot, key) in [(&mut t.input_tokens, "input_tokens"), (&mut t.output_tokens, "output_tokens")] {
                    if let Some(n) = usage[key].as_u64() {
                        *slot = Some(slot.unwrap_or(0) + n);
                    }
                }
            }
            if let (Transport::Record(rec), Some(body)) = (self.transport, parsed) {
                rec.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(node.into(), json!({ "status": status, "body": body }));
            }
        }
        let mut t = self.tally();
        t.calls += 1;
        t.unmetered += u32::from(!metered);
        drop(t);
        result
    }

    /// Respuesta de un especialista; `live` solo se sondea si el transporte no es `Replay`.
    pub async fn specialist(
        &self,
        key: &str,
        live: impl Future<Output = Result<Value, Status>>,
    ) -> Result<Value, Status> {
        match self.transport {
            Transport::Replay(rec) => {
                rec.get(key).cloned().ok_or_else(|| Status::error(ErrorCode::ProviderFailed, self.miss(key)))
            }
            Transport::Live => live.await,
            Transport::Record(rec) => {
                let value = live.await?;
                rec.lock().unwrap_or_else(PoisonError::into_inner).insert(key.into(), value.clone());
                Ok(value)
            }
        }
    }
}
