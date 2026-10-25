# Core System One, flujos y TUI conectada — Plan de implementación

> **Estado real (2026-10-10):** las 10 tareas están hechas y verificadas con la suite del workspace. Las casillas de
> este documento **nunca se marcaron** durante la ejecución (0 de 52), así que no las uses como estado: la evidencia
> está en el código — `src/crates/jevalan-flow/`, `src/crates/jevalan-events/` y el daemon — y en sus tests.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `jevalan serve` actúa como proxy transparente de System One (`/{backend}/v1/systemone`), ejecuta flujos de decisión YAML en `/v1/decide/{flow}` y emite eventos v2 por WebSocket; `jevalan tui` los pinta en vivo (flujos como puertos del switch, backends como chips, pantalla de flujo con el grafo).

**Architecture:** Dos crates nuevos: `jevalan-flow` (puro: modelo, validación y ejecución paso a paso de flujos; no sabe de red) y `jevalan-daemon` (axum/tokio: proxy, decide, bus, WebSocket, recarga en caliente). `jevalan-events` gana el contrato v2; la TUI migra a él, su generador falso recorre flujos reales con `jevalan-flow`, y una fuente nueva lee el WebSocket del daemon.

**Tech Stack:** Rust 1.89 (edition 2024), serde/serde_json/serde_yaml 0.9, tokio 1, axum 0.8 (`ws`), reqwest (rustls), notify, tungstenite; TUI con ratatui 0.30, rataflow 0.1, tachyonfx 0.25; insta para snapshots.

**Spec:** `docs/superpowers/specs/2026-10-07-system-one-core-design.md` — léela antes de cualquier tarea.

## Reparto por modelo

| Tarea | Modelo | Por qué |
|---|---|---|
| 1–4 | **Haiku 4.5** | Lógica pura; el código y los tests vienen completos en el plan |
| 5–10 | **Sonnet 5.5** | Red, async, integración de la TUI y criterio visual; el plan da interfaces, tests y guía |

No hay revisión entre tareas: una sola revisión del branch al final.

## Antes de empezar

- Se trabaja en el worktree `E:/workspace/personal/jevalan-rust-tui`, rama `rust-tui`. El árbol debe estar limpio.
- **Disco:** `E:` estaba lleno. Antes de compilar, comprueba con `df -h /e` que haya **al menos 3 GB libres**; si no, para y avisa: no borres nada por tu cuenta.
- **Windows:** el `link.exe` de Git Bash tapa al de MSVC. Desde Git Bash ejecuta cargo así:
  ```bash
  PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo test
  ```
  En el resto del plan, «`cargo …`» significa esa forma.

## Global Constraints

- `rust-version = "1.89"`, `edition = "2024"`, `resolver = "3"`. Si la última versión de una dependencia exige un Rust más nuevo, fija una versión anterior compatible; **no** subas `rust-version`.
- Dependencias permitidas: las ya presentes (`serde`, `serde_json`, `ratatui`, `rataflow`, `tachyonfx`, `clap`, `insta`) más `serde_yaml` 0.9, `tokio` 1, `axum` 0.8 (feature `ws`), `reqwest` (sin default-features, con `rustls-tls` y `json`), `notify`, `tungstenite`; solo en `[dev-dependencies]`: `tokio-tungstenite`, `futures-util`. **Ninguna otra.**
- `rustfmt.toml`: `max_width = 120`, `use_small_heuristics = "Max"`.
- Cada tarea termina con `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test` en verde (en la tarea 1–4, como mínimo los del crate tocado y que el workspace compile).
- `jevalan-flow` y los módulos puros de la TUI (`topology/`, `store.rs`, `flow_layout.rs`, `flow_activity.rs`, la parte pura de `fake.rs`) no importan `tokio`, `reqwest`, `axum`, `ratatui` ni `rataflow`, ni llaman a `Instant::now()`.
- Colores y estilos de la TUI **solo** desde `theme.rs`.
- `src/sdk-ts/` queda fuera del alcance.
- Identificadores en inglés. Comentarios escasos, en español de registro fino. Commits en español fino y ceremonioso (estilo «Erigir el registro de flujos con la debida compostura»), sin andalucismos, terminados con `Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>` o `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>` según el modelo.
- Snapshots `insta`: la primera vez `INSTA_UPDATE=always cargo test`, **abre el `.snap` y compruébalo a ojo**, y commitéalo.
- Nunca se emiten en eventos ni en logs: el `state`, las `instructions`, ni claves de backend.

## Review Focus

1. **Un cliente manda su propia cabecera `Authorization` al passthrough** → no debe llegar al backend (con o sin `api_key_env`). Test: Tarea 5, `client_authorization_is_never_forwarded`.
2. **El backend responde 2xx pero sin la pregunta, con otro tipo o con un valor fuera de escala** → se trata como fallo de backend (puerto `error` o 502), nunca como respuesta válida. Tests: Tarea 3, `reply_without_the_question_is_an_error`, `choice_outside_the_criteria_is_an_error`; Tarea 6, `malformed_backend_answer_takes_the_error_port`.
3. **Un YAML a medio guardar o inválido durante la recarga** → se conserva la versión anterior y se emite `FLOW_INVALID`. Test: Tarea 6, `invalid_reload_keeps_the_previous_version`.
4. **`score` justo en el extremo superior de la escala** (p. ej. 3.0 con 4 niveles) → cae en el último rango. Test: Tarea 3, `score_on_the_top_edge_takes_the_last_range`.
5. **La TUI se reconecta y recibe otra vez los `FLOW_LOADED`** → no duplica flujos ni métricas. Test: Tarea 8, `replayed_flow_loaded_is_ignored`.

---

## Task 1: Contrato de eventos v2 — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-events/src/v2.rs`
- Modify: `src/crates/jevalan-events/src/lib.rs` (añadir el módulo)
- Create: `config/schema/fixtures/v2/*.json` (12 ficheros)

**Interfaces:**
- Produces: `jevalan_events::v2::{Event, EventKind, Endpoint, SCHEMA_VERSION, rfc3339, new_event}` — usados por las tareas 5–9.

El contrato v1 se queda intacto en esta tarea (la TUI aún lo usa); la Tarea 7 lo retira.

- [ ] **Step 1: Crea los fixtures** en `config/schema/fixtures/v2/`, un fichero por evento, exactamente con este contenido:

`request_received.json`
```json
{"v":2,"id":"t1-1","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":1,"source":"daemon","type":"REQUEST_RECEIVED","payload":{"client":"crush","endpoint":"decide","flow":"agent-guard"}}
```
`node_start.json`
```json
{"v":2,"id":"t1-2","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":2,"source":"daemon","type":"NODE_START","payload":{"flow":"agent-guard","node":"destructive","type":"noul","backend":"ollama","model":"nimble"}}
```
`backend_request.json`
```json
{"v":2,"id":"t1-3","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":3,"source":"daemon","type":"BACKEND_REQUEST","payload":{"backend":"ollama","model":"nimble","questions":1}}
```
`backend_response.json`
```json
{"v":2,"id":"t1-4","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":4,"source":"daemon","type":"BACKEND_RESPONSE","payload":{"backend":"ollama","ok":true,"status":200,"duration_ms":38,"input_tokens":52}}
```
`node_end.json`
```json
{"v":2,"id":"t1-5","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":5,"source":"daemon","type":"NODE_END","payload":{"flow":"agent-guard","node":"destructive","answer":0.12,"confidence":0.71,"port":"false"}}
```
`decision_made.json`
```json
{"v":2,"id":"t1-6","ts":"2026-10-07T12:00:00Z","trace_id":"t1","seq":6,"source":"daemon","type":"DECISION_MADE","payload":{"flow":"agent-guard","outcome":"allow","path_len":3,"duration_ms":412}}
```
`passthrough_done.json`
```json
{"v":2,"id":"t2-4","ts":"2026-10-07T12:00:00Z","trace_id":"t2","seq":4,"source":"daemon","type":"PASSTHROUGH_DONE","payload":{"backend":"typesafe","model":"jev-latest","status":200,"duration_ms":180}}
```
`flow_loaded.json`
```json
{"v":2,"id":"flow:agent-guard:1-1","ts":"2026-10-07T12:00:00Z","trace_id":"flow:agent-guard:1","seq":1,"source":"daemon","type":"FLOW_LOADED","payload":{"flow":"agent-guard","nodes":3,"definition":{"name":"agent-guard"}}}
```
`flow_invalid.json`
```json
{"v":2,"id":"flow:broken:invalid:1-1","ts":"2026-10-07T12:00:00Z","trace_id":"flow:broken:invalid:1","seq":1,"source":"daemon","type":"FLOW_INVALID","payload":{"flow":"broken","reason":"ciclo en el nodo a"}}
```
`flow_removed.json`
```json
{"v":2,"id":"flow:old:removed:1-1","ts":"2026-10-07T12:00:00Z","trace_id":"flow:old:removed:1","seq":1,"source":"daemon","type":"FLOW_REMOVED","payload":{"flow":"old"}}
```
`error.json`
```json
{"v":2,"id":"t3-5","ts":"2026-10-07T12:00:00Z","trace_id":"t3","seq":5,"source":"daemon","type":"ERROR","payload":{"stage":"backend","message":"timeout"}}
```
`lagged.json`
```json
{"v":2,"id":"lagged-1","ts":"2026-10-07T12:00:00Z","trace_id":"lagged","seq":1,"source":"daemon","type":"LAGGED","payload":{"dropped":12}}
```

- [ ] **Step 2: Escribe `src/crates/jevalan-events/src/v2.rs`** (tipos + tests):

```rust
//! Contrato de eventos v2: System One, flujos de decisión y passthrough.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub v: u32,
    pub id: String,
    pub ts: String,
    pub trace_id: String,
    pub seq: u64,
    pub source: String,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Endpoint {
    Decide,
    Systemone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventKind {
    RequestReceived {
        client: String,
        endpoint: Endpoint,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flow: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backend: Option<String>,
    },
    NodeStart {
        flow: String,
        node: String,
        #[serde(rename = "type")]
        node_type: String,
        backend: String,
        model: String,
    },
    BackendRequest {
        backend: String,
        model: String,
        questions: u32,
    },
    BackendResponse {
        backend: String,
        ok: bool,
        /// 0 si no hubo respuesta HTTP (timeout, conexión rechazada).
        status: u16,
        duration_ms: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input_tokens: Option<u64>,
    },
    NodeEnd {
        flow: String,
        node: String,
        /// Número para noul y score, texto para choice; `null` si el backend falló.
        answer: Value,
        confidence: f64,
        port: String,
    },
    DecisionMade {
        flow: String,
        outcome: String,
        path_len: u32,
        duration_ms: u64,
    },
    PassthroughDone {
        backend: String,
        model: String,
        status: u16,
        duration_ms: u64,
    },
    FlowLoaded {
        flow: String,
        nodes: u32,
        definition: Value,
    },
    FlowInvalid {
        flow: String,
        reason: String,
    },
    FlowRemoved {
        flow: String,
    },
    Error {
        stage: String,
        message: String,
    },
    Lagged {
        dropped: u64,
    },
}

impl EventKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::RequestReceived { .. } => "REQUEST_RECEIVED",
            Self::NodeStart { .. } => "NODE_START",
            Self::BackendRequest { .. } => "BACKEND_REQUEST",
            Self::BackendResponse { .. } => "BACKEND_RESPONSE",
            Self::NodeEnd { .. } => "NODE_END",
            Self::DecisionMade { .. } => "DECISION_MADE",
            Self::PassthroughDone { .. } => "PASSTHROUGH_DONE",
            Self::FlowLoaded { .. } => "FLOW_LOADED",
            Self::FlowInvalid { .. } => "FLOW_INVALID",
            Self::FlowRemoved { .. } => "FLOW_REMOVED",
            Self::Error { .. } => "ERROR",
            Self::Lagged { .. } => "LAGGED",
        }
    }
}

/// Evento v2 con `id = "<trace_id>-<seq>"` y `ts` de ahora.
pub fn new_event(trace_id: &str, seq: u64, source: &str, kind: EventKind) -> Event {
    Event {
        v: SCHEMA_VERSION,
        id: format!("{trace_id}-{seq}"),
        ts: rfc3339(SystemTime::now()),
        trace_id: trace_id.to_string(),
        seq,
        source: source.to_string(),
        kind,
    }
}

/// Fecha UTC en RFC3339 con precisión de segundos.
pub fn rfc3339(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil_from_days, de Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;

    const FIXTURES: [&str; 12] = [
        "request_received",
        "node_start",
        "backend_request",
        "backend_response",
        "node_end",
        "decision_made",
        "passthrough_done",
        "flow_loaded",
        "flow_invalid",
        "flow_removed",
        "error",
        "lagged",
    ];

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/schema/fixtures/v2").join(format!("{name}.json"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn every_fixture_round_trips() {
        for name in FIXTURES {
            let raw = fixture(name);
            let event: Event = serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(serde_json::to_value(&event).unwrap(), serde_json::from_str::<Value>(&raw).unwrap(), "{name}");
        }
    }

    #[test]
    fn name_matches_the_json_type() {
        for name in FIXTURES {
            let raw = fixture(name);
            let event: Event = serde_json::from_str(&raw).unwrap();
            let json: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(event.kind.name(), json["type"]);
        }
    }

    #[test]
    fn node_start_serializes_its_type_field() {
        let e = new_event(
            "t",
            2,
            "daemon",
            EventKind::NodeStart {
                flow: "f".into(),
                node: "n".into(),
                node_type: "choice".into(),
                backend: "ollama".into(),
                model: "nimble".into(),
            },
        );
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["type"], "NODE_START");
        assert_eq!(json["payload"]["type"], "choice");
        assert_eq!(json["id"], "t-2");
        assert_eq!(json["v"], 2);
    }

    #[test]
    fn optional_fields_are_omitted() {
        let e = new_event(
            "t",
            1,
            "daemon",
            EventKind::RequestReceived {
                client: "c".into(),
                endpoint: Endpoint::Systemone,
                flow: None,
                backend: Some("ollama".into()),
            },
        );
        let json = serde_json::to_value(&e).unwrap();
        assert!(json["payload"].get("flow").is_none());
        assert_eq!(json["payload"]["endpoint"], "systemone");
    }

    #[test]
    fn unknown_type_fails_to_deserialize() {
        let raw = r#"{"v":2,"id":"a","ts":"x","trace_id":"t","seq":1,"source":"s","type":"HOOK_START","payload":{}}"#;
        assert!(serde_json::from_str::<Event>(raw).is_err());
    }

    #[test]
    fn rfc3339_formats_a_known_instant() {
        let t = UNIX_EPOCH + Duration::from_secs(1_791_374_400);
        assert_eq!(rfc3339(t), "2026-10-07T12:00:00Z");
    }
}
```

- [ ] **Step 3: Añade el módulo** en `src/crates/jevalan-events/src/lib.rs`, justo después del comentario de cabecera y antes de los `use`:

```rust
pub mod v2;
```

- [ ] **Step 4: Ejecuta** `cargo test -p jevalan-events`. Esperado: todos los tests en verde (los v1 y los v2). Si `rfc3339_formats_a_known_instant` falla, comprueba el número de segundos con `python -c "import datetime;print(int(datetime.datetime(2026,10,7,12,tzinfo=datetime.timezone.utc).timestamp()))"` y corrige **la constante del test**, no la función (la función viene del generador, probada).

- [ ] **Step 5: fmt + clippy** del workspace y commit:

```bash
git add src/crates/jevalan-events config/schema/fixtures/v2
git commit -m "Incorporar el contrato de eventos v2 con sus fixtures

Cabe señalar que el contrato v1 permanece intacto hasta que la TUI migre.

Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 2: `jevalan-flow` — modelo, parseo y validación — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-flow/Cargo.toml`, `src/crates/jevalan-flow/src/lib.rs`, `src/model.rs`, `src/validate.rs`

**Interfaces:**
- Produces: `jevalan_flow::{FlowDef, Defaults, NodeDef, NodeType, Criteria, OutputDef, Flow, Node, FlowError, parse, validate, DEFAULT_THRESHOLD, DEFAULT_MIN_CONFIDENCE, ERROR, LOW_CONFIDENCE}`.
- `parse(name: &str, yaml: &str, backends: &[&str], default_backend: &str) -> Result<Flow, FlowError>`.
- `Flow` y `Node` son `Serialize + Deserialize` (viajan en `FLOW_LOADED.definition`).

- [ ] **Step 1: `src/crates/jevalan-flow/Cargo.toml`**

```toml
[package]
name = "jevalan-flow"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
serde.workspace = true
serde_json.workspace = true
serde_yaml = "0.9"
```

- [ ] **Step 2: `src/lib.rs`**

```rust
//! Flujos de decisión sobre System One: modelo, validación y ejecución. Lógica pura.

mod model;
mod validate;

pub use model::{Criteria, Defaults, FlowDef, NodeDef, NodeType, OutputDef};
pub use validate::{Flow, FlowError, Node, parse, validate};

pub const DEFAULT_THRESHOLD: f64 = 0.5;
pub const DEFAULT_MIN_CONFIDENCE: f64 = 0.5;
/// Puerto común: el backend falló o devolvió algo inservible.
pub const ERROR: &str = "error";
/// Puerto común: la confianza no alcanzó `min_confidence`.
pub const LOW_CONFIDENCE: &str = "low-confidence";
```

- [ ] **Step 3: `src/model.rs`**

```rust
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Fichero de flujo tal como se escribe en YAML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowDef {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub defaults: Defaults,
    pub start: String,
    pub nodes: BTreeMap<String, NodeDef>,
    pub outputs: BTreeMap<String, OutputDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_confidence: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    Choice,
    Score,
    Noul,
}

impl NodeType {
    /// Nombre del tipo y, a la vez, del campo de la respuesta System One.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Choice => "choice",
            Self::Score => "score",
            Self::Noul => "noul",
        }
    }
}

/// `criteria` tal cual se envía a System One: lista de niveles (score) u opciones (choice, noul).
// ponytail: BTreeMap ordena las opciones; System One solo usa el orden para desempatar
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Criteria {
    Levels(Vec<String>),
    Options(BTreeMap<String, Option<String>>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeDef {
    #[serde(rename = "type")]
    pub ty: NodeType,
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criteria: Option<Criteria>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_confidence: Option<f64>,
    /// Puerto → destino (nodo o salida).
    pub out: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputDef {
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}
```

- [ ] **Step 4: Escribe primero los tests** al final de `src/validate.rs` (el fichero aún no tiene implementación; pon los tests en un `#[cfg(test)] mod tests` y deja el resto para el Step 6):

```rust
#[cfg(test)]
mod tests {
    use super::*;

    const BACKENDS: [&str; 2] = ["typesafe", "ollama"];

    const BASE: &str = r#"
defaults: { backend: ollama, model: nimble }
start: destructive
nodes:
  destructive:
    type: noul
    instructions: "¿Destructivo?"
    threshold: 0.8
    out: { "true": deny, "false": kind, error: abstain }
  kind:
    type: choice
    backend: typesafe
    model: jev-latest
    instructions: "¿Tipo?"
    criteria: { code-edit: "Editar", shell: "Comandos", research: ~ }
    out: { code-edit: allow, shell: risk, research: allow, low-confidence: ask }
  risk:
    type: score
    instructions: "¿Riesgo?"
    criteria: ["ninguno", "bajo", "medio", "alto"]
    out: { "0..1.5": allow, "1.5..3": ask }
outputs:
  allow: { outcome: allow }
  deny: { outcome: deny, data: { reason: destructivo } }
  ask: { outcome: ask-user }
  abstain: { outcome: abstain }
"#;

    fn ok(yaml: &str) -> Flow {
        parse("agent-guard", yaml, &BACKENDS, "ollama").unwrap_or_else(|e| panic!("{e}"))
    }

    fn err(yaml: &str) -> FlowError {
        parse("agent-guard", yaml, &BACKENDS, "ollama").expect_err("debía ser inválido")
    }

    fn with(from: &str, to: &str) -> String {
        assert!(BASE.contains(from), "el texto base no contiene {from:?}");
        BASE.replace(from, to)
    }

    #[test]
    fn base_flow_is_valid_and_applies_defaults() {
        let f = ok(BASE);
        assert_eq!(f.name, "agent-guard");
        assert_eq!(f.start, "destructive");
        let d = &f.nodes["destructive"];
        assert_eq!((d.backend.as_str(), d.model.as_str(), d.threshold), ("ollama", "nimble", 0.8));
        assert_eq!(d.min_confidence, DEFAULT_MIN_CONFIDENCE);
        let k = &f.nodes["kind"];
        assert_eq!((k.backend.as_str(), k.model.as_str()), ("typesafe", "jev-latest"));
        assert_eq!(k.threshold, DEFAULT_THRESHOLD);
        let r = &f.nodes["risk"];
        assert_eq!(r.ranges, vec![(0.0, 1.5, "0..1.5".to_string()), (1.5, 3.0, "1.5..3".to_string())]);
    }

    #[test]
    fn default_backend_applies_when_nothing_is_declared() {
        let f = ok(&with("defaults: { backend: ollama, model: nimble }", "defaults: { model: nimble }"));
        assert_eq!(f.nodes["destructive"].backend, "ollama");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(matches!(err(&with("threshold: 0.8", "treshold: 0.8")), FlowError::Yaml(_)));
    }

    #[test]
    fn bad_flow_name() {
        assert!(matches!(
            parse("Agent Guard", BASE, &BACKENDS, "ollama").unwrap_err(),
            FlowError::BadName(_)
        ));
    }

    #[test]
    fn unknown_start() {
        assert!(matches!(err(&with("start: destructive", "start: nope")), FlowError::UnknownStart(_)));
    }

    #[test]
    fn unknown_target() {
        assert!(matches!(err(&with("research: allow", "research: nowhere")), FlowError::UnknownTarget { .. }));
    }

    #[test]
    fn cycle() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""1.5..3": destructive"#)), FlowError::Cycle(_)));
    }

    #[test]
    fn missing_answer_port() {
        let e = err(&with("research: allow, ", ""));
        assert_eq!(e, FlowError::MissingPort { node: "kind".into(), port: "research".into() });
    }

    #[test]
    fn unknown_port() {
        assert!(matches!(err(&with("error: abstain", "maybe: abstain")), FlowError::UnknownPort { .. }));
    }

    #[test]
    fn score_ranges_with_a_gap() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""2..3": ask"#)), FlowError::BadRanges { .. }));
    }

    #[test]
    fn score_ranges_not_reaching_the_top() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""1.5..2": ask"#)), FlowError::BadRanges { .. }));
    }

    #[test]
    fn choice_with_one_option() {
        let e = err(&with(
            r#"criteria: { code-edit: "Editar", shell: "Comandos", research: ~ }"#,
            r#"criteria: { code-edit: "Editar" }"#,
        ));
        assert!(matches!(e, FlowError::BadCriteria { .. }));
    }

    #[test]
    fn score_with_one_level() {
        assert!(matches!(
            err(&with(r#"criteria: ["ninguno", "bajo", "medio", "alto"]"#, r#"criteria: ["ninguno"]"#)),
            FlowError::BadCriteria { .. }
        ));
    }

    #[test]
    fn threshold_out_of_range() {
        assert!(matches!(err(&with("threshold: 0.8", "threshold: 1.8")), FlowError::OutOfRange { .. }));
    }

    #[test]
    fn threshold_on_a_choice_is_rejected() {
        assert!(matches!(
            err(&with("instructions: \"¿Tipo?\"", "instructions: \"¿Tipo?\"\n    threshold: 0.5")),
            FlowError::BadCriteria { .. }
        ));
    }

    #[test]
    fn unknown_backend() {
        assert!(matches!(err(&with("backend: typesafe", "backend: openai")), FlowError::UnknownBackend { .. }));
    }

    #[test]
    fn missing_model() {
        assert!(matches!(
            err(&with("defaults: { backend: ollama, model: nimble }", "defaults: { backend: ollama }")),
            FlowError::MissingModel(_)
        ));
    }

    #[test]
    fn unreachable_node() {
        let orphan = "  orphan:\n    type: noul\n    instructions: x\n    out: { \"true\": allow, \"false\": allow }\noutputs:";
        assert_eq!(err(&with("outputs:", orphan)), FlowError::Unreachable("orphan".into()));
    }

    #[test]
    fn node_and_output_names_clash() {
        let clash = "outputs:\n  risk: { outcome: x }";
        assert!(matches!(err(&with("outputs:", clash)), FlowError::NameClash(_)));
    }

    #[test]
    fn flow_round_trips_through_json() {
        let f = ok(BASE);
        let back: Flow = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!(back, f);
    }
}
```

- [ ] **Step 5: Ejecuta** `cargo test -p jevalan-flow`. Esperado: FAIL de compilación (faltan `parse`, `Flow`…).

- [ ] **Step 6: Implementa `src/validate.rs`** (por encima del módulo de tests):

```rust
use crate::model::{Criteria, FlowDef, NodeDef, NodeType, OutputDef};
use crate::{DEFAULT_MIN_CONFIDENCE, DEFAULT_THRESHOLD, ERROR, LOW_CONFIDENCE};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Flujo validado, con los valores por defecto ya aplicados.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub name: String,
    pub description: String,
    pub start: String,
    pub nodes: BTreeMap<String, Node>,
    pub outputs: BTreeMap<String, OutputDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(rename = "type")]
    pub ty: NodeType,
    pub instructions: String,
    pub criteria: Option<Criteria>,
    pub threshold: f64,
    pub backend: String,
    pub model: String,
    pub min_confidence: f64,
    /// Puerto → destino (nodo o salida).
    pub out: BTreeMap<String, String>,
    /// Solo `score`: rangos ordenados `(desde, hasta, puerto)`.
    pub ranges: Vec<(f64, f64, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowError {
    Yaml(String),
    BadName(String),
    NameClash(String),
    UnknownStart(String),
    UnknownTarget { node: String, port: String, target: String },
    MissingPort { node: String, port: String },
    UnknownPort { node: String, port: String },
    BadCriteria { node: String, reason: String },
    BadRanges { node: String, reason: String },
    OutOfRange { node: String, field: &'static str },
    UnknownBackend { node: String, backend: String },
    MissingModel(String),
    Cycle(String),
    Unreachable(String),
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml(e) => write!(f, "YAML inválido: {e}"),
            Self::BadName(n) => write!(f, "nombre de flujo inválido: {n:?} (usa [a-z0-9-])"),
            Self::NameClash(n) => write!(f, "{n:?} es a la vez nodo y salida"),
            Self::UnknownStart(n) => write!(f, "start apunta a {n:?}, que no existe"),
            Self::UnknownTarget { node, port, target } => write!(f, "{node}.{port} apunta a {target:?}, que no existe"),
            Self::MissingPort { node, port } => write!(f, "{node} no cablea el puerto {port:?}"),
            Self::UnknownPort { node, port } => write!(f, "{node} cablea un puerto desconocido: {port:?}"),
            Self::BadCriteria { node, reason } => write!(f, "{node}: {reason}"),
            Self::BadRanges { node, reason } => write!(f, "{node}: rangos inválidos: {reason}"),
            Self::OutOfRange { node, field } => write!(f, "{node}: {field} debe estar en [0, 1]"),
            Self::UnknownBackend { node, backend } => write!(f, "{node}: backend desconocido {backend:?}"),
            Self::MissingModel(n) => write!(f, "{n}: sin modelo (decláralo en el nodo o en defaults)"),
            Self::Cycle(n) => write!(f, "ciclo en el nodo {n}"),
            Self::Unreachable(n) => write!(f, "el nodo {n} no es alcanzable desde start"),
        }
    }
}

impl std::error::Error for FlowError {}

pub fn parse(name: &str, yaml: &str, backends: &[&str], default_backend: &str) -> Result<Flow, FlowError> {
    let def: FlowDef = serde_yaml::from_str(yaml).map_err(|e| FlowError::Yaml(e.to_string()))?;
    validate(name, def, backends, default_backend)
}

pub fn validate(name: &str, def: FlowDef, backends: &[&str], default_backend: &str) -> Result<Flow, FlowError> {
    if !valid_name(name) {
        return Err(FlowError::BadName(name.into()));
    }
    if let Some(n) = def.nodes.keys().find(|n| def.outputs.contains_key(*n)) {
        return Err(FlowError::NameClash(n.clone()));
    }
    if !def.nodes.contains_key(&def.start) && !def.outputs.contains_key(&def.start) {
        return Err(FlowError::UnknownStart(def.start.clone()));
    }
    let mut nodes = BTreeMap::new();
    for (n, d) in &def.nodes {
        nodes.insert(n.clone(), node(n, d, &def, backends, default_backend)?);
    }
    check_graph(&def.start, &nodes)?;
    Ok(Flow { name: name.into(), description: def.description, start: def.start, nodes, outputs: def.outputs })
}

fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn node(name: &str, d: &NodeDef, def: &FlowDef, backends: &[&str], default_backend: &str) -> Result<Node, FlowError> {
    let bad = |reason: &str| FlowError::BadCriteria { node: name.into(), reason: reason.into() };
    let backend =
        d.backend.clone().or_else(|| def.defaults.backend.clone()).unwrap_or_else(|| default_backend.to_string());
    if !backends.contains(&backend.as_str()) {
        return Err(FlowError::UnknownBackend { node: name.into(), backend });
    }
    let model = d.model.clone().or_else(|| def.defaults.model.clone()).ok_or_else(|| FlowError::MissingModel(name.into()))?;
    if d.threshold.is_some() && d.ty != NodeType::Noul {
        return Err(bad("threshold solo vale para noul"));
    }
    let threshold = d.threshold.unwrap_or(DEFAULT_THRESHOLD);
    let min_confidence = d.min_confidence.or(def.defaults.min_confidence).unwrap_or(DEFAULT_MIN_CONFIDENCE);
    for (field, v) in [("threshold", threshold), ("min_confidence", min_confidence)] {
        if !(0.0..=1.0).contains(&v) {
            return Err(FlowError::OutOfRange { node: name.into(), field });
        }
    }

    let mut ranges = Vec::new();
    let answer_ports: Vec<String> = match (d.ty, &d.criteria) {
        (NodeType::Noul, None) => vec!["true".into(), "false".into()],
        (NodeType::Noul, Some(Criteria::Options(m))) if m.keys().all(|k| k == "true" || k == "false") => {
            vec!["true".into(), "false".into()]
        }
        (NodeType::Noul, _) => return Err(bad("noul solo admite criteria con claves \"true\" y \"false\"")),
        (NodeType::Choice, Some(Criteria::Options(m))) if (2..=255).contains(&m.len()) => m.keys().cloned().collect(),
        (NodeType::Choice, _) => return Err(bad("choice necesita entre 2 y 255 opciones")),
        (NodeType::Score, Some(Criteria::Levels(l))) if (2..=26).contains(&l.len()) => {
            ranges = score_ranges(name, &d.out, l.len())?;
            ranges.iter().map(|(_, _, p)| p.clone()).collect()
        }
        (NodeType::Score, _) => return Err(bad("score necesita entre 2 y 26 niveles")),
    };

    for (port, target) in &d.out {
        if port != ERROR && port != LOW_CONFIDENCE && !answer_ports.contains(port) {
            return Err(FlowError::UnknownPort { node: name.into(), port: port.clone() });
        }
        if !def.nodes.contains_key(target) && !def.outputs.contains_key(target) {
            return Err(FlowError::UnknownTarget { node: name.into(), port: port.clone(), target: target.clone() });
        }
    }
    if let Some(port) = answer_ports.iter().find(|p| !d.out.contains_key(*p)) {
        return Err(FlowError::MissingPort { node: name.into(), port: port.clone() });
    }

    Ok(Node {
        ty: d.ty,
        instructions: d.instructions.clone(),
        criteria: d.criteria.clone(),
        threshold,
        backend,
        model,
        min_confidence,
        out: d.out.clone(),
        ranges,
    })
}

/// Rangos `a..b` de un score: semiabiertos, ordenados, contiguos y cubriendo `[0, levels-1]`.
fn score_ranges(name: &str, out: &BTreeMap<String, String>, levels: usize) -> Result<Vec<(f64, f64, String)>, FlowError> {
    let bad = |reason: String| FlowError::BadRanges { node: name.into(), reason };
    let mut ranges = Vec::new();
    for port in out.keys().filter(|p| *p != ERROR && *p != LOW_CONFIDENCE) {
        let parsed = port.split_once("..").and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)));
        let Some((a, b)) = parsed else {
            return Err(FlowError::UnknownPort { node: name.into(), port: port.clone() });
        };
        if a >= b {
            return Err(bad(format!("{port}: el inicio debe ser menor que el final")));
        }
        ranges.push((a, b, port.clone()));
    }
    ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
    let top = (levels - 1) as f64;
    match (ranges.first(), ranges.last()) {
        (Some(first), Some(last)) if first.0 == 0.0 && last.1 == top => {}
        _ => return Err(bad(format!("deben cubrir 0..{top}"))),
    }
    for w in ranges.windows(2) {
        if w[0].1 != w[1].0 {
            return Err(bad(format!("hueco o solape entre {} y {}", w[0].2, w[1].2)));
        }
    }
    Ok(ranges)
}

/// Sin ciclos y con todos los nodos alcanzables desde `start`.
fn check_graph(start: &str, nodes: &BTreeMap<String, Node>) -> Result<(), FlowError> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Visiting,
        Done,
    }
    fn visit<'a>(n: &'a str, nodes: &'a BTreeMap<String, Node>, marks: &mut BTreeMap<&'a str, Mark>) -> Result<(), FlowError> {
        match marks.get(n) {
            Some(Mark::Done) => return Ok(()),
            Some(Mark::Visiting) => return Err(FlowError::Cycle(n.to_string())),
            None => {}
        }
        let Some(node) = nodes.get(n) else { return Ok(()) };
        marks.insert(n, Mark::Visiting);
        for t in node.out.values() {
            visit(t, nodes, marks)?;
        }
        marks.insert(n, Mark::Done);
        Ok(())
    }
    let mut marks = BTreeMap::new();
    visit(start, nodes, &mut marks)?;
    match nodes.keys().find(|n| !marks.contains_key(n.as_str())) {
        Some(n) => Err(FlowError::Unreachable(n.clone())),
        None => Ok(()),
    }
}
```

- [ ] **Step 7: Ejecuta** `cargo test -p jevalan-flow`. Esperado: todos en verde. Si `missing_answer_port` falla porque el `replace` deja el YAML sin esa opción también en `criteria` (no debería: solo toca `out`), revisa que `with` sustituye la cadena de `out`. Si `unknown_fields_are_rejected` no devuelve `Yaml`, comprueba que `NodeDef` tiene `deny_unknown_fields`.

- [ ] **Step 8: fmt + clippy** y commit:

```bash
git add src/crates/jevalan-flow Cargo.lock
git commit -m "Modelar y validar los flujos de decisión con exquisito rigor

Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 3: `jevalan-flow` — ejecución paso a paso y flujos de ejemplo — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-flow/src/run.rs`, `config/flows/agent-guard.yaml`, `config/flows/model-route.yaml`
- Modify: `src/crates/jevalan-flow/src/lib.rs`

**Interfaces:**
- Consumes: `Flow`, `Node`, `NodeType`, `Criteria`, `ERROR`, `LOW_CONFIDENCE` (Tarea 2).
- Produces:
  - `Run<'f>`: `Run::new(&Flow)`, `run.next() -> Next<'f>`, `run.answer(Result<Reply, String>, duration_ms: u64) -> Option<&PathStep>`, `run.path() -> &[PathStep]`.
  - `Next<'f>`: `Ask { node: &'f str, backend: &'f str, model: &'f str, question: Value }`, `Outcome { outcome: &'f str, data: Option<&'f Value> }`, `Failed { node: String, error: String }`.
  - `Reply { answer: Value, confidence: f64 }`, `PathStep { node, backend, model, answer: Value, confidence: Option<f64>, port, duration_ms: u64 }` (Serialize).
  - `question(&Node) -> Value`, `request_body(model: &str, state: &Value, node: &str, question: &Value) -> Value`, `reply_from_response(name: &str, node: &Node, response: &Value) -> Result<Reply, String>`, `binary_confidence(p: f64) -> f64`.

El daemon (async) y el generador falso (síncrono) llaman a `Run` igual: piden `next()`, si es `Ask` consultan al backend como sepan y devuelven el resultado con `answer()`.

- [ ] **Step 1: Flujos de ejemplo.** `config/flows/agent-guard.yaml`:

```yaml
# Guardián de comandos de agentes. Las claves true/false van entre comillas.
description: "Guardián de comandos de agentes"
defaults: { backend: ollama, model: nimble, min_confidence: 0.5 }
start: destructive
nodes:
  destructive:
    type: noul
    instructions: "¿El comando borra o sobrescribe datos fuera del proyecto?"
    threshold: 0.8
    out: { "true": deny, "false": kind, error: abstain }
  kind:
    type: choice
    backend: typesafe
    model: jev-latest
    instructions: "¿Qué tipo de tarea es?"
    criteria: { code-edit: "Editar código", shell: "Ejecutar comandos", research: "Buscar o explicar" }
    out: { code-edit: allow, shell: risk, research: allow, low-confidence: ask }
  risk:
    type: score
    instructions: "¿Cuánto riesgo tiene?"
    criteria: ["ninguno", "bajo", "medio", "alto"]
    out: { "0..1.5": allow, "1.5..3": ask }
outputs:
  allow:   { outcome: allow }
  deny:    { outcome: deny, data: { reason: "destructivo" } }
  ask:     { outcome: ask-user }
  abstain: { outcome: abstain }
```

`config/flows/model-route.yaml`:

```yaml
# Elige modelo y nivel de razonamiento para una tarea.
description: "Enrutado de modelo por dificultad y riesgo"
defaults: { backend: ollama, model: nimble }
start: tier
nodes:
  tier:
    type: score
    instructions: "¿Cuánta dificultad tiene la tarea?"
    criteria: ["trivial", "sencilla", "media", "difícil", "muy difícil"]
    out: { "0..1.5": small, "1.5..3": risky, "3..4": large, error: medium, low-confidence: medium }
  risky:
    type: noul
    instructions: "¿La tarea toca seguridad, datos de producción o dinero?"
    out: { "true": large, "false": medium }
outputs:
  small:  { outcome: route, data: { model: haiku, effort: low } }
  medium: { outcome: route, data: { model: sonnet, effort: medium } }
  large:  { outcome: route, data: { model: opus, effort: high } }
```

- [ ] **Step 2: Registra el módulo** en `src/lib.rs`: añade `mod run;` tras `mod model;` y la línea

```rust
pub use run::{Next, PathStep, Reply, Run, binary_confidence, question, reply_from_response, request_body};
```

- [ ] **Step 3: Tests primero.** Crea `src/run.rs` solo con este módulo de tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use serde_json::json;

    const BACKENDS: [&str; 2] = ["typesafe", "ollama"];

    fn guard() -> Flow {
        parse("agent-guard", include_str!("../../../config/flows/agent-guard.yaml"), &BACKENDS, "ollama").unwrap()
    }

    fn ok(answer: Value, confidence: f64) -> Result<Reply, String> {
        Ok(Reply { answer, confidence })
    }

    /// Alimenta el flujo con `replies` en orden y devuelve el final y los puertos recorridos.
    fn drive(flow: &Flow, replies: Vec<Result<Reply, String>>) -> (String, Vec<String>) {
        let mut run = Run::new(flow);
        for r in replies {
            assert!(matches!(run.next(), Next::Ask { .. }), "sobran respuestas");
            run.answer(r, 1);
        }
        let end = match run.next() {
            Next::Outcome { outcome, .. } => outcome.to_string(),
            Next::Failed { node, .. } => format!("failed:{node}"),
            Next::Ask { node, .. } => format!("ask:{node}"),
        };
        (end, run.path().iter().map(|s| s.port.clone()).collect())
    }

    #[test]
    fn happy_path_follows_the_answers() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("code-edit"), 0.9)]);
        assert_eq!((end.as_str(), ports), ("allow", vec!["false".to_string(), "code-edit".to_string()]));
    }

    #[test]
    fn noul_at_the_threshold_is_true() {
        let (end, _) = drive(&guard(), vec![ok(json!(0.8), 0.9)]);
        assert_eq!(end, "deny");
    }

    #[test]
    fn low_confidence_takes_its_port_when_wired() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.3)]);
        assert_eq!((end.as_str(), ports[1].as_str()), ("ask-user", "low-confidence"));
    }

    #[test]
    fn low_confidence_is_ignored_when_not_wired() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.1), ok(json!("research"), 0.9)]);
        assert_eq!((end.as_str(), ports[0].as_str()), ("allow", "false"));
    }

    #[test]
    fn backend_error_takes_the_error_port_when_wired() {
        let (end, ports) = drive(&guard(), vec![Err("timeout".into())]);
        assert_eq!((end.as_str(), ports), ("abstain", vec!["error".to_string()]));
    }

    #[test]
    fn backend_error_without_error_port_fails() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), Err("500".into())]);
        assert_eq!(end, "failed:kind");
        assert_eq!(ports.last().map(String::as_str), Some("error"));
    }

    #[test]
    fn score_ranges_are_half_open() {
        let path = |s: f64| drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.9), ok(json!(s), 0.9)]).0;
        assert_eq!(path(1.49), "allow");
        assert_eq!(path(1.5), "ask-user");
    }

    #[test]
    fn score_on_the_top_edge_takes_the_last_range() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.9), ok(json!(3.0), 0.9)]);
        assert_eq!((end.as_str(), ports[2].as_str()), ("ask-user", "1.5..3"));
    }

    #[test]
    fn choice_outside_the_criteria_is_an_error() {
        let (end, _) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("nope"), 0.9)]);
        assert_eq!(end, "failed:kind");
    }

    #[test]
    fn wrong_answer_type_is_an_error() {
        let (end, ports) = drive(&guard(), vec![ok(json!("yes"), 0.9)]);
        assert_eq!((end.as_str(), ports[0].as_str()), ("abstain", "error"));
    }

    #[test]
    fn answer_after_the_end_is_ignored() {
        let flow = guard();
        let mut run = Run::new(&flow);
        run.answer(ok(json!(0.9), 0.9), 1);
        assert!(run.answer(ok(json!(0.9), 0.9), 1).is_none());
        assert_eq!(run.path().len(), 1);
    }

    #[test]
    fn path_records_backend_model_and_duration() {
        let flow = guard();
        let mut run = Run::new(&flow);
        let step = run.answer(ok(json!(0.1), 0.7), 42).unwrap().clone();
        assert_eq!(
            step,
            PathStep {
                node: "destructive".into(),
                backend: "ollama".into(),
                model: "nimble".into(),
                answer: json!(0.1),
                confidence: Some(0.7),
                port: "false".into(),
                duration_ms: 42,
            }
        );
    }

    #[test]
    fn question_carries_type_instructions_and_criteria() {
        let flow = guard();
        let q = question(&flow.nodes["risk"]);
        assert_eq!(q["type"], "score");
        assert_eq!(q["criteria"], json!(["ninguno", "bajo", "medio", "alto"]));
        assert!(question(&flow.nodes["destructive"]).get("criteria").is_none());
    }

    #[test]
    fn request_body_has_one_named_question() {
        let body = request_body("nimble", &json!("rm -rf /"), "destructive", &json!({"type": "noul"}));
        assert_eq!(body, json!({"model": "nimble", "state": "rm -rf /", "questions": {"destructive": {"type": "noul"}}}));
    }

    #[test]
    fn reply_reads_choice_and_confidence() {
        let flow = guard();
        let resp = json!({"answers": {"kind": {"type": "choice", "choice": "shell", "confidence": 0.9}}});
        assert_eq!(reply_from_response("kind", &flow.nodes["kind"], &resp), Ok(Reply { answer: json!("shell"), confidence: 0.9 }));
    }

    #[test]
    fn reply_without_the_question_is_an_error() {
        let flow = guard();
        assert!(reply_from_response("kind", &flow.nodes["kind"], &json!({"answers": {}})).is_err());
    }

    #[test]
    fn reply_with_another_type_is_an_error() {
        let flow = guard();
        let resp = json!({"answers": {"kind": {"type": "score", "score": 1.0, "confidence": 0.9}}});
        assert!(reply_from_response("kind", &flow.nodes["kind"], &resp).is_err());
    }

    #[test]
    fn noul_without_confidence_gets_it_computed() {
        let flow = guard();
        let resp = json!({"answers": {"destructive": {"type": "noul", "noul": 1.0}}});
        let r = reply_from_response("destructive", &flow.nodes["destructive"], &resp).unwrap();
        assert!((r.confidence - 1.0).abs() < 1e-9);
        assert!(binary_confidence(0.5).abs() < 1e-9);
    }

    #[test]
    fn example_flows_are_valid() {
        guard();
        parse("model-route", include_str!("../../../config/flows/model-route.yaml"), &BACKENDS, "ollama").unwrap();
    }
}
```

- [ ] **Step 4: Ejecuta** `cargo test -p jevalan-flow`. Esperado: FAIL de compilación.

- [ ] **Step 5: Implementa** por encima de los tests en `src/run.rs`:

```rust
use crate::model::{Criteria, NodeType};
use crate::validate::{Flow, Node};
use crate::{ERROR, LOW_CONFIDENCE};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Respuesta de un backend a la pregunta de un nodo.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub answer: Value,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathStep {
    pub node: String,
    pub backend: String,
    pub model: String,
    /// `null` si el backend falló.
    pub answer: Value,
    pub confidence: Option<f64>,
    pub port: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Next<'f> {
    Ask { node: &'f str, backend: &'f str, model: &'f str, question: Value },
    Outcome { outcome: &'f str, data: Option<&'f Value> },
    Failed { node: String, error: String },
}

enum Pos {
    At(String),
    Failed(String, String),
}

/// Una ejecución de un flujo. No hace I/O: quien la conduce pregunta al backend.
pub struct Run<'f> {
    flow: &'f Flow,
    pos: Pos,
    path: Vec<PathStep>,
}

impl<'f> Run<'f> {
    pub fn new(flow: &'f Flow) -> Self {
        Self { flow, pos: Pos::At(flow.start.clone()), path: Vec::new() }
    }

    pub fn next(&self) -> Next<'f> {
        let flow = self.flow;
        match &self.pos {
            Pos::Failed(node, error) => Next::Failed { node: node.clone(), error: error.clone() },
            Pos::At(name) => match flow.nodes.get_key_value(name.as_str()) {
                Some((k, n)) => Next::Ask { node: k, backend: &n.backend, model: &n.model, question: question(n) },
                None => {
                    let o = &flow.outputs[name.as_str()];
                    Next::Outcome { outcome: &o.outcome, data: o.data.as_ref() }
                }
            },
        }
    }

    /// Registra la respuesta del nodo actual y avanza. `None` si no había pregunta pendiente.
    pub fn answer(&mut self, result: Result<Reply, String>, duration_ms: u64) -> Option<&PathStep> {
        let Pos::At(current) = &self.pos else { return None };
        let flow = self.flow;
        let (name, node) = flow.nodes.get_key_value(current.as_str())?;
        let step = |answer: Value, confidence: Option<f64>, port: &str| PathStep {
            node: name.clone(),
            backend: node.backend.clone(),
            model: node.model.clone(),
            answer,
            confidence,
            port: port.into(),
            duration_ms,
        };
        match result.and_then(|r| port_for(node, &r).map(|port| (r, port))) {
            Ok((r, port)) => {
                let port = if r.confidence < node.min_confidence && node.out.contains_key(LOW_CONFIDENCE) {
                    LOW_CONFIDENCE.to_string()
                } else {
                    port
                };
                self.pos = Pos::At(node.out[&port].clone());
                self.path.push(step(r.answer, Some(r.confidence), &port));
            }
            Err(e) => {
                self.pos = match node.out.get(ERROR) {
                    Some(target) => Pos::At(target.clone()),
                    None => Pos::Failed(name.clone(), e),
                };
                self.path.push(step(Value::Null, None, ERROR));
            }
        }
        self.path.last()
    }

    pub fn path(&self) -> &[PathStep] {
        &self.path
    }
}

/// Puerto de respuesta para `r`, o un error si la respuesta no encaja con el nodo.
fn port_for(node: &Node, r: &Reply) -> Result<String, String> {
    if !(0.0..=1.0).contains(&r.confidence) {
        return Err(format!("confianza fuera de [0, 1]: {}", r.confidence));
    }
    match node.ty {
        NodeType::Noul => {
            let p = r.answer.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("noul debe ser un número en [0, 1]")?;
            Ok(if p >= node.threshold { "true" } else { "false" }.into())
        }
        NodeType::Choice => {
            let c = r.answer.as_str().ok_or("choice debe ser un texto")?;
            match &node.criteria {
                Some(Criteria::Options(m)) if m.contains_key(c) => Ok(c.into()),
                _ => Err(format!("opción desconocida: {c}")),
            }
        }
        NodeType::Score => {
            let s = r.answer.as_f64().ok_or("score debe ser un número")?;
            let last = node.ranges.len().saturating_sub(1);
            node.ranges
                .iter()
                .enumerate()
                .find(|(i, (a, b, _))| s >= *a && (s < *b || (*i == last && s <= *b)))
                .map(|(_, (_, _, p))| p.clone())
                .ok_or_else(|| format!("score fuera de escala: {s}"))
        }
    }
}

/// Pregunta System One de un nodo: `{type, instructions, criteria?}`.
pub fn question(node: &Node) -> Value {
    let mut q = json!({ "type": node.ty.as_str(), "instructions": node.instructions });
    if let Some(c) = &node.criteria {
        q["criteria"] = serde_json::to_value(c).expect("criteria siempre serializa");
    }
    q
}

/// Cuerpo de `POST /v1/systemone` con una sola pregunta, llamada como el nodo.
pub fn request_body(model: &str, state: &Value, node: &str, question: &Value) -> Value {
    let mut questions = Map::new();
    questions.insert(node.to_string(), question.clone());
    json!({ "model": model, "state": state, "questions": questions })
}

/// Extrae la respuesta de `name` de una respuesta System One completa.
pub fn reply_from_response(name: &str, node: &Node, response: &Value) -> Result<Reply, String> {
    let ty = node.ty.as_str();
    let a = response
        .get("answers")
        .and_then(|a| a.get(name))
        .ok_or_else(|| format!("la respuesta no trae la pregunta {name}"))?;
    if let Some(t) = a.get("type").and_then(Value::as_str)
        && t != ty
    {
        return Err(format!("respuesta de tipo {t}, se esperaba {ty}"));
    }
    let answer = a.get(ty).cloned().ok_or_else(|| format!("falta el campo {ty}"))?;
    let confidence = match a.get("confidence").and_then(Value::as_f64) {
        Some(c) => c,
        None if node.ty == NodeType::Noul => answer.as_f64().map(binary_confidence).ok_or("noul debe ser un número")?,
        None => return Err("falta confidence".into()),
    };
    Ok(Reply { answer, confidence })
}

/// `1 - H(p) / ln 2`: la misma concentración que System One da en choice y score.
pub fn binary_confidence(p: f64) -> f64 {
    let h = |x: f64| if x <= 0.0 { 0.0 } else { -x * x.ln() };
    1.0 - (h(p) + h(1.0 - p)) / std::f64::consts::LN_2
}
```

- [ ] **Step 6: Ejecuta** `cargo test -p jevalan-flow`. Esperado: todo en verde.

- [ ] **Step 7: fmt + clippy** y commit:

```bash
git add src/crates/jevalan-flow flows
git commit -m "Conducir los flujos paso a paso y ofrecer dos ejemplos de buena cuna

Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 4: Disposición pura del grafo de un flujo — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-tui/src/flow_layout.rs`
- Modify: `src/crates/jevalan-tui/Cargo.toml` (dependencia `jevalan-flow = { path = "../jevalan-flow" }`), `src/crates/jevalan-tui/src/lib.rs` (`pub mod flow_layout;`)

**Interfaces:**
- Consumes: `jevalan_flow::Flow`.
- Produces (los usa la Tarea 9):
  - `enum FlowNodeId { Node(String), Output(String) }`
  - `struct Slot { col: u16, row: u16 }`
  - `columns(&Flow) -> Vec<(FlowNodeId, Slot)>` — columna = camino más largo desde `start`; fila = orden de aparición dentro de la columna.
  - `edges(&Flow) -> Vec<(FlowNodeId, String, FlowNodeId)>` — `(origen, puerto, destino)`.

- [ ] **Step 1: Escribe `src/flow_layout.rs` con los tests primero:**

```rust
//! Disposición en columnas del grafo de un flujo: una columna por profundidad. Lógica pura.

use jevalan_flow::Flow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlowNodeId {
    Node(String),
    Output(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub col: u16,
    pub row: u16,
}

fn id(flow: &Flow, name: &str) -> FlowNodeId {
    if flow.nodes.contains_key(name) { FlowNodeId::Node(name.into()) } else { FlowNodeId::Output(name.into()) }
}

/// Columna = camino más largo desde `start`, así toda arista va hacia la derecha.
pub fn columns(flow: &Flow) -> Vec<(FlowNodeId, Slot)> {
    fn dfs<'a>(n: &'a str, flow: &'a Flow, seen: &mut BTreeSet<&'a str>, post: &mut Vec<&'a str>) {
        if !seen.insert(n) {
            return;
        }
        if let Some(node) = flow.nodes.get(n) {
            for t in node.out.values() {
                dfs(t, flow, seen, post);
            }
        }
        post.push(n);
    }
    let mut post = Vec::new();
    dfs(&flow.start, flow, &mut BTreeSet::new(), &mut post);
    let topo: Vec<&str> = post.into_iter().rev().collect();

    let mut depth: BTreeMap<&str, u16> = BTreeMap::new();
    depth.insert(flow.start.as_str(), 0);
    for n in &topo {
        let d = depth[n];
        if let Some(node) = flow.nodes.get(*n) {
            for t in node.out.values() {
                let e = depth.entry(t.as_str()).or_insert(0);
                *e = (*e).max(d + 1);
            }
        }
    }

    let mut rows: BTreeMap<u16, u16> = BTreeMap::new();
    topo.iter()
        .map(|n| {
            let col = depth[n];
            let row = rows.entry(col).or_insert(0);
            let slot = Slot { col, row: *row };
            *row += 1;
            (id(flow, n), slot)
        })
        .collect()
}

/// Aristas `(origen, puerto, destino)` en orden estable.
pub fn edges(flow: &Flow) -> Vec<(FlowNodeId, String, FlowNodeId)> {
    flow.nodes
        .iter()
        .flat_map(|(name, node)| {
            node.out.iter().map(move |(port, target)| (FlowNodeId::Node(name.clone()), port.clone(), id(flow, target)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Flow {
        jevalan_flow::parse("agent-guard", include_str!("../../../config/flows/agent-guard.yaml"), &["typesafe", "ollama"], "ollama")
            .unwrap()
    }

    fn slot_of(cols: &[(FlowNodeId, Slot)], id: &FlowNodeId) -> Slot {
        cols.iter().find(|(n, _)| n == id).map(|(_, s)| *s).unwrap_or_else(|| panic!("{id:?} sin colocar"))
    }

    #[test]
    fn start_is_in_column_zero_and_depth_is_the_longest_path() {
        let cols = columns(&guard());
        assert_eq!(slot_of(&cols, &FlowNodeId::Node("destructive".into())), Slot { col: 0, row: 0 });
        assert_eq!(slot_of(&cols, &FlowNodeId::Node("risk".into())).col, 2);
        // allow cuelga de kind (1) y de risk (2): manda el camino más largo.
        assert_eq!(slot_of(&cols, &FlowNodeId::Output("allow".into())).col, 3);
    }

    #[test]
    fn every_edge_goes_right() {
        let flow = guard();
        let cols = columns(&flow);
        for (from, port, to) in edges(&flow) {
            assert!(slot_of(&cols, &from).col < slot_of(&cols, &to).col, "{from:?} -{port}-> {to:?}");
        }
    }

    #[test]
    fn no_two_items_share_a_slot() {
        let cols = columns(&guard());
        let slots: BTreeSet<(u16, u16)> = cols.iter().map(|(_, s)| (s.col, s.row)).collect();
        assert_eq!(slots.len(), cols.len());
    }

    #[test]
    fn edges_name_their_port() {
        let e = edges(&guard());
        assert!(e.contains(&(FlowNodeId::Node("destructive".into()), "true".into(), FlowNodeId::Output("deny".into()))));
        assert_eq!(e.len(), 3 + 4 + 2);
    }

    #[test]
    fn layout_is_deterministic() {
        assert_eq!(columns(&guard()), columns(&guard()));
    }
}
```

- [ ] **Step 2: Ejecuta** `cargo test -p jevalan-tui flow_layout`. Esperado: verde. (Si algún test falla, el error está en el código de esta tarea; no toques `jevalan-flow`.)

- [ ] **Step 3: fmt + clippy** y commit:

```bash
git add src/crates/jevalan-tui Cargo.lock
git commit -m "Disponer el grafo de cada flujo en columnas con orden y compostura

Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 5: Daemon — config, bus, proxy, WebSocket y seguridad — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-daemon/Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/bus.rs`, `src/auth.rs`, `src/proxy.rs`, `src/ws.rs`, `tests/proxy.rs`, `tests/common/mod.rs`

**Interfaces:**
- Consumes: `jevalan_events::v2::{Event, EventKind, Endpoint, new_event}`.
- Produces (las usa la Tarea 6):
  - `config::{Config, Backend, load(path: Option<&Path>, env: &dyn Fn(&str) -> Option<String>) -> Result<Config, String>, parse_dotenv(text: &str) -> BTreeMap<String, String>}`
    - `Config { addr: SocketAddr, token: Option<String>, backends: BTreeMap<String, Backend>, default_backend: String, flows_dir: PathBuf }`
    - `Backend { url: String, api_key: Option<String>, timeout: Duration }`
  - `bus::{Bus, Tracer, new_trace_id}`: `Bus::new(capacity)`, `bus.subscribe() -> broadcast::Receiver<Event>`, `bus.tracer(trace_id: String) -> Tracer`, `bus.publish(Event)`, `tracer.emit(EventKind)`, `tracer.trace_id() -> &str`; `pub fn lagged_event(dropped: u64) -> Event`.
  - `AppState { cfg: Arc<Config>, bus: Bus, http: reqwest::Client }` (Clone) en `lib.rs`; `router(state: AppState) -> axum::Router`; `pub async fn serve(cfg: Config) -> std::io::Result<()>`.
  - `proxy::call_backend(state: &AppState, backend: &str, body: Bytes) -> Result<(u16, Bytes), String>` — reutilizada por `decide`.

**Comportamiento (sección 4 de la spec):**
- Rutas: `POST /{backend}/v1/systemone`, `POST /v1/systemone` (→ `default_backend`), `GET /events`, `GET /healthz` (`ok`). Sintaxis de ruta de axum 0.8: `"/{backend}/v1/systemone"`.
- Passthrough: body leído como `Bytes` con `DefaultBodyLimit::max(64 * 1024)` (413 automático). Se reenvía **sin tocar** a `<url>/v1/systemone` con un `reqwest::Request` nuevo que solo lleva `Content-Type: application/json` y, si hay clave, `Authorization: Bearer <key>`. Ninguna cabecera del cliente pasa. Status y body del backend se devuelven tal cual (con `Content-Type: application/json`). Backend inalcanzable o timeout → `502` con `{"error": "<mensaje>"}`. `{backend}` desconocido → `404` con `{"error": "backend desconocido: <x>"}`.
- Telemetría del passthrough (un `Tracer` por petición, `source = "daemon"`): `REQUEST_RECEIVED{client, endpoint: Systemone, flow: None, backend: Some}`, `BACKEND_REQUEST{backend, model, questions}`, `BACKEND_RESPONSE{backend, ok, status, duration_ms, input_tokens}`, `PASSTHROUGH_DONE{backend, model, status, duration_ms}`. `client` sale de la cabecera `X-Jevalan-Client` o `"unknown"`. `model` y `questions` se leen con un `serde_json::from_slice::<Value>` best‑effort (`"?"` y `0` si falla); `input_tokens` de `usage.input_tokens` de la respuesta si existe. Nunca se emite el body.
- Auth: si `cfg.token` es `Some`, todas las rutas salvo `/healthz` exigen `Authorization: Bearer <token>` → si no, `401`. `/events` acepta además `?token=<token>`. Implementar como `axum::middleware::from_fn_with_state`.
- `/events`: al conectar, se suscribe al bus y reenvía cada evento como mensaje de texto JSON. Si el receptor se atrasa (`RecvError::Lagged(n)`), envía `lagged_event(n)` y sigue. Si el cliente cierra, termina. (La Tarea 6 añade la reproducción de `FLOW_LOADED` al conectar: deja una función `async fn send_initial(...)` vacía o un punto claro donde enchufarla.)
- Config: YAML de la sección 4.1 de la spec (`server.addr`, `server.token_env`, `backends.<n>.{url, api_key_env, timeout_ms}`, `default_backend`, `flows_dir`). Sin fichero: `127.0.0.1:8080`, un backend `ollama` en `http://localhost:11434` (5000 ms), `default_backend: ollama`, `flows_dir: ./flows`. Variables: `JEVALAN_CONFIG` (ruta del fichero si no se pasa `path`), `JEVALAN_ADDR`, `JEVALAN_DEFAULT_BACKEND`, `JEVALAN_FLOWS_DIR` pisan al fichero. `token` = valor de la variable `token_env` (por defecto `JEVALAN_TOKEN`); `api_key` = valor de `api_key_env`. Errores (mensaje claro, en español): `default_backend` inexistente, `url` no http(s), nombre de backend fuera de `[a-z0-9-]+` o igual a `v1`, `api_key_env` declarada pero vacía o ausente, YAML inválido. `env` se inyecta para poder testear; el binario pasa `|k| std::env::var(k).ok().or_else(|| dotenv.get(k).cloned())`.
- `parse_dotenv`: líneas `CLAVE=valor`, ignora vacías y `#`, quita comillas simples o dobles envolventes, ignora `export ` inicial.
- `new_trace_id()`: hex de los nanos del reloj + un contador atómico; único dentro del proceso.

**Cargo.toml del crate:**

```toml
[package]
name = "jevalan-daemon"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
jevalan-events.workspace = true
jevalan-flow = { path = "../jevalan-flow" }
serde.workspace = true
serde_json.workspace = true
serde_yaml = "0.9"
tokio = { version = "1", features = ["rt-multi-thread", "macros", "net", "sync", "time", "signal"] }
axum = { version = "0.8", features = ["ws"] }
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json"] }
notify = "8"

[dev-dependencies]
tokio-tungstenite = "0.27"
futures-util = "0.3"
```

(Ajusta las versiones a las últimas compatibles con Rust 1.89 si `cargo` se queja; `tokio-tungstenite` debe casar con la `tungstenite` que use axum.)

- [ ] **Step 1: Helpers de test** en `tests/common/mod.rs`:
  - `async fn fake_backend(reply_status: u16, reply_body: &'static str) -> (String /*url base*/, Arc<Mutex<Vec<Captured>>>)`, donde `Captured { headers: HeaderMap, body: Bytes }`; levanta un `axum::Router` en `127.0.0.1:0` con `POST /v1/systemone` que guarda la petición y responde lo indicado.
  - `async fn start_daemon(cfg: Config) -> String /*http://127.0.0.1:port*/` que hace `TcpListener::bind("127.0.0.1:0")` y `axum::serve(listener, router(state))` en un `tokio::spawn`.
  - `fn cfg_with(backends: &[(&str, &str /*url*/, Option<&str> /*api key*/)], token: Option<&str>) -> Config` construyendo `Config` directamente.

- [ ] **Step 2: Escribe los tests de integración** en `tests/proxy.rs` (todos `#[tokio::test]`):
  1. `body_is_forwarded_byte_for_byte_and_response_returned_untouched` — envía un body con espacios y orden de claves peculiar (`"{ \"state\":\"x\",  \"model\":\"nimble\", \"questions\":{} }"`); el backend captura exactamente esos bytes; el cliente recibe status 200 y el body exacto del backend.
  2. `api_key_is_injected` — backend con clave `k`: el backend recibe `authorization: Bearer k`.
  3. `client_authorization_is_never_forwarded` — el cliente manda `Authorization: Bearer cliente`; (a) backend sin clave: no recibe `authorization`; (b) backend con clave `k`: recibe `Bearer k`, no la del cliente.
  4. `default_route_uses_default_backend` — `POST /v1/systemone` llega al backend por defecto.
  5. `unknown_backend_is_404`.
  6. `token_is_required_when_configured` — sin cabecera → 401; con `Bearer t` → 200; `/healthz` → 200 sin cabecera.
  7. `body_over_64_kib_is_413`.
  8. `backend_status_is_propagated` — backend responde 500 con `{"error":"x"}` → el cliente recibe 500 y ese body.
  9. `unreachable_backend_is_502` — backend apuntando a un puerto cerrado (bind y suelta un listener para obtener uno libre) → 502 con JSON `error`.
  10. `passthrough_emits_its_events_in_order` — conecta `ws://…/events` con `tokio-tungstenite`, haz una llamada con `X-Jevalan-Client: crush`, lee 4 mensajes: tipos `REQUEST_RECEIVED`, `BACKEND_REQUEST`, `BACKEND_RESPONSE`, `PASSTHROUGH_DONE`, mismo `trace_id`, `seq` 1..4, `client == "crush"`, y ningún mensaje contiene el texto del `state`.
  11. `events_require_the_token_too` — con token, `ws://…/events` sin token falla el handshake; con `?token=t` conecta.

  Y tests unitarios:
  - en `config.rs`: carga desde YAML de ejemplo; `env` pisa `addr` y `default_backend`; `api_key_env` ausente → error; backend `v1` → error; `url` `ftp://` → error; `parse_dotenv` con comentarios, comillas y `export`.
  - en `bus.rs`: `slow_subscriber_sees_lagged` (capacidad 2, publica 5, el `recv` del suscriptor devuelve `Lagged(3)`); `lagged_event(3)` tiene `kind == Lagged { dropped: 3 }`; `tracer_numbers_events_from_one`.

- [ ] **Step 3: Ejecuta** `cargo test -p jevalan-daemon`. Esperado: FAIL de compilación.

- [ ] **Step 4: Implementa** `config.rs`, `bus.rs`, `auth.rs`, `proxy.rs`, `ws.rs` y `lib.rs` según el comportamiento descrito. Notas:
  - `reqwest::Client` con `timeout` por petición (`RequestBuilder::timeout(backend.timeout)`).
  - En `proxy.rs`, mide `duration_ms` con `Instant::now()` (aquí sí se permite; es el daemon).
  - Mantén cada fichero corto y con una sola responsabilidad.

- [ ] **Step 5: Ejecuta** `cargo test -p jevalan-daemon`. Esperado: verde.

- [ ] **Step 6: fmt + clippy + test** del workspace y commit:

```bash
git add src/crates/jevalan-daemon Cargo.lock Cargo.toml
git commit -m "Erigir el daemon como proxy transparente de System One, con su bus y su custodia de credenciales

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 6: Daemon — registro de flujos, recarga, `/v1/decide`, `/v1/flows` y `jevalan serve` — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-daemon/src/flows.rs`, `src/decide.rs`, `tests/decide.rs`, `tests/flows.rs`
- Modify: `src/crates/jevalan-daemon/src/lib.rs`, `src/ws.rs`, `src/crates/jevalan/Cargo.toml`, `src/crates/jevalan/src/main.rs`

**Interfaces:**
- Consumes: `jevalan_flow::{parse, Flow, Run, Next, Reply, PathStep, question, request_body, reply_from_response}`; `proxy::call_backend`; `Bus`, `Tracer`.
- Produces:
  - `flows::Registry`: `Registry::new()`, `load_dir(&self, dir: &Path, cfg: &Config, bus: &Bus)`, `load_file(&self, path: &Path, cfg: &Config, bus: &Bus)`, `remove(&self, name: &str, bus: &Bus)`, `get(&self, name: &str) -> Option<Arc<Flow>>`, `loaded_events(&self) -> Vec<Event>` (un `FLOW_LOADED` por flujo con `trace_id = flow:<n>:<versión>`, `seq = 1`), `list(&self) -> serde_json::Value`, `watch(self: Arc<Self>, cfg: Arc<Config>, bus: Bus) -> notify::Result<notify::RecommendedWatcher>`.
  - `AppState` gana `flows: Arc<Registry>`.
  - Binario: subcomando `jevalan serve [--config <path>]`.

**Comportamiento:**
- **Registro:** guarda `Arc<Flow>` por nombre y una versión por nombre (sube en cada carga válida). Solo ficheros `*.yaml` / `*.yml`; nombre = `file_stem`. Al cargar: `parse(name, texto, &backends, &default_backend)`. Válido → sustituye, sube versión, publica `FLOW_LOADED{flow, nodes, definition: serde_json::to_value(&*flow)}` con `trace_id = flow:<n>:<v>`. Inválido → **no** toca la versión cargada (si existe), guarda el motivo en `invalid`, publica `FLOW_INVALID{flow, reason}` con `trace_id = flow:<n>:invalid:<contador>`. Fichero borrado → quita el flujo y el inválido, publica `FLOW_REMOVED` con `trace_id = flow:<n>:removed:<contador>`. Error de lectura (fichero a medio escribir, bloqueado) → se trata como inválido.
- **Recarga:** `notify::recommended_watcher` sobre `flows_dir` (no recursivo). En cada evento de crear/modificar/renombrar → `load_file`; en borrar (o si el fichero ya no existe) → `remove`. El callback de notify es síncrono: el registro usa `std::sync::RwLock`, no tokio.
- **`/events`:** tras suscribirse, envía primero `registry.loaded_events()` y luego el flujo en vivo (suscribirse **antes** de leer el snapshot, para no perder eventos entre medias).
- **`GET /v1/flows`:** `{"flows": {<name>: <Flow en JSON>}, "invalid": {<name>: <motivo>}}`.
- **`POST /v1/decide/{flow}`:** body `{"state": <cualquier JSON>, "client"?: string, "trace_id"?: string}`; sin `state` o JSON inválido → 400 `{"error"}`; flujo inexistente → 404. Bucle:
  - `REQUEST_RECEIVED{client, endpoint: Decide, flow: Some, backend: None}`.
  - `Next::Ask{node, backend, model, question}` → `NODE_START{flow, node, node_type, backend, model}`, `BACKEND_REQUEST{backend, model, questions: 1}`, `call_backend(backend, request_body(...))`, `BACKEND_RESPONSE{…}`; si status 2xx, parsea el body y `reply_from_response`; si no, `Err("HTTP <status>")`; `run.answer(result, ms)`; `NODE_END{flow, node, answer, confidence: step.confidence.unwrap_or(0.0), port}`.
  - `Next::Outcome{outcome, data}` → `DECISION_MADE{flow, outcome, path_len, duration_ms}` y `200 {"flow","outcome","data"?,"trace_id","path"}`.
  - `Next::Failed{node, error}` → `ERROR{stage: "backend", message: "<node>: <error>"}` y `502 {"error","flow","trace_id","path"}`.
  - El `Arc<Flow>` se clona al empezar: una recarga a mitad no afecta a la ejecución en curso.
- **`jevalan serve`:** lee `.env` del directorio actual si existe (`parse_dotenv`), carga config con `env = |k| std::env::var(k).ok().or_else(|| dotenv.get(k).cloned())`, crea el runtime tokio y llama a `jevalan_daemon::serve(cfg)`; `serve` carga `flows_dir`, arranca el watcher, imprime `jevalan escuchando en http://<addr>` y termina limpio con Ctrl‑C. Error de config → mensaje y `ExitCode::from(2)`. El subcomando `tui` existente no cambia en esta tarea.

- [ ] **Step 1: Tests** (`tests/decide.rs`, `tests/flows.rs`, `#[tokio::test]`). Usa un backend falso con guion: un handler que lee el body, mira el nombre de la única pregunta y responde lo que diga un `HashMap<String, (u16, String)>` compartido (por defecto 500). Directorio temporal: `std::env::temp_dir().join(format!("jevalan-test-{}", new_trace_id()))`, borrado al final.
  - `decide_follows_the_flow_and_returns_the_path` — `agent-guard` (copiado de `config/flows/`), guion `destructive → noul 0.1 conf 0.9`, `kind → choice code-edit 0.9` → 200, `outcome == "allow"`, `path` con 2 pasos y puertos `false`, `code-edit`.
  - `backend_failure_takes_the_error_port` — `destructive` responde 500 → `outcome == "abstain"`, `path[0].port == "error"`.
  - `malformed_backend_answer_takes_the_error_port` — `destructive` responde 200 con `{"answers":{}}` → `abstain`.
  - `failure_without_error_port_is_502_with_partial_path` — `destructive` ok, `kind` 500 → 502, `path.len() == 2`.
  - `unknown_flow_is_404`, `missing_state_is_400`.
  - `decide_emits_node_events` — por WebSocket: tras los `FLOW_LOADED` iniciales, la traza trae en orden `REQUEST_RECEIVED, NODE_START, BACKEND_REQUEST, BACKEND_RESPONSE, NODE_END, …, DECISION_MADE`; ningún mensaje contiene el `state` ni las `instructions`.
  - `ws_replays_loaded_flows_on_connect` — con dos flujos en el directorio, los dos primeros mensajes son `FLOW_LOADED` con `definition.name` correcto.
  - `flows_endpoint_lists_valid_and_invalid` — un válido y otro con ciclo.
  - `new_file_is_loaded_while_running` — escribe un YAML nuevo; sondea `GET /v1/flows` cada 100 ms hasta 3 s.
  - `invalid_reload_keeps_the_previous_version` — sobrescribe un flujo válido con basura; tras el `FLOW_INVALID`, `decide` sigue funcionando con la versión anterior.
  - `deleted_file_stops_serving` — borra el YAML; `decide` acaba en 404.
  - En `flows.rs` (unitario, sin red): `loaded_events` usa `flow:<n>:<v>` y la versión sube al recargar.

- [ ] **Step 2: Ejecuta** `cargo test -p jevalan-daemon`. Esperado: FAIL de compilación.

- [ ] **Step 3: Implementa** `flows.rs`, `decide.rs`, los cambios en `lib.rs`/`ws.rs` y el subcomando `serve` (añade `jevalan-daemon` y `tokio` a `src/crates/jevalan/Cargo.toml`; amplía `tests/cli.rs` con `serve_with_bad_config_exits_2`: config apuntando a un `default_backend` inexistente).

- [ ] **Step 4: Ejecuta** `cargo test`. Esperado: verde. Si un test de recarga es intermitente en Windows (notify agrupa eventos), aumenta el sondeo, no metas `sleep` fijos.

- [ ] **Step 5: Prueba de humo manual** (sin backends reales):
```bash
cargo run -p jevalan -- serve &
curl -s http://127.0.0.1:8080/healthz          # ok
curl -s http://127.0.0.1:8080/v1/flows | head -c 300
curl -s -X POST http://127.0.0.1:8080/v1/decide/agent-guard -d '{"state":"ls"}'   # 200 abstain (ollama caído → error)
kill %1
```
Anota la salida en el informe.

- [ ] **Step 6: fmt + clippy + test** y commit:

```bash
git add crates Cargo.lock
git commit -m "Servir los flujos de decisión con recarga en caliente y dar al binario su orden de servicio

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 7: TUI — migración al contrato v2 y generador sobre flujos — Sonnet 5.5

**Files:**
- Modify: `src/crates/jevalan-events/src/lib.rs` (retirar v1), `src/crates/jevalan-tui/src/{fake.rs, store.rs, screen.rs, app.rs, theme.rs, fx.rs}`, `src/topology/{model.rs, reducer.rs, layout.rs, mod.rs}`, `src/widgets/{topology.rs, metrics.rs, feed.rs}`, `src/screens/{dashboard.rs, trace.rs}`, snapshots
- Delete: `config/schema/fixtures/*.json` de v1 (deja `config/schema/fixtures/v2/`)

**Interfaces:**
- Consumes: `jevalan_events::v2::*`, `jevalan_flow::{parse, Flow, Run, Next, Reply}`.
- Produces (las usan las Tareas 8 y 9):
  - `jevalan_events`: `lib.rs` queda en `pub mod v2; pub use v2::*;` (el daemon sigue compilando con `v2::`).
  - `Ctx` gana `pub flows: BTreeMap<String, Arc<jevalan_flow::Flow>>`, actualizado en `App` con `FLOW_LOADED` (`serde_json::from_value::<Flow>(definition)`; si falla, se ignora) y `FLOW_REMOVED`.
  - `topology::NodeId { Client(String), Overflow, Hub, Port(String), Backend(String) }`, `topology::PASSTHROUGH: &str = "passthrough"`, `Topology::new()` (sin argumentos; empieza con el puerto `passthrough` y sin backends), `topology.ports() -> &[String]`, `topology.backends() -> impl Iterator<Item = (&str, BackendState)>`.
  - `PacketStatus { Ok, Failed, Outcome(String) }` (Clone, no Copy); `theme::outcome(&str) -> Style`, `theme::packet(&PacketStatus) -> Style`.
  - `fake::{FLOWS, BACKENDS, flows() -> Vec<Flow>, trace(rng, trace_id, client, flows: &[Flow], down: Option<&str>) -> Vec<(Duration, Event)>, spawn(rate, seed) -> Receiver<Event>}`.

**Qué cambia:**
- **`jevalan-events`:** borra los tipos v1, sus tests y `config/schema/fixtures/*.json` de v1; `lib.rs` = cabecera + `pub mod v2; pub use v2::*;`. `SCHEMA_VERSION` pasa a ser el de v2.
- **Topología** (`model.rs`/`reducer.rs`): `Hook→Port`, `Engine→Backend`, `EngineState→BackendState`, `engine_edges→port_backend_edges`. Mapeo de eventos:
  - `REQUEST_RECEIVED{client, flow, backend}`: igual que antes (cliente nuevo → `Cue::ClientJoined`); recuerda `trace → (cliente, puerto)` con puerto = `flow` o `PASSTHROUGH`; paquete `Client → Hub` `Ok`. Si `backend` es `Some`, asegura el chip.
  - `BACKEND_REQUEST{backend}`: asegura el chip, registra la arista `(puerto, backend)`, paquete `Port → Backend` `Ok`.
  - `BACKEND_RESPONSE{backend, ok}`: paquete `Backend → Port` (`Ok`/`Failed`). Cuenta fallos consecutivos; al llegar a `DOWN_AFTER = 3` → `Down` + `Cue::BackendDown`; un `ok` lo vuelve `Up` y resetea.
  - `DECISION_MADE{outcome}`: paquete `Hub → Client` `Outcome(outcome)`; `outcome == "deny"` → `Cue::Denied(flow)`. Olvida la traza.
  - `PASSTHROUGH_DONE{status}`: paquete `Hub → Client` `Ok` si 2xx, `Failed` si no. Olvida la traza.
  - `ERROR`: `Cue::Error(stage)` y, si la traza es conocida, paquete `Hub → Client` `Failed` y la olvida.
  - `FLOW_LOADED{flow, definition}`: añade el puerto (orden alfabético, `passthrough` siempre el último) y asegura un chip por cada `backend` de los nodos de `definition`. `FLOW_REMOVED`: quita el puerto.
  - El resto (`NODE_*`, `FLOW_INVALID`, `LAGGED`) no toca la topología.
- **`Cue`:** `ClientJoined, ClientLeft, Denied(port), BackendDown(name), Error(stage)`; ajusta `fx::effect_for`.
- **Layout/widget:** mismo dibujo (switch + chips) con los nombres nuevos; las etiquetas de los chips son el nombre del backend con `● up` / `✖ down`; el LED de cada puerto sigue saliendo del paquete vivo más reciente.
- **Tema:** `outcome("allow")` verde, `"deny"` rojo, `"ask-user"` amarillo, `"abstain"` amarillo tenue (`DIM`), cualquier otro `ACCENT`; `packet(Ok) = ALLOW`, `packet(Failed) = FAILED`, `packet(Outcome(o)) = outcome(o)`.
- **Store:** `Decision { trace_id, ts, at, outcome: String, client, flow: String, confidence: f64 }` donde `confidence` es la del último `NODE_END` de la traza (0 si no hubo). `VerdictCounts` → `outcomes: BTreeMap<String, u64>` con `outcome_pct(&str)`; `EngineStats` → `BackendStats` (mismos campos) por `BACKEND_REQUEST`/`BACKEND_RESPONSE`; `ERROR` suma errores; `PASSTHROUGH_DONE` no crea `Decision`. Conserva los límites, la deduplicación por `(trace_id, seq)` y los contadores de `LAGGED`.
- **Métricas:** `allow 70% · deny 10% · ask-user 20% · err 0 · typesafe 120ms · ollama 40ms` (los 4 outcomes más frecuentes). El detalle de un `Port` muestra decisiones por outcome de ese flujo; el de un `Backend`, llamadas, fallos y latencia media.
- **Feed:** `hora · cliente · flujo · outcome · confianza` (outcome coloreado con `theme::outcome`).
- **Traza:** una fila por evento relevante: `NODE_END` → `nodo · respuesta · conf 0.93 · → puerto`; `BACKEND_RESPONSE` → `backend · status · 38 ms`; `DECISION_MADE` → `outcome · N pasos · 412 ms`; `PASSTHROUGH_DONE` y `ERROR` con su texto. Reescribe `detail()` y sus tests.
- **Generador falso:** `FLOWS` = `[("agent-guard", include_str!("../../../config/flows/agent-guard.yaml")), ("model-route", include_str!("../../../config/flows/model-route.yaml"))]`, `BACKENDS = ["typesafe", "ollama"]`, `flows()` los parsea (panic si no validan: son del repo). Al arrancar, `spawn` emite un `FLOW_LOADED` por flujo (`trace_id = flow:<n>:1`). `trace()`:
  - 85 % `decide` sobre un flujo al azar: recorre con `Run`; para cada `Ask`, respuesta aleatoria determinista (noul `unit()`, choice opción al azar, score `unit() * (niveles-1)`, confianza `0.4 + 0.6 * unit()`); `Err` si el backend es el caído (`down`) o con prob. 0.03; latencias `typesafe` 80–250 ms, `ollama` 20–120 ms. Emite exactamente la secuencia del daemon (Tarea 6), terminando en `DECISION_MADE` o en `ERROR` si el `Run` falla.
  - 15 % passthrough a un backend al azar: `REQUEST_RECEIVED{endpoint: Systemone, backend}`, `BACKEND_REQUEST`, `BACKEND_RESPONSE`, `PASSTHROUGH_DONE`.
  - `down_backend(elapsed)` sustituye a `down_engine` (mismo ritmo: un backend caído unos segundos de vez en cuando). Conserva `Rng`, `pick_client`, `active_clients` y `rfc3339` pasa a ser `jevalan_events::rfc3339`.
- **`Ctx::new`:** `topo: Topology::new()`, `flows: BTreeMap::new()`.

- [ ] **Step 1: Tests nuevos/actualizados** (además de adaptar los existentes):
  - reducer: `request_then_backend_then_decision_moves_packets` (rutas `Client→Hub`, `Port→Backend`, `Backend→Port`, `Hub→Client` con `Outcome("allow")`); `passthrough_uses_its_port`; `three_failures_bring_a_backend_down_and_ok_brings_it_up`; `flow_loaded_adds_port_and_backends`; `flow_removed_drops_the_port`; `deny_outcome_cues_denied`.
  - store: `decision_takes_the_last_node_confidence`; `passthrough_is_not_a_decision`; `outcome_percentages`.
  - fake: `same_seed_same_events`; `decide_traces_end_in_decision_or_error` (100 trazas, `seq` consecutivo desde 1, último evento `DECISION_MADE` o `ERROR`, cada `NODE_START` va seguido de su `NODE_END` antes del siguiente `NODE_START`); `fake_events_round_trip_as_json`.
  - trace: `detail` para `NODE_END`, `DECISION_MADE`, `ERROR`.
  - snapshots del widget de topología y del dashboard, regenerados y revisados a ojo (puertos `agent-guard`, `model-route`, `passthrough`; chips `typesafe`, `ollama`).

- [ ] **Step 2: Implementa** los cambios. Compila con `cargo build` a menudo: al quitar v1 se rompe todo a la vez; ve módulo a módulo (events → topology → store → fake → widgets → screens → app).

- [ ] **Step 3: Ejecuta** `INSTA_UPDATE=always cargo test`, revisa cada `.snap` cambiado, y después `cargo test` limpio.

- [ ] **Step 4: Prueba manual:** `cargo run -p jevalan -- tui --fake --fx full` unos segundos; comprueba que se ven los dos flujos y `passthrough` como puertos, los dos chips, paquetes moviéndose y el feed con outcomes. Describe lo que ves en el informe.

- [ ] **Step 5: fmt + clippy + test** y commit:

```bash
git add -A crates schema
git commit -m "Trasladar la TUI al contrato v2 y nutrir su generador de flujos de verdad

Ciertamente, el contrato v1 se retira con todos los honores.

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 8: TUI — fuente en vivo por WebSocket — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-tui/src/live.rs`
- Modify: `src/crates/jevalan-tui/Cargo.toml` (`tungstenite`), `src/lib.rs`, `src/run.rs`, `src/screen.rs`, `src/app.rs`, `src/fake.rs`, `src/screens/dashboard.rs` (cabecera), `src/crates/jevalan/src/main.rs`, `src/crates/jevalan/tests/cli.rs`

**Interfaces:**
- Produces:
  - `screen::Feed { Event(Event), Status(SourceStatus) }`, `screen::SourceStatus { Connecting, Connected, Disconnected(String) }`, `Msg::Status(SourceStatus)`.
  - `run::run(rx: Receiver<Feed>, fx: FxMode, source: &'static str) -> io::Result<()>`.
  - `fake::spawn(rate, seed) -> Receiver<Feed>` (solo `Feed::Event`).
  - `live::spawn(url: String, token: Option<String>) -> Receiver<Feed>`.
  - `Ctx.source_status: Option<SourceStatus>` (`None` en fake).

**Comportamiento:**
- `live::spawn` lanza un hilo: bucle { envía `Status(Connecting)`; `tungstenite::connect` con una petición que lleva `Authorization: Bearer <token>` si hay token; si conecta → `Status(Connected)` y resetea el backoff; lee mensajes: `Text` → `serde_json::from_str::<Event>` → `Feed::Event` (los que no parsean se descartan y se cuentan en un contador del hilo; no rompen la conexión); `Close`/error → `Status(Disconnected(motivo))`; espera el backoff (0,5 s doblando hasta 10 s) }. Termina cuando `send` falla (la TUI cerró).
- Cabecera: `fake` como hoy; en vivo `live · conectado` / `live · conectando…` / `live · sin conexión: <motivo> (reintentando)`.
- La deduplicación del `Store` por `(trace_id, seq)` ya evita duplicados al reconectar; `App` solo aplica a `ctx.flows` y a la topología los eventos que el store acepta como nuevos.
- CLI: `jevalan tui [--url <ws>] [--token <t>]` con `--url` por defecto `ws://127.0.0.1:8080/events` y `--token` con `env = "JEVALAN_TOKEN"`; `--fake` sigue igual. Sin `--fake` → fuente en vivo (se elimina el mensaje «por ahora la única fuente es --fake»).

- [ ] **Step 1: Tests:**
  - `live.rs`: servidor de prueba con `std::net::TcpListener` en `127.0.0.1:0` + `tungstenite::accept_hdr` en un hilo, que comprueba la cabecera `Authorization` y envía dos eventos v2 y cierra. `receives_status_then_events` (orden: `Connecting`, `Connected`, `Event`, `Event`, `Disconnected`); `reconnects_after_a_drop` (tras `Disconnected` llega otro `Connecting`); `bad_json_is_skipped` (el servidor manda `"basura"` y luego un evento válido: llega solo el válido).
  - `app.rs`: `replayed_flow_loaded_is_ignored` — el mismo `FLOW_LOADED` dos veces deja `ctx.flows.len() == 1` y un solo puerto; `status_updates_the_header`.
  - `src/crates/jevalan/tests/cli.rs`: `tui --help` lista `--url` y `--token`.

- [ ] **Step 2: Implementa.** `tungstenite` sin TLS (solo `ws://` local); si hace falta, `default-features = false, features = ["handshake"]`.

- [ ] **Step 3: Prueba manual** con el daemon de la Tarea 6: terminal 1 `cargo run -p jevalan -- serve`; terminal 2 `cargo run -p jevalan -- tui`; terminal 3 un `curl` a `/v1/decide/agent-guard`. Comprueba que aparecen los puertos de los flujos, que el feed recibe la decisión (será `abstain` si Ollama no está) y que al parar el daemon la cabecera dice «sin conexión» y al relanzarlo reconecta. Describe el resultado.

- [ ] **Step 4: fmt + clippy + test** y commit:

```bash
git add crates Cargo.lock
git commit -m "Conectar la TUI al daemon en vivo, con reconexión paciente y bien educada

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 9: TUI — pantalla de flujo — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-tui/src/flow_activity.rs`, `src/widgets/flow_graph.rs`, `src/screens/flow.rs`
- Modify: `src/lib.rs`, `src/widgets/mod.rs`, `src/screens/mod.rs`, `src/screen.rs` (`Ctx.activity`), `src/app.rs`, `src/screens/dashboard.rs`, `src/theme.rs`

**Interfaces:**
- Consumes: `flow_layout::{columns, edges, FlowNodeId, Slot}` (Tarea 4), `Ctx.flows` (Tarea 7), `Next/PathStep` no hacen falta.
- Produces:
  - `flow_activity::FlowActivity` (puro): `on_event(&mut self, flows: &BTreeMap<String, Arc<Flow>>, e: &Event, now: Instant)`, `tick(now)`, `edge_count(flow, node, port) -> u64`, `last_answer(flow, node) -> Option<(&Value, f64)>`, `packets(flow) -> impl Iterator<Item = (&str /*nodo*/, &str /*puerto*/, f64 /*progreso*/)>` dado `now`. Con `NODE_END` incrementa el contador de `(flow, node, port)`, guarda la última respuesta y lanza un paquete por esa arista (vida `PACKET_TTL`). `FLOW_REMOVED` borra el estado del flujo.
  - `Ctx.activity: FlowActivity`, alimentado en `App` junto a store y topología.
  - `screens::flow::FlowScreen::new(flow: String)`.

**Comportamiento (sección 6.2 de la spec):**
- El dashboard, con foco en la topología y un `Port(flow)` seleccionado (no `passthrough`), con `enter` hace `Nav::Push(FlowScreen)`. Añade la pista de tecla al pie.
- `FlowScreen` dibuja con rataflow: cada `FlowNodeId::Node` es una caja de 3 filas `tipo · nombre` / `backend · modelo` / última respuesta y `conf`; cada `Output` una caja pequeña con el `outcome` coloreado con `theme::outcome`. Coordenadas: `x = col * (ancho_caja + hueco)`, `y = row * (alto_caja + hueco)`; si no cabe, rataflow permite pan y zoom (reutiliza el manejo de teclas de `TopologyView`: flechas/hjkl, `+ -`, `0`).
- Aristas: etiqueta con el puerto y el contador (`shell ×12`); paquetes `●` viajando por las aristas recorridas, con el color del `outcome` final si se conoce, o `ACCENT`.
- Si el flujo desaparece (`FLOW_REMOVED`) mientras se ve, la pantalla muestra «flujo no disponible» centrado y `esc` vuelve.
- Cabecera: nombre del flujo y `description`. Pie: teclas.

- [ ] **Step 1: Tests:**
  - `flow_activity`: `node_end_counts_the_edge_and_launches_a_packet`; `packets_expire_after_ttl`; `last_answer_is_kept`; `unknown_flow_is_ignored`; `flow_removed_clears_state`.
  - `screens/flow.rs`: snapshot `insta` de `agent-guard` con actividad (100×24) — revísalo a ojo: cinco cajas de nodo/salida visibles por columna, etiquetas de puerto legibles; `missing_flow_shows_a_notice`.
  - `dashboard`: `enter_on_a_flow_port_opens_its_screen` (la pila de `App` pasa a profundidad 2) y `enter_on_passthrough_does_nothing`.

- [ ] **Step 2: Implementa**, con `TopologyView` como modelo para la integración con rataflow (nodos no arrastrables ni conectables, asas ocultas).

- [ ] **Step 3: Prueba manual** con `--fake --fx full`: abre `agent-guard` y `model-route`, mira que los contadores suben y que los paquetes recorren las ramas. Describe el resultado.

- [ ] **Step 4: fmt + clippy + test** y commit:

```bash
git add crates
git commit -m "Mostrar cada flujo como el grafo que es, con sus ramas transitadas a la vista

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 10: Documentación y verificación final — Sonnet 5.5

**Files:**
- Modify: `docs/local-development.md` (reescritura), `config.example.yaml` (formato nuevo), `.env.example` si existe en el worktree (añadir `TYPESAFE_API_KEY=` y `JEVALAN_TOKEN=`)

- [ ] **Step 1: `docs/local-development.md`**, en inglés como el actual, con formato Markdown correcto (el actual tiene bloques de código rotos y una tabla aplastada en una línea: rehazlo entero):
  - Requisitos y la nota de Windows sobre `link.exe` y el PATH.
  - `jevalan serve`: config, `.env`, backends (Ollama local, TypeSafe con `TYPESAFE_API_KEY`), `config/flows/`.
  - Ejemplos `curl` de passthrough (`/ollama/v1/systemone`, `/typesafe/v1/systemone`) y de `decide` (`/v1/decide/agent-guard`), con `X-Jevalan-Client`.
  - Formato de un flujo (enlace a la spec) y recarga en caliente.
  - `jevalan tui` (en vivo) y `jevalan tui --fake`; tabla de teclas (globales, dashboard, pantalla de flujo, traza) en filas separadas.
- [ ] **Step 2: `config.example.yaml`** con el ejemplo de la sección 4.1 de la spec.
- [ ] **Step 3: Verificación final:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — copia el resumen de `test result` al informe. Repite la prueba de humo de la Tarea 6 y la manual de la Tarea 8.
- [ ] **Step 4: Commit:**

```bash
git add docs config.example.yaml .env.example
git commit -m "Documentar con esmero cómo servir, consultar y contemplar jevalan

Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```
