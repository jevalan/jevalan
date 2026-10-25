# Dashboard de terminal en Rust — Plan de implementación

> **Estado real (2026-10-10):** las 13 tareas están hechas y verificadas con la suite del workspace. Las casillas de
> este documento **nunca se marcaron** durante la ejecución (0 de 83), así que no las uses como estado: la evidencia
> está en el código — `src/crates/jevalan-tui/` (store, topología, pantallas, efectos) y sus snapshots — y en sus tests.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `jevalan tui --fake` muestra un dashboard de terminal en Rust con la topología animada (clientes → hooks → motores), métricas en vivo, feed de decisiones y la línea de tiempo de cada traza, alimentado por un generador de trazas ficticias.

**Architecture:** Workspace Cargo con tres crates: `jevalan-events` (contrato), `jevalan-tui` (librería: lógica pura + widgets + pantallas) y `jevalan` (binario). La TUI sigue el estilo Elm (`Msg` → `update` → `draw`) con pantallas en pila; recibe los eventos por un `mpsc::Receiver<Event>` sin saber quién los produce. Store, topología y generador son puros y reciben `now` como parámetro.

**Tech Stack:** Rust 1.89 (edition 2024), ratatui 0.30 (crossterm vía `ratatui::crossterm`), rataflow 0.1, tachyonfx 0.25, serde/serde_json, clap 4, insta (snapshots).

**Spec:** `docs/superpowers/specs/2026-10-07-rust-tui-dashboard-design.md` — léela antes de empezar cualquier tarea.

## Reparto por modelo

| Tarea | Modelo | Por qué |
|---|---|---|
| 1–5 | **Haiku 4.5** | Lógica pura; el código completo y los tests vienen en el plan |
| 6–13 | **Sonnet 5.5** | Integración con rataflow/tachyonfx y criterio visual; el plan da interfaces, tests y esqueleto |

## Antes de empezar

- El árbol de trabajo debe estar **limpio** (`git status` sin cambios) antes de ejecutar este plan.
- Trabaja en una rama nueva: `git switch -c rust-tui`.
- **Windows:** el `link.exe` de Git Bash tapa al linker de MSVC y `cargo build` falla con `link: extra operand`. Ejecuta cargo desde PowerShell, o en Git Bash con el PATH recortado:
  ```bash
  PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo test
  ```
  En el resto del plan, "`cargo …`" significa esa forma si estás en Git Bash.

## Global Constraints

- `rust-version = "1.89"`, `edition = "2024"`, `resolver = "3"`.
- Dependencias permitidas: `serde` 1 (derive), `serde_json` 1, `ratatui` 0.30, `rataflow` 0.1, `tachyonfx` 0.25, `clap` 4 (derive, env), `insta` 1 (solo dev). **Ninguna otra.** No añadas `crossterm` directo: usa `ratatui::crossterm`. No añadas `rand`: el generador usa su propio `Rng` (SplitMix64).
- `rustfmt.toml` en la raíz: `max_width = 120`, `use_small_heuristics = "Max"`.
- Cada tarea termina con los tres en verde: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- `topology/`, `store.rs`, la parte pura de `fake.rs` y `widgets/geometry.rs` **no importan** `ratatui`, `rataflow` ni `tachyonfx`. Nada puro llama a `Instant::now()`.
- Colores y estilos **solo** desde `theme.rs`.
- `src/sdk-ts/` queda fuera del alcance.
- Identificadores en inglés. Comentarios escasos, en español de registro fino. Mensajes de commit en español de registro fino y ceremonioso (estilo: «Incorporar el contrato de eventos con la debida pulcritud»), sin andalucismos, terminados con la línea `Co-Authored-By:` del modelo que hace el trabajo (p. ej. `Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>`).
- Snapshots `insta`: la primera vez ejecuta `INSTA_UPDATE=always cargo test`, **abre el `.snap` generado y comprueba a ojo que es lo esperado**, y commitéalo. Después, `cargo test` normal.

## Review Focus

- **El terminal encoge por debajo de 80×24 y vuelve a crecer** → aviso «terminal demasiado pequeño» y luego el dashboard normal, sin pánico. *Test en la Tarea 8 (`recovers_after_the_terminal_grows_back`).*
- **`enter` con el feed vacío, o con la selección más allá del final tras rotar decisiones** → no pasa nada, ni pánico ni pantalla vacía. *Test en la Tarea 10.*
- **Nombres de cliente muy largos (40+ caracteres)** → se recortan dentro de su caja; nada se dibuja fuera del área de la topología. *Test en la Tarea 9.*
- **Un paquete en vuelo hacia un cliente que acaba de irse (`ClientLeft`)** → el paquete se dibuja hacia `+N` o se omite; nunca pánico. *Test en la Tarea 9.*
- **La traza abierta se descarta del store (más de 500 trazas nuevas)** → la pantalla muestra «traza descartada» y `esc` vuelve. *Test en la Tarea 11.*

---

## Task 1: Workspace y contrato de eventos — Haiku 4.5

**Files:**
- Create: `Cargo.toml`, `rustfmt.toml`
- Create: `src/crates/jevalan-events/Cargo.toml`, `src/crates/jevalan-events/src/lib.rs`
- Create: `config/schema/fixtures/{request_received,hook_start,routed,confidence_score,hook_end,engine_request,engine_response,error,lagged}.json`
- Modify: `.gitignore` (añadir `/target`)

**Interfaces:**
- Consumes: `config/schema/fixtures/decision_made.json` (ya existe).
- Produces: `jevalan_events::{Event, EventKind, Verdict, SCHEMA_VERSION}` — los campos y variantes exactos están en el código de abajo; todas las tareas siguientes los usan.

No crees directorios vacíos dentro de `src/crates/`: el workspace usa `members = ["src/crates/*"]` y un directorio sin `Cargo.toml` rompe la compilación.

- [ ] **Step 1: Crear el workspace**

`Cargo.toml`:
```toml
[workspace]
resolver = "3"
members = ["src/crates/*"]

[workspace.package]
edition = "2024"
rust-version = "1.89"

[workspace.dependencies]
jevalan-events = { path = "src/crates/jevalan-events" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

`rustfmt.toml`:
```toml
max_width = 120
use_small_heuristics = "Max"
```

`src/crates/jevalan-events/Cargo.toml`:
```toml
[package]
name = "jevalan-events"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
serde.workspace = true
serde_json.workspace = true
```

Añade al final de `.gitignore`:
```
# Rust
/target
```

- [ ] **Step 2: Crear los fixtures**

Un archivo por tipo en `config/schema/fixtures/`, mismo formato que `decision_made.json`:

`config/schema/fixtures/request_received.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000001",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 1,
  "type": "REQUEST_RECEIVED",
  "source": "http",
  "payload": { "endpoint": "/v1/decide", "client": "crush" }
}
```

`config/schema/fixtures/hook_start.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000002",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 2,
  "type": "HOOK_START",
  "source": "pipeline",
  "payload": { "hook": "is-malicious", "input_digest": "9f86d081884c7d65" }
}
```

`config/schema/fixtures/routed.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000003",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 3,
  "type": "ROUTED",
  "source": "pipeline",
  "payload": { "target": "code-edit", "reason": "keyword" }
}
```

`config/schema/fixtures/confidence_score.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000004",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 4,
  "type": "CONFIDENCE_SCORE",
  "source": "pipeline",
  "payload": { "hook": "is-malicious", "score": 0.42 }
}
```

`config/schema/fixtures/hook_end.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000005",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 5,
  "type": "HOOK_END",
  "source": "pipeline",
  "payload": { "hook": "is-malicious", "verdict": "allow", "duration_ms": 12 }
}
```

`config/schema/fixtures/engine_request.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000006",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 6,
  "type": "ENGINE_REQUEST",
  "source": "pipeline",
  "payload": { "engine": "jev", "hook": "is-malicious" }
}
```

`config/schema/fixtures/engine_response.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000008",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 8,
  "type": "ENGINE_RESPONSE",
  "source": "pipeline",
  "payload": { "engine": "jev", "hook": "is-malicious", "ok": false, "duration_ms": 800 }
}
```

`config/schema/fixtures/error.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000009",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 9,
  "type": "ERROR",
  "source": "pipeline",
  "payload": { "stage": "is-malicious", "message": "jev: timeout" }
}
```

`config/schema/fixtures/lagged.json`:
```json
{
  "v": 1,
  "id": "01HZ0000000000000000000010",
  "ts": "2026-05-10T12:00:00Z",
  "trace_id": "01HZ1111111111111111111111",
  "seq": 10,
  "type": "LAGGED",
  "source": "hub",
  "payload": { "dropped": 3 }
}
```

- [ ] **Step 3: Escribir los tests que fallan**

`src/crates/jevalan-events/src/lib.rs` (de momento, solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    const FIXTURES: [&str; 10] = [
        "request_received",
        "hook_start",
        "routed",
        "confidence_score",
        "hook_end",
        "engine_request",
        "engine_response",
        "decision_made",
        "error",
        "lagged",
    ];

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/schema/fixtures").join(format!("{name}.json"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn every_fixture_round_trips() {
        for name in FIXTURES {
            let raw = fixture(name);
            let event: Event = serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: {e}"));
            let back = serde_json::to_value(&event).unwrap();
            let original: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(back, original, "{name}");
        }
    }

    #[test]
    fn decision_made_fixture_has_expected_fields() {
        let event: Event = serde_json::from_str(&fixture("decision_made")).unwrap();
        assert_eq!(event.seq, 7);
        assert_eq!(
            event.kind,
            EventKind::DecisionMade {
                verdict: Verdict::Allow,
                confidence: 0.85,
                stops_at: String::new(),
                route: Some("code-edit".into()),
            }
        );
    }

    #[test]
    fn decision_without_route_omits_the_field() {
        let event = Event {
            v: SCHEMA_VERSION,
            id: "a".into(),
            ts: "2026-05-10T12:00:00Z".into(),
            trace_id: "t".into(),
            seq: 1,
            source: "pipeline".into(),
            kind: EventKind::DecisionMade {
                verdict: Verdict::Deny,
                confidence: 0.9,
                stops_at: "is-malicious".into(),
                route: None,
            },
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["type"], "DECISION_MADE");
        assert_eq!(json["payload"]["verdict"], "deny");
        assert!(json["payload"].get("route").is_none());
    }

    #[test]
    fn unknown_type_fails_to_deserialize() {
        let raw = r#"{"v":1,"id":"a","ts":"x","trace_id":"t","seq":1,"type":"NOPE","source":"s","payload":{}}"#;
        assert!(serde_json::from_str::<Event>(raw).is_err());
    }

    #[test]
    fn malformed_payload_fails_to_deserialize() {
        let raw = r#"{"v":1,"id":"a","ts":"x","trace_id":"t","seq":1,"type":"LAGGED","source":"s","payload":{"dropped":"many"}}"#;
        assert!(serde_json::from_str::<Event>(raw).is_err());
    }
}
```

- [ ] **Step 4: Ejecutar para verlos fallar**

Run: `cargo test -p jevalan-events`
Expected: error de compilación (`cannot find type Event`).

- [ ] **Step 5: Implementar el contrato**

Añade **encima** del módulo de tests en `src/crates/jevalan-events/src/lib.rs`:
```rust
//! Contrato de eventos de jevalan (envelope v1), con el esquema publicado del daemon.

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Deny,
    Abstain,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventKind {
    RequestReceived {
        endpoint: String,
        client: String,
    },
    HookStart {
        hook: String,
        input_digest: String,
    },
    Routed {
        target: String,
        reason: String,
    },
    ConfidenceScore {
        hook: String,
        score: f64,
    },
    HookEnd {
        hook: String,
        verdict: Verdict,
        duration_ms: i64,
    },
    EngineRequest {
        engine: String,
        hook: String,
    },
    EngineResponse {
        engine: String,
        hook: String,
        ok: bool,
        duration_ms: i64,
    },
    DecisionMade {
        verdict: Verdict,
        confidence: f64,
        stops_at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        route: Option<String>,
    },
    Error {
        stage: String,
        message: String,
    },
    Lagged {
        dropped: i64,
    },
}
```

- [ ] **Step 6: Ejecutar para verlos pasar**

Run: `cargo test -p jevalan-events`
Expected: `5 passed`.

- [ ] **Step 7: Lint y formato**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`
Expected: sin salida de error.

- [ ] **Step 8: Commit**

```bash
git add Cargo.toml Cargo.lock rustfmt.toml .gitignore src/crates/jevalan-events config/schema/fixtures
git commit -m "Instaurar el espacio de trabajo en Rust y su contrato de eventos" -m "Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 2: Generador de trazas ficticias (parte pura) — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-tui/Cargo.toml`, `src/crates/jevalan-tui/src/lib.rs`, `src/crates/jevalan-tui/src/fake.rs`

**Interfaces:**
- Consumes: `jevalan_events::{Event, EventKind, Verdict, SCHEMA_VERSION}`.
- Produces (en `jevalan_tui::fake`):
  - `pub const HOOKS: [&str; 3]`, `pub const ENGINES: [&str; 2]`
  - `pub struct Rng` con `new(seed: u64)`, `next_u64()`, `unit() -> f64`, `range(lo, hi) -> u64`, `chance(p) -> bool`
  - `pub fn engine_for(hook: &str) -> &'static str`
  - `pub fn active_clients(elapsed: Duration) -> Vec<&'static str>`
  - `pub fn pick_client(rng: &mut Rng, elapsed: Duration) -> &'static str`
  - `pub fn down_engine(elapsed: Duration) -> Option<&'static str>`
  - `pub fn trace(rng: &mut Rng, trace_id: &str, client: &str, down: Option<&str>) -> Vec<(Duration, Event)>`

- [ ] **Step 1: Crear la crate**

`src/crates/jevalan-tui/Cargo.toml`:
```toml
[package]
name = "jevalan-tui"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
jevalan-events.workspace = true
```

`src/crates/jevalan-tui/src/lib.rs`:
```rust
pub mod fake;
```

- [ ] **Step 2: Escribir los tests que fallan**

`src/crates/jevalan-tui/src/fake.rs` (de momento, solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(tr: &[(Duration, Event)]) -> Vec<&EventKind> {
        tr.iter().map(|(_, e)| &e.kind).collect()
    }

    #[test]
    fn same_seed_same_trace() {
        let a = trace(&mut Rng::new(42), "t1", "crush", None);
        let b = trace(&mut Rng::new(42), "t1", "crush", None);
        assert_eq!(a, b);
    }

    #[test]
    fn traces_are_well_formed() {
        for seed in 0..500 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            assert!(matches!(k[0], EventKind::RequestReceived { .. }), "seed {seed}");
            assert!(matches!(k[k.len() - 1], EventKind::DecisionMade { .. }), "seed {seed}");
            for (i, (_, e)) in tr.iter().enumerate() {
                assert_eq!(e.seq, i as u64 + 1, "seed {seed}");
                assert_eq!(e.trace_id, "t");
            }
            assert!(tr.windows(2).all(|w| w[0].0 <= w[1].0), "seed {seed}: offsets");
        }
    }

    #[test]
    fn deny_stops_the_pipeline() {
        let mut denies = 0;
        for seed in 0..1000 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            if let EventKind::DecisionMade { verdict: Verdict::Deny, stops_at, .. } = k[k.len() - 1] {
                denies += 1;
                assert_eq!(stops_at, "is-malicious");
                let starts = k.iter().filter(|e| matches!(e, EventKind::HookStart { .. })).count();
                assert_eq!(starts, 1, "seed {seed}");
            }
        }
        assert!((50..=150).contains(&denies), "denies = {denies}");
    }

    #[test]
    fn failed_engine_call_yields_error_and_abstain() {
        let mut failures = 0;
        for seed in 0..1000 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            for (i, e) in k.iter().enumerate() {
                if let EventKind::EngineResponse { ok: false, hook, .. } = e {
                    failures += 1;
                    assert!(matches!(k[i + 1], EventKind::Error { stage, .. } if stage == hook));
                    let end = k[i..].iter().find_map(|e| match e {
                        EventKind::HookEnd { hook: h, verdict, .. } if h == hook => Some(*verdict),
                        _ => None,
                    });
                    assert!(matches!(end, Some(Verdict::Abstain | Verdict::Deny)), "seed {seed}");
                }
            }
        }
        assert!(failures > 0);
    }

    #[test]
    fn down_engine_always_fails() {
        for seed in 0..200 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", Some("laya"));
            for (_, e) in &tr {
                if let EventKind::EngineResponse { engine, ok, .. } = &e.kind
                    && engine == "laya"
                {
                    assert!(!ok, "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn client_rhythm_shows_silence_and_crowds() {
        let active: Vec<Vec<&str>> = (0..600u64).map(|s| active_clients(Duration::from_secs(s))).collect();
        assert!(active.iter().all(|a| a.contains(&"crush")));
        assert!(active.iter().any(|a| a.len() > 5), "nunca hay más de 5 activos");
        for name in ["cli", "ci-bot", "script-a", "script-b", "notebook", "cron"] {
            let mut run = 0;
            let mut longest = 0;
            for a in &active {
                run = if a.contains(&name) { 0 } else { run + 1 };
                longest = longest.max(run);
            }
            assert!(longest > 30, "{name} nunca calla más de 30 s");
        }
    }

    #[test]
    fn pick_client_only_returns_active_clients() {
        let mut rng = Rng::new(7);
        for s in 0..300 {
            let at = Duration::from_secs(s);
            assert!(active_clients(at).contains(&pick_client(&mut rng, at)));
        }
    }

    #[test]
    fn engines_go_down_on_schedule() {
        assert_eq!(down_engine(Duration::from_secs(95)), Some("jev"));
        assert_eq!(down_engine(Duration::from_secs(44)), Some("laya"));
        assert_eq!(down_engine(Duration::from_secs(10)), None);
    }
}
```

- [ ] **Step 3: Ejecutar para verlos fallar**

Run: `cargo test -p jevalan-tui`
Expected: error de compilación (`cannot find function trace`).

- [ ] **Step 4: Implementar**

Añade **encima** del módulo de tests:
```rust
//! Generador de trazas ficticias: una parte pura y determinista, y otra con hilo.

use jevalan_events::{Event, EventKind, SCHEMA_VERSION, Verdict};
use std::time::Duration;

pub const HOOKS: [&str; 3] = ["is-malicious", "jev-skill-router", "jev-belay"];
pub const ENGINES: [&str; 2] = ["jev", "laya"];

/// (cliente, peso, segundos activo, segundos callado); callado 0 = siempre activo.
const RHYTHM: [(&str, u64, u64, u64); 8] = [
    ("crush", 6, 1, 0),
    ("vscode", 5, 1, 0),
    ("cli", 3, 40, 40),
    ("ci-bot", 2, 25, 50),
    ("script-a", 2, 20, 45),
    ("script-b", 2, 30, 35),
    ("notebook", 1, 35, 60),
    ("cron", 1, 15, 45),
];

const ROUTES: [&str; 4] = ["code-edit", "search", "shell", "explain"];

/// SplitMix64: determinista y sin dependencias.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniforme en [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Entero uniforme en [lo, hi].
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next_u64() % (hi - lo + 1)
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

pub fn engine_for(hook: &str) -> &'static str {
    if hook == "is-malicious" { "jev" } else { "laya" }
}

/// Clientes activos en el segundo `elapsed` según su ritmo.
pub fn active_clients(elapsed: Duration) -> Vec<&'static str> {
    let s = elapsed.as_secs();
    RHYTHM
        .iter()
        .enumerate()
        .filter(|(i, (_, _, on, off))| *off == 0 || (s + *i as u64 * 7) % (on + off) < *on)
        .map(|(_, (name, ..))| *name)
        .collect()
}

/// Elige un cliente activo, ponderado por su peso.
pub fn pick_client(rng: &mut Rng, elapsed: Duration) -> &'static str {
    let active = active_clients(elapsed);
    let weight = |n: &str| RHYTHM.iter().find(|r| r.0 == n).map_or(1, |r| r.1);
    let total: u64 = active.iter().map(|n| weight(n)).sum();
    let mut roll = rng.range(0, total - 1);
    for name in &active {
        let w = weight(name);
        if roll < w {
            return name;
        }
        roll -= w;
    }
    active[0]
}

/// Motor caído en `elapsed`: jev de 90 a 100 s de cada 180 s; laya de 40 a 48 s de cada 150 s.
pub fn down_engine(elapsed: Duration) -> Option<&'static str> {
    let s = elapsed.as_secs();
    if (90..100).contains(&(s % 180)) {
        Some("jev")
    } else if (40..48).contains(&(s % 150)) {
        Some("laya")
    } else {
        None
    }
}

/// Genera una traza completa; cada evento va con su desfase desde el inicio de la traza.
pub fn trace(rng: &mut Rng, trace_id: &str, client: &str, down: Option<&str>) -> Vec<(Duration, Event)> {
    let mut out = Vec::new();
    let mut seq = 0u64;
    let mut push = |t: u64, kind: EventKind| {
        seq += 1;
        out.push((
            Duration::from_millis(t),
            Event {
                v: SCHEMA_VERSION,
                id: format!("{trace_id}-{seq}"),
                ts: String::new(),
                trace_id: trace_id.to_string(),
                seq,
                source: "fake".into(),
                kind,
            },
        ));
    };

    let mut t = 0u64;
    push(t, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() });
    let deny = rng.chance(0.10);
    let mut final_verdict = Verdict::Allow;
    let mut confidence = 0.0;
    let mut route = None;
    let mut stops_at = String::new();

    for (i, hook) in HOOKS.iter().enumerate() {
        t += rng.range(1, 5);
        let started = t;
        push(t, EventKind::HookStart { hook: (*hook).into(), input_digest: format!("{:016x}", rng.next_u64()) });

        let mut verdict = Verdict::Allow;
        if rng.chance(0.5) {
            let engine = engine_for(hook);
            t += 1;
            push(t, EventKind::EngineRequest { engine: engine.into(), hook: (*hook).into() });
            let ok = down != Some(engine) && !rng.chance(0.05);
            let dur = if ok { rng.range(50, 700) } else { 800 };
            t += dur;
            push(
                t,
                EventKind::EngineResponse { engine: engine.into(), hook: (*hook).into(), ok, duration_ms: dur as i64 },
            );
            if !ok {
                push(t, EventKind::Error { stage: (*hook).into(), message: format!("{engine}: timeout") });
                verdict = Verdict::Abstain;
            }
        }

        let score = if i == 0 && deny { 0.9 + rng.unit() * 0.09 } else { 0.6 + rng.unit() * 0.39 };
        push(t, EventKind::ConfidenceScore { hook: (*hook).into(), score });
        if i == 0 && deny {
            verdict = Verdict::Deny;
        }
        if *hook == "jev-skill-router" {
            let target = ROUTES[rng.range(0, ROUTES.len() as u64 - 1) as usize];
            route = Some(target.to_string());
            push(t, EventKind::Routed { target: target.into(), reason: "keyword".into() });
        }
        t += rng.range(1, 5);
        push(t, EventKind::HookEnd { hook: (*hook).into(), verdict, duration_ms: (t - started) as i64 });

        confidence = score;
        if verdict == Verdict::Deny {
            final_verdict = Verdict::Deny;
            stops_at = (*hook).into();
            break;
        }
        if i == HOOKS.len() - 1 && verdict == Verdict::Abstain {
            final_verdict = Verdict::Abstain;
        }
    }

    t += 1;
    push(t, EventKind::DecisionMade { verdict: final_verdict, confidence, stops_at, route });
    out
}
```

- [ ] **Step 5: Ejecutar para verlos pasar**

Run: `cargo test -p jevalan-tui`
Expected: `8 passed`.

- [ ] **Step 6: Lint y formato**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`

- [ ] **Step 7: Commit**

```bash
git add Cargo.lock src/crates/jevalan-tui
git commit -m "Dotar a la TUI de un generador de trazas ficticias, determinista y bien educado" -m "Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 3: Store de trazas y métricas — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-tui/src/store.rs`
- Modify: `src/crates/jevalan-tui/src/lib.rs`

**Interfaces:**
- Consumes: `jevalan_events::{Event, EventKind, Verdict}`.
- Produces (en `jevalan_tui::store`):
  - `MAX_TRACES = 500`, `MAX_DECISIONS = 200`, `RATE_WINDOW = 60 s`
  - `struct TraceRecord { trace_id, client: Option<String>, events: Vec<(Instant, Event)> }`
  - `struct Decision { trace_id, ts, at: Instant, verdict, client, hook, confidence }`
  - `struct EngineStats { calls, failures, last_ms: Option<i64> }` + `avg_ms() -> Option<f64>`
  - `struct ClientStats { requests, last_seen: Instant }`
  - `struct VerdictCounts { allow, deny, abstain }` + `total()`, `pct(Verdict) -> u64`
  - `Store::new()`, `ingest(e, now) -> bool`, `note_dropped()`, `dropped()`, `lagged()`, `errors()`, `trace(id) -> Option<&TraceRecord>`, `trace_count()`, `decisions()` (de la más nueva a la más antigua), `verdicts()`, `hook(name) -> Option<VerdictCounts>`, `engine(name) -> Option<&EngineStats>`, `client(name) -> Option<&ClientStats>`, `rate(now) -> f64` (media de los últimos 5 s), `sparkline(now) -> Vec<u64>` (60 valores, de antiguo a reciente)

- [ ] **Step 1: Registrar el módulo**

`src/crates/jevalan-tui/src/lib.rs`:
```rust
pub mod fake;
pub mod store;
```

- [ ] **Step 2: Escribir los tests que fallan**

`src/crates/jevalan-tui/src/store.rs` (solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_events::SCHEMA_VERSION;

    fn ev(trace: &str, seq: u64, kind: EventKind) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: format!("{trace}-{seq}"),
            ts: "2026-10-07T12:00:00Z".into(),
            trace_id: trace.into(),
            seq,
            source: "test".into(),
            kind,
        }
    }

    fn req(trace: &str, client: &str) -> Event {
        ev(trace, 1, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() })
    }

    fn hook_end(trace: &str, seq: u64, hook: &str, verdict: Verdict) -> Event {
        ev(trace, seq, EventKind::HookEnd { hook: hook.into(), verdict, duration_ms: 3 })
    }

    fn decision(trace: &str, seq: u64, verdict: Verdict, stops_at: &str) -> Event {
        ev(trace, seq, EventKind::DecisionMade { verdict, confidence: 0.8, stops_at: stops_at.into(), route: None })
    }

    #[test]
    fn ingest_orders_by_seq_and_ignores_duplicates() {
        let mut s = Store::new();
        let now = Instant::now();
        assert!(s.ingest(hook_end("t", 3, "is-malicious", Verdict::Allow), now));
        assert!(s.ingest(req("t", "crush"), now));
        assert!(!s.ingest(req("t", "crush"), now));
        let seqs: Vec<u64> = s.trace("t").unwrap().events.iter().map(|(_, e)| e.seq).collect();
        assert_eq!(seqs, vec![1, 3]);
        assert_eq!(s.trace("t").unwrap().client.as_deref(), Some("crush"));
        assert_eq!(s.client("crush").unwrap().requests, 1);
    }

    #[test]
    fn decisions_record_client_and_deciding_hook() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(req("a", "crush"), now);
        s.ingest(hook_end("a", 2, "jev-belay", Verdict::Allow), now);
        s.ingest(decision("a", 3, Verdict::Allow, ""), now);
        s.ingest(req("b", "vscode"), now);
        s.ingest(decision("b", 2, Verdict::Deny, "is-malicious"), now);
        let d: Vec<&Decision> = s.decisions().collect();
        assert_eq!(d[0].trace_id, "b");
        assert_eq!(d[0].hook, "is-malicious");
        assert_eq!(d[0].client, "vscode");
        assert_eq!(d[1].hook, "jev-belay");
        assert_eq!(s.verdicts(), VerdictCounts { allow: 1, deny: 1, abstain: 0 });
        assert_eq!(s.verdicts().pct(Verdict::Deny), 50);
        assert_eq!(s.hook("jev-belay"), Some(VerdictCounts { allow: 1, deny: 0, abstain: 0 }));
    }

    #[test]
    fn decision_without_hooks_or_request_uses_placeholders() {
        let mut s = Store::new();
        s.ingest(decision("x", 1, Verdict::Abstain, ""), Instant::now());
        let d = s.decisions().next().unwrap();
        assert_eq!((d.client.as_str(), d.hook.as_str()), ("?", "-"));
    }

    #[test]
    fn engine_stats_track_calls_failures_and_latency() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(ev("t", 1, EventKind::EngineRequest { engine: "jev".into(), hook: "h".into() }), now);
        s.ingest(
            ev(
                "t",
                2,
                EventKind::EngineResponse { engine: "jev".into(), hook: "h".into(), ok: true, duration_ms: 100 },
            ),
            now,
        );
        s.ingest(ev("t", 3, EventKind::EngineRequest { engine: "jev".into(), hook: "h".into() }), now);
        s.ingest(
            ev(
                "t",
                4,
                EventKind::EngineResponse { engine: "jev".into(), hook: "h".into(), ok: false, duration_ms: 800 },
            ),
            now,
        );
        let e = s.engine("jev").unwrap();
        assert_eq!((e.calls, e.failures, e.last_ms), (2, 1, Some(800)));
        assert_eq!(e.avg_ms(), Some(450.0));
        assert!(s.engine("laya").is_none());
    }

    #[test]
    fn errors_lagged_and_dropped_are_counted() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(ev("t", 1, EventKind::Error { stage: "h".into(), message: "m".into() }), now);
        s.ingest(ev("t", 2, EventKind::Lagged { dropped: 3 }), now);
        s.note_dropped();
        assert_eq!((s.errors(), s.lagged(), s.dropped()), (1, 3, 1));
    }

    #[test]
    fn rate_and_sparkline_use_a_sliding_window() {
        let mut s = Store::new();
        let t0 = Instant::now();
        s.ingest(req("old", "crush"), t0);
        let later = t0 + Duration::from_secs(61);
        for i in 0..10 {
            s.ingest(req(&format!("n{i}"), "crush"), later);
        }
        assert_eq!(s.rate(later), 2.0);
        let spark = s.sparkline(later);
        assert_eq!(spark.len(), 60);
        assert_eq!(spark[59], 10);
        assert_eq!(spark.iter().sum::<u64>(), 10, "la petición de hace 61 s queda fuera");
    }

    #[test]
    fn oldest_trace_is_evicted_beyond_the_cap() {
        let mut s = Store::new();
        let now = Instant::now();
        for i in 0..=MAX_TRACES {
            s.ingest(req(&format!("t{i}"), "crush"), now);
        }
        assert_eq!(s.trace_count(), MAX_TRACES);
        assert!(s.trace("t0").is_none());
        assert!(s.trace(&format!("t{MAX_TRACES}")).is_some());
    }

    #[test]
    fn decisions_are_capped() {
        let mut s = Store::new();
        let now = Instant::now();
        for i in 0..MAX_DECISIONS + 5 {
            s.ingest(decision(&format!("t{i}"), 1, Verdict::Allow, ""), now);
        }
        assert_eq!(s.decisions().count(), MAX_DECISIONS);
        assert_eq!(s.decisions().next().unwrap().trace_id, format!("t{}", MAX_DECISIONS + 4));
    }
}
```

- [ ] **Step 3: Ejecutar para verlos fallar**

Run: `cargo test -p jevalan-tui store`
Expected: error de compilación (`cannot find type Store`).

- [ ] **Step 4: Implementar**

Añade **encima** del módulo de tests:
```rust
//! Estado derivado de los eventos: trazas completas y métricas. Lógica pura.

use jevalan_events::{Event, EventKind, Verdict};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

pub const MAX_TRACES: usize = 500;
pub const MAX_DECISIONS: usize = 200;
pub const RATE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct TraceRecord {
    pub trace_id: String,
    pub client: Option<String>,
    /// Eventos ordenados por `seq`, con el instante de llegada.
    pub events: Vec<(Instant, Event)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub trace_id: String,
    pub ts: String,
    pub at: Instant,
    pub verdict: Verdict,
    pub client: String,
    pub hook: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineStats {
    pub calls: u64,
    pub failures: u64,
    pub last_ms: Option<i64>,
    total_ms: i64,
    responses: u64,
}

impl EngineStats {
    pub fn avg_ms(&self) -> Option<f64> {
        (self.responses > 0).then(|| self.total_ms as f64 / self.responses as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientStats {
    pub requests: u64,
    pub last_seen: Instant,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VerdictCounts {
    pub allow: u64,
    pub deny: u64,
    pub abstain: u64,
}

impl VerdictCounts {
    fn add(&mut self, v: Verdict) {
        match v {
            Verdict::Allow => self.allow += 1,
            Verdict::Deny => self.deny += 1,
            Verdict::Abstain => self.abstain += 1,
        }
    }

    pub fn total(&self) -> u64 {
        self.allow + self.deny + self.abstain
    }

    /// Porcentaje entero (0-100) de un veredicto; 0 si no hay datos.
    pub fn pct(&self, v: Verdict) -> u64 {
        let n = match v {
            Verdict::Allow => self.allow,
            Verdict::Deny => self.deny,
            Verdict::Abstain => self.abstain,
        };
        if self.total() == 0 { 0 } else { (n * 100 + self.total() / 2) / self.total() }
    }
}

#[derive(Debug, Default)]
pub struct Store {
    traces: HashMap<String, TraceRecord>,
    order: VecDeque<String>,
    decisions: VecDeque<Decision>,
    requests: VecDeque<Instant>,
    verdicts: VerdictCounts,
    hooks: BTreeMap<String, VerdictCounts>,
    engines: BTreeMap<String, EngineStats>,
    clients: BTreeMap<String, ClientStats>,
    errors: u64,
    lagged: i64,
    dropped: u64,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Guarda el evento en su traza. Devuelve `false` si (`trace_id`, `seq`) ya se había visto.
    pub fn ingest(&mut self, e: Event, now: Instant) -> bool {
        if !self.traces.contains_key(&e.trace_id) {
            if self.order.len() == MAX_TRACES
                && let Some(old) = self.order.pop_front()
            {
                self.traces.remove(&old);
            }
            self.order.push_back(e.trace_id.clone());
            self.traces.insert(
                e.trace_id.clone(),
                TraceRecord { trace_id: e.trace_id.clone(), client: None, events: Vec::new() },
            );
        }
        let trace = self.traces.get_mut(&e.trace_id).expect("traza recién insertada");
        let pos = match trace.events.binary_search_by_key(&e.seq, |(_, ev)| ev.seq) {
            Ok(_) => return false,
            Err(pos) => pos,
        };

        match &e.kind {
            EventKind::RequestReceived { client, .. } => {
                trace.client = Some(client.clone());
                self.requests.push_back(now);
                let stats = self.clients.entry(client.clone()).or_insert(ClientStats { requests: 0, last_seen: now });
                stats.requests += 1;
                stats.last_seen = now;
            }
            EventKind::HookEnd { hook, verdict, .. } => {
                self.hooks.entry(hook.clone()).or_default().add(*verdict);
            }
            EventKind::EngineRequest { engine, .. } => {
                self.engines.entry(engine.clone()).or_default().calls += 1;
            }
            EventKind::EngineResponse { engine, ok, duration_ms, .. } => {
                let stats = self.engines.entry(engine.clone()).or_default();
                if !ok {
                    stats.failures += 1;
                }
                stats.last_ms = Some(*duration_ms);
                stats.total_ms += duration_ms;
                stats.responses += 1;
            }
            EventKind::DecisionMade { verdict, confidence, stops_at, .. } => {
                self.verdicts.add(*verdict);
                let hook = if stops_at.is_empty() {
                    trace
                        .events
                        .iter()
                        .rev()
                        .find_map(|(_, ev)| match &ev.kind {
                            EventKind::HookEnd { hook, .. } => Some(hook.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "-".into())
                } else {
                    stops_at.clone()
                };
                if self.decisions.len() == MAX_DECISIONS {
                    self.decisions.pop_back();
                }
                self.decisions.push_front(Decision {
                    trace_id: e.trace_id.clone(),
                    ts: e.ts.clone(),
                    at: now,
                    verdict: *verdict,
                    client: trace.client.clone().unwrap_or_else(|| "?".into()),
                    hook,
                    confidence: *confidence,
                });
            }
            EventKind::Error { .. } => self.errors += 1,
            EventKind::Lagged { dropped } => self.lagged += dropped,
            EventKind::HookStart { .. } | EventKind::Routed { .. } | EventKind::ConfidenceScore { .. } => {}
        }

        trace.events.insert(pos, (now, e));
        while self.requests.front().is_some_and(|t| now.duration_since(*t) > RATE_WINDOW) {
            self.requests.pop_front();
        }
        true
    }

    /// Cuenta un evento que no se pudo deserializar.
    pub fn note_dropped(&mut self) {
        self.dropped += 1;
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn lagged(&self) -> i64 {
        self.lagged
    }

    pub fn errors(&self) -> u64 {
        self.errors
    }

    pub fn trace(&self, trace_id: &str) -> Option<&TraceRecord> {
        self.traces.get(trace_id)
    }

    pub fn trace_count(&self) -> usize {
        self.traces.len()
    }

    /// Decisiones recientes, de la más nueva a la más antigua.
    pub fn decisions(&self) -> impl Iterator<Item = &Decision> {
        self.decisions.iter()
    }

    pub fn verdicts(&self) -> VerdictCounts {
        self.verdicts
    }

    pub fn hook(&self, name: &str) -> Option<VerdictCounts> {
        self.hooks.get(name).copied()
    }

    pub fn engine(&self, name: &str) -> Option<&EngineStats> {
        self.engines.get(name)
    }

    pub fn client(&self, name: &str) -> Option<&ClientStats> {
        self.clients.get(name)
    }

    /// Peticiones por segundo, media de los últimos 5 s.
    pub fn rate(&self, now: Instant) -> f64 {
        let n = self.requests.iter().filter(|t| now.duration_since(**t) < Duration::from_secs(5)).count();
        n as f64 / 5.0
    }

    /// Peticiones por segundo de los últimos 60 s, de la más antigua a la más reciente.
    pub fn sparkline(&self, now: Instant) -> Vec<u64> {
        let mut buckets = vec![0u64; 60];
        for t in &self.requests {
            let ago = now.duration_since(*t).as_secs() as usize;
            if ago < 60 {
                buckets[59 - ago] += 1;
            }
        }
        buckets
    }
}
```

- [ ] **Step 5: Ejecutar para verlos pasar**

Run: `cargo test -p jevalan-tui store`
Expected: `8 passed`.

- [ ] **Step 6: Lint y formato**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`

- [ ] **Step 7: Commit**

```bash
git add src/crates/jevalan-tui
git commit -m "Custodiar trazas y métricas en un almacén de lógica impecable" -m "Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 4: Topología — modelo y reducer — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-tui/src/topology/mod.rs`, `src/crates/jevalan-tui/src/topology/model.rs`, `src/crates/jevalan-tui/src/topology/reducer.rs`
- Modify: `src/crates/jevalan-tui/src/lib.rs`
- Modify: `docs/superpowers/specs/2026-10-07-rust-tui-dashboard-design.md` (§6.2, ver Step 7)

**Interfaces:**
- Consumes: `jevalan_events::{Event, EventKind, Verdict}`.
- Produces (en `jevalan_tui::topology`):
  - Constantes `PACKET_TTL` (600 ms), `CLIENT_IDLE` (10 s), `CLIENT_GONE` (30 s), `MAX_VISIBLE_CLIENTS` (5)
  - `enum NodeId { Client(String), Overflow, Hub, Hook(String), Engine(String) }`
  - `enum PacketStatus { Ok, Failed, Denied, Abstain }`, `struct Packet { trace_id, from: NodeId, to: NodeId, started: Instant, status }`
  - `enum ClientState { Active, Idle }`, `enum EngineState { Up, Down }`
  - `enum Cue { ClientJoined(String), ClientLeft(String), Denied(String), EngineDown(String), Error(String) }`
  - `fn progress(&Packet, now) -> f64`
  - `Topology::new(hooks: &[&str], engines: &[&str])`, `reduce(&mut self, &Event, now) -> Vec<Cue>`, `tick(&mut self, now) -> Vec<Cue>`, `hooks()`, `visible_clients()`, `overflow()`, `client_state(name, now)`, `engines()`, `engine_edges()`, `packets()`, `has_live_packets()`, `display(&NodeId) -> NodeId`

- [ ] **Step 1: Registrar el módulo**

`src/crates/jevalan-tui/src/lib.rs`:
```rust
pub mod fake;
pub mod store;
pub mod topology;
```

`src/crates/jevalan-tui/src/topology/mod.rs` (el `layout` llega en la Tarea 5):
```rust
//! Topología animada: modelo, reducer y layout. Lógica pura, sin ratatui.

mod model;
mod reducer;

pub use model::{
    CLIENT_GONE, CLIENT_IDLE, ClientState, Cue, EngineState, MAX_VISIBLE_CLIENTS, NodeId, PACKET_TTL, Packet,
    PacketStatus, Topology, progress,
};
```

- [ ] **Step 2: Escribir el modelo**

El modelo son tipos y accesores sin lógica de eventos; sus tests están en el reducer. `src/crates/jevalan-tui/src/topology/model.rs`:
```rust
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

pub const PACKET_TTL: Duration = Duration::from_millis(600);
pub const CLIENT_IDLE: Duration = Duration::from_secs(10);
pub const CLIENT_GONE: Duration = Duration::from_secs(30);
pub const MAX_VISIBLE_CLIENTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeId {
    Client(String),
    Overflow,
    Hub,
    Hook(String),
    Engine(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketStatus {
    Ok,
    Failed,
    Denied,
    Abstain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub trace_id: String,
    pub from: NodeId,
    pub to: NodeId,
    pub started: Instant,
    pub status: PacketStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientState {
    Active,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Up,
    Down,
}

/// Algo digno de mención para la capa de efectos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    ClientJoined(String),
    ClientLeft(String),
    Denied(String),
    EngineDown(String),
    Error(String),
}

/// Progreso de un paquete en [0, 1]; se calcula, no se almacena.
pub fn progress(p: &Packet, now: Instant) -> f64 {
    (now.saturating_duration_since(p.started).as_secs_f64() / PACKET_TTL.as_secs_f64()).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    pub(super) hooks: Vec<String>,
    /// Cliente → última actividad.
    pub(super) clients: BTreeMap<String, Instant>,
    pub(super) visible: Vec<String>,
    pub(super) engines: BTreeMap<String, EngineState>,
    /// Pares (hook, motor) vistos en algún ENGINE_REQUEST.
    pub(super) engine_edges: BTreeSet<(String, String)>,
    /// trace_id → cliente, para devolver la decisión a quien preguntó.
    // ponytail: solo se limpia con DECISION_MADE; una traza sin decisión deja su entrada (acotar si llega el daemon real)
    pub(super) trace_clients: HashMap<String, String>,
    pub(super) packets: Vec<Packet>,
}

impl Topology {
    pub fn new(hooks: &[&str], engines: &[&str]) -> Self {
        Self {
            hooks: hooks.iter().map(|h| h.to_string()).collect(),
            clients: BTreeMap::new(),
            visible: Vec::new(),
            engines: engines.iter().map(|e| (e.to_string(), EngineState::Up)).collect(),
            engine_edges: BTreeSet::new(),
            trace_clients: HashMap::new(),
            packets: Vec::new(),
        }
    }

    pub fn hooks(&self) -> &[String] {
        &self.hooks
    }

    /// Clientes visibles, de la actividad más reciente a la más antigua.
    pub fn visible_clients(&self) -> &[String] {
        &self.visible
    }

    /// Clientes presentes que no caben (el nodo `+N`).
    pub fn overflow(&self) -> usize {
        self.clients.len() - self.visible.len()
    }

    pub fn client_state(&self, name: &str, now: Instant) -> Option<ClientState> {
        self.clients.get(name).map(|last| {
            if now.saturating_duration_since(*last) >= CLIENT_IDLE { ClientState::Idle } else { ClientState::Active }
        })
    }

    pub fn engines(&self) -> impl Iterator<Item = (&str, EngineState)> {
        self.engines.iter().map(|(n, s)| (n.as_str(), *s))
    }

    pub fn engine_edges(&self) -> impl Iterator<Item = (&str, &str)> {
        self.engine_edges.iter().map(|(h, e)| (h.as_str(), e.as_str()))
    }

    pub fn packets(&self) -> &[Packet] {
        &self.packets
    }

    pub fn has_live_packets(&self) -> bool {
        !self.packets.is_empty()
    }

    /// Nodo donde se dibuja `id`: un cliente que no cabe se dibuja en `Overflow`.
    pub fn display(&self, id: &NodeId) -> NodeId {
        match id {
            NodeId::Client(name) if !self.visible.contains(name) => NodeId::Overflow,
            other => other.clone(),
        }
    }

    pub(super) fn refresh_visible(&mut self) {
        let mut all: Vec<(&String, &Instant)> = self.clients.iter().collect();
        all.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        self.visible = all.into_iter().take(MAX_VISIBLE_CLIENTS).map(|(n, _)| n.clone()).collect();
    }
}
```

- [ ] **Step 3: Escribir los tests del reducer que fallan**

`src/crates/jevalan-tui/src/topology/reducer.rs` (solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::{CLIENT_IDLE, ClientState, MAX_VISIBLE_CLIENTS, PACKET_TTL};
    use jevalan_events::SCHEMA_VERSION;
    use std::time::Duration;

    const HOOKS: [&str; 3] = ["is-malicious", "jev-skill-router", "jev-belay"];

    fn topo() -> Topology {
        Topology::new(&HOOKS, &["jev", "laya"])
    }

    fn ev(trace: &str, kind: EventKind) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: "x".into(),
            ts: String::new(),
            trace_id: trace.into(),
            seq: 1,
            source: "test".into(),
            kind,
        }
    }

    fn req(trace: &str, client: &str) -> Event {
        ev(trace, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() })
    }

    fn last(t: &Topology) -> &Packet {
        t.packets().last().expect("hay paquete")
    }

    #[test]
    fn request_spawns_client_and_inbound_packet() {
        let mut t = topo();
        let now = Instant::now();
        let cues = t.reduce(&req("a", "crush"), now);
        assert_eq!(cues, vec![Cue::ClientJoined("crush".into())]);
        assert_eq!(t.visible_clients(), ["crush"]);
        assert_eq!((last(&t).from.clone(), last(&t).to.clone()), (NodeId::Client("crush".into()), NodeId::Hub));
        assert!(t.reduce(&req("b", "crush"), now).is_empty(), "un cliente conocido no vuelve a entrar");
    }

    #[test]
    fn hook_end_moves_to_next_hook_or_flags_deny() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Allow, duration_ms: 1 }),
            now,
        );
        assert_eq!(last(&t).to, NodeId::Hook("jev-skill-router".into()));
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "jev-skill-router".into(), verdict: Verdict::Abstain, duration_ms: 1 }),
            now,
        );
        assert_eq!(last(&t).status, PacketStatus::Abstain);
        let before = t.packets().len();
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "jev-belay".into(), verdict: Verdict::Allow, duration_ms: 1 }),
            now,
        );
        assert_eq!(t.packets().len(), before, "el último hook no tiene siguiente");
        let cues = t.reduce(
            &ev("b", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 1 }),
            now,
        );
        assert_eq!(cues, vec![Cue::Denied("is-malicious".into())]);
        assert_eq!(t.packets().len(), before, "deny no lanza paquete");
    }

    #[test]
    fn engine_round_trip_creates_edge_and_tracks_state() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&ev("a", EventKind::EngineRequest { engine: "laya".into(), hook: "jev-belay".into() }), now);
        assert_eq!(t.engine_edges().collect::<Vec<_>>(), vec![("jev-belay", "laya")]);
        assert_eq!(last(&t).to, NodeId::Engine("laya".into()));
        let fail =
            EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: false, duration_ms: 800 };
        assert_eq!(t.reduce(&ev("a", fail.clone()), now), vec![Cue::EngineDown("laya".into())]);
        assert_eq!(last(&t).status, PacketStatus::Failed);
        assert_eq!(last(&t).to, NodeId::Hook("jev-belay".into()));
        assert!(t.reduce(&ev("b", fail), now).is_empty(), "ya estaba caído");
        let ok =
            EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: true, duration_ms: 90 };
        t.reduce(&ev("c", ok), now);
        assert!(t.engines().any(|(n, s)| n == "laya" && s == EngineState::Up));
    }

    #[test]
    fn decision_returns_to_the_asking_client() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "vscode"), now);
        let d = EventKind::DecisionMade {
            verdict: Verdict::Deny,
            confidence: 0.9,
            stops_at: "is-malicious".into(),
            route: None,
        };
        t.reduce(&ev("a", d.clone()), now);
        assert_eq!((last(&t).from.clone(), last(&t).to.clone()), (NodeId::Hub, NodeId::Client("vscode".into())));
        assert_eq!(last(&t).status, PacketStatus::Denied);
        let before = t.packets().len();
        t.reduce(&ev("unknown", d), now);
        assert_eq!(t.packets().len(), before, "sin cliente conocido no hay paquete de vuelta");
    }

    #[test]
    fn error_is_cued() {
        let mut t = topo();
        let cues =
            t.reduce(&ev("a", EventKind::Error { stage: "jev-belay".into(), message: "m".into() }), Instant::now());
        assert_eq!(cues, vec![Cue::Error("jev-belay".into())]);
    }

    #[test]
    fn packets_expire_after_ttl() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "crush"), now);
        assert!((progress(last(&t), now + PACKET_TTL / 2) - 0.5).abs() < 1e-9);
        t.tick(now + PACKET_TTL / 2);
        assert!(t.has_live_packets());
        t.tick(now + PACKET_TTL);
        assert!(!t.has_live_packets());
    }

    #[test]
    fn idle_clients_grey_out_then_leave() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "cron"), now);
        assert_eq!(t.client_state("cron", now), Some(ClientState::Active));
        assert_eq!(t.client_state("cron", now + CLIENT_IDLE), Some(ClientState::Idle));
        assert!(t.tick(now + CLIENT_IDLE).is_empty());
        assert_eq!(t.tick(now + CLIENT_GONE), vec![Cue::ClientLeft("cron".into())]);
        assert!(t.visible_clients().is_empty());
        assert_eq!(t.client_state("cron", now + CLIENT_GONE), None);
    }

    #[test]
    fn only_five_most_recent_clients_are_visible() {
        let mut t = topo();
        let t0 = Instant::now();
        for i in 0..7u64 {
            t.reduce(&req(&format!("t{i}"), &format!("c{i}")), t0 + Duration::from_millis(i));
        }
        assert_eq!(t.visible_clients().len(), MAX_VISIBLE_CLIENTS);
        assert_eq!(t.overflow(), 2);
        assert_eq!(t.visible_clients()[0], "c6");
        assert_eq!(t.display(&NodeId::Client("c0".into())), NodeId::Overflow);
        assert_eq!(t.display(&NodeId::Client("c6".into())), NodeId::Client("c6".into()));
        assert_eq!(t.display(&NodeId::Hub), NodeId::Hub);
    }

    #[test]
    fn same_inputs_same_model() {
        let t0 = Instant::now();
        let events = vec![
            req("a", "crush"),
            ev("a", EventKind::EngineRequest { engine: "jev".into(), hook: "is-malicious".into() }),
            ev(
                "a",
                EventKind::EngineResponse {
                    engine: "jev".into(),
                    hook: "is-malicious".into(),
                    ok: false,
                    duration_ms: 800,
                },
            ),
            ev("a", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 1 }),
            ev(
                "a",
                EventKind::DecisionMade {
                    verdict: Verdict::Deny,
                    confidence: 0.9,
                    stops_at: "is-malicious".into(),
                    route: None,
                },
            ),
        ];
        let run = || {
            let mut t = topo();
            let mut cues = Vec::new();
            for (i, e) in events.iter().enumerate() {
                let now = t0 + Duration::from_millis(100 * i as u64);
                cues.extend(t.reduce(e, now));
                cues.extend(t.tick(now));
            }
            (t, cues)
        };
        assert_eq!(run(), run());
    }
}
```

- [ ] **Step 4: Ejecutar para verlos fallar**

Run: `cargo test -p jevalan-tui topology`
Expected: error de compilación (`no method named reduce`).

- [ ] **Step 5: Implementar el reducer**

Añade **encima** del módulo de tests:
```rust
use super::model::{CLIENT_GONE, Cue, EngineState, NodeId, Packet, PacketStatus, Topology, progress};
use jevalan_events::{Event, EventKind, Verdict};
use std::time::Instant;

impl Topology {
    /// Aplica un evento nuevo. Misma secuencia de (evento, now) → mismo modelo y mismos `Cue`.
    pub fn reduce(&mut self, e: &Event, now: Instant) -> Vec<Cue> {
        let mut cues = Vec::new();
        match &e.kind {
            EventKind::RequestReceived { client, .. } => {
                if self.clients.insert(client.clone(), now).is_none() {
                    cues.push(Cue::ClientJoined(client.clone()));
                }
                self.refresh_visible();
                self.trace_clients.insert(e.trace_id.clone(), client.clone());
                self.send(e, NodeId::Client(client.clone()), NodeId::Hub, PacketStatus::Ok, now);
            }
            EventKind::HookEnd { hook, verdict: Verdict::Deny, .. } => cues.push(Cue::Denied(hook.clone())),
            EventKind::HookEnd { hook, verdict, .. } => {
                let next = self.hooks.iter().position(|h| h == hook).and_then(|i| self.hooks.get(i + 1)).cloned();
                if let Some(next) = next {
                    let status = if *verdict == Verdict::Abstain { PacketStatus::Abstain } else { PacketStatus::Ok };
                    self.send(e, NodeId::Hook(hook.clone()), NodeId::Hook(next), status, now);
                }
            }
            EventKind::EngineRequest { engine, hook } => {
                self.engine_edges.insert((hook.clone(), engine.clone()));
                self.send(e, NodeId::Hook(hook.clone()), NodeId::Engine(engine.clone()), PacketStatus::Ok, now);
            }
            EventKind::EngineResponse { engine, hook, ok, .. } => {
                let status = if *ok { PacketStatus::Ok } else { PacketStatus::Failed };
                self.send(e, NodeId::Engine(engine.clone()), NodeId::Hook(hook.clone()), status, now);
                let new_state = if *ok { EngineState::Up } else { EngineState::Down };
                let old = self.engines.insert(engine.clone(), new_state);
                if new_state == EngineState::Down && old != Some(EngineState::Down) {
                    cues.push(Cue::EngineDown(engine.clone()));
                }
            }
            EventKind::DecisionMade { verdict, .. } => {
                if let Some(client) = self.trace_clients.remove(&e.trace_id) {
                    let status = match verdict {
                        Verdict::Allow => PacketStatus::Ok,
                        Verdict::Deny => PacketStatus::Denied,
                        Verdict::Abstain => PacketStatus::Abstain,
                    };
                    self.send(e, NodeId::Hub, NodeId::Client(client), status, now);
                }
            }
            EventKind::Error { stage, .. } => cues.push(Cue::Error(stage.clone())),
            EventKind::HookStart { .. }
            | EventKind::Routed { .. }
            | EventKind::ConfidenceScore { .. }
            | EventKind::Lagged { .. } => {}
        }
        cues
    }

    /// Caduca paquetes y despide a los clientes que llevan `CLIENT_GONE` sin hacer nada.
    pub fn tick(&mut self, now: Instant) -> Vec<Cue> {
        self.packets.retain(|p| progress(p, now) < 1.0);
        let gone: Vec<String> = self
            .clients
            .iter()
            .filter(|(_, last)| now.saturating_duration_since(**last) >= CLIENT_GONE)
            .map(|(n, _)| n.clone())
            .collect();
        for name in &gone {
            self.clients.remove(name);
        }
        if !gone.is_empty() {
            self.refresh_visible();
        }
        gone.into_iter().map(Cue::ClientLeft).collect()
    }

    fn send(&mut self, e: &Event, from: NodeId, to: NodeId, status: PacketStatus, now: Instant) {
        self.packets.push(Packet { trace_id: e.trace_id.clone(), from, to, started: now, status });
    }
}
```

- [ ] **Step 6: Ejecutar para verlos pasar**

Run: `cargo test -p jevalan-tui topology`
Expected: `9 passed`.

- [ ] **Step 7: Alinear la spec con la implementación**

En la tabla de §6.2 de la spec, sustituye estas tres filas para reflejar lo implementado (los paquetes de cliente entran y salen por el hub; un `deny` no lanza paquete, solo el `Cue`):

| Evento | Efecto en el modelo | `Cue` |
|---|---|---|
| `REQUEST_RECEIVED` | crea o reactiva el cliente; paquete cliente → hub | `ClientJoined{name}` si es nuevo |
| `HOOK_END` con `deny` | sin paquete (el veredicto vuelve con `DECISION_MADE`) | `Denied{hook}` |
| `DECISION_MADE` | paquete hub → cliente, con estado según el veredicto | — |

- [ ] **Step 8: Lint y formato**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`

- [ ] **Step 9: Commit**

```bash
git add src/crates/jevalan-tui docs/superpowers/specs/2026-10-07-rust-tui-dashboard-design.md
git commit -m "Modelar la topología y su reducer con exquisita pureza" -m "Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 5: Topología — layout — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-tui/src/topology/layout.rs`
- Modify: `src/crates/jevalan-tui/src/topology/mod.rs`

**Interfaces:**
- Consumes: `Topology` (`visible_clients()`, `overflow()`, `hooks()`, `engines()`), `NodeId`.
- Produces: `pub struct Placed { x: u16, y: u16, w: u16, h: u16 }` (celdas relativas al área) y `pub fn layout(t: &Topology, width: u16, height: u16) -> Vec<(NodeId, Placed)>`. Orden de salida: clientes visibles, `Overflow` (si hay), `Hub`, hooks en orden, motores en orden alfabético.

- [ ] **Step 1: Registrar el submódulo**

`src/crates/jevalan-tui/src/topology/mod.rs` queda así:
```rust
//! Topología animada: modelo, reducer y layout. Lógica pura, sin ratatui.

mod layout;
mod model;
mod reducer;

pub use layout::{Placed, layout};
pub use model::{
    CLIENT_GONE, CLIENT_IDLE, ClientState, Cue, EngineState, MAX_VISIBLE_CLIENTS, NodeId, PACKET_TTL, Packet,
    PacketStatus, Topology, progress,
};
```

- [ ] **Step 2: Escribir los tests que fallan**

`src/crates/jevalan-tui/src/topology/layout.rs` (solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_events::{Event, EventKind, SCHEMA_VERSION};
    use std::time::{Duration, Instant};

    fn topo_with_clients(n: usize) -> Topology {
        let mut t = Topology::new(&["is-malicious", "jev-skill-router", "jev-belay"], &["jev", "laya"]);
        let t0 = Instant::now();
        for i in 0..n {
            let e = Event {
                v: SCHEMA_VERSION,
                id: "x".into(),
                ts: String::new(),
                trace_id: format!("t{i}"),
                seq: 1,
                source: "test".into(),
                kind: EventKind::RequestReceived { endpoint: "/".into(), client: format!("client-{i}") },
            };
            t.reduce(&e, t0 + Duration::from_millis(i as u64));
        }
        t
    }

    fn get(placed: &[(NodeId, Placed)], id: &NodeId) -> Placed {
        placed.iter().find(|(n, _)| n == id).map(|(_, p)| *p).expect("nodo colocado")
    }

    fn overlaps(a: Placed, b: Placed) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn everything_fits_inside_the_area() {
        for clients in 0..=8 {
            let t = topo_with_clients(clients);
            for (w, h) in [(60, 10), (80, 13), (120, 30), (200, 60)] {
                let placed = layout(&t, w, h);
                for (id, p) in &placed {
                    assert!(p.x + p.w <= w && p.y + p.h <= h, "{id:?} {p:?} fuera de {w}x{h} con {clients} clientes");
                }
            }
        }
    }

    #[test]
    fn places_every_node_once() {
        let t = topo_with_clients(7);
        let placed = layout(&t, 120, 30);
        let ids: Vec<&NodeId> = placed.iter().map(|(n, _)| n).collect();
        assert_eq!(ids.iter().filter(|n| matches!(n, NodeId::Client(_))).count(), 5);
        assert!(ids.contains(&&NodeId::Overflow));
        assert!(ids.contains(&&NodeId::Hub));
        assert_eq!(ids.iter().filter(|n| matches!(n, NodeId::Hook(_))).count(), 3);
        assert_eq!(ids.iter().filter(|n| matches!(n, NodeId::Engine(_))).count(), 2);
    }

    #[test]
    fn hooks_sit_inside_the_hub_and_nothing_else_overlaps() {
        let t = topo_with_clients(8);
        for (w, h) in [(80, 13), (120, 30)] {
            let placed = layout(&t, w, h);
            let hub = get(&placed, &NodeId::Hub);
            for (id, p) in &placed {
                match id {
                    NodeId::Hook(_) => {
                        assert!(p.x > hub.x && p.x + p.w < hub.x + hub.w && p.y > hub.y && p.y + p.h < hub.y + hub.h)
                    }
                    NodeId::Hub => {}
                    _ => assert!(!overlaps(*p, hub), "{id:?} pisa el hub en {w}x{h}"),
                }
            }
            let others: Vec<Placed> =
                placed.iter().filter(|(n, _)| !matches!(n, NodeId::Hub)).map(|(_, p)| *p).collect();
            for (i, a) in others.iter().enumerate() {
                for b in &others[i + 1..] {
                    assert!(!overlaps(*a, *b), "{a:?} y {b:?} se solapan en {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn tiny_areas_do_not_panic() {
        let t = topo_with_clients(8);
        for (w, h) in [(0, 0), (1, 1), (10, 3)] {
            let _ = layout(&t, w, h);
        }
    }

    #[test]
    fn layout_is_stable_when_nothing_changes() {
        let t = topo_with_clients(3);
        assert_eq!(layout(&t, 100, 20), layout(&t, 100, 20));
    }
}
```

- [ ] **Step 3: Ejecutar para verlos fallar**

Run: `cargo test -p jevalan-tui layout`
Expected: error de compilación (`cannot find function layout`).

- [ ] **Step 4: Implementar**

Añade **encima** del módulo de tests:
```rust
use super::model::{NodeId, Topology};

/// Caja de un nodo en celdas, relativa al área de la topología.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

const CLIENT_W: u16 = 14;
const ENGINE_W: u16 = 14;
const HOOK_MAX_W: u16 = 20;
const HUB_X: u16 = CLIENT_W + 4;
const HUB_H: u16 = 5;
const ENGINE_GAP: u16 = 2;
const BOX_H: u16 = 3;

/// Posiciones fijas: clientes en columna a la izquierda, hub con los hooks en fila,
/// motores debajo del hub. Pensado para áreas de al menos 60×10; más pequeñas no
/// entran en pánico, pero pueden solapar.
pub fn layout(t: &Topology, width: u16, height: u16) -> Vec<(NodeId, Placed)> {
    let mut out = Vec::new();

    let mut slots: Vec<NodeId> = t.visible_clients().iter().map(|c| NodeId::Client(c.clone())).collect();
    if t.overflow() > 0 {
        slots.push(NodeId::Overflow);
    }
    let n = slots.len() as u16;
    if n > 0 {
        let h = if n * BOX_H <= height { BOX_H } else { 1 };
        let gap = height.saturating_sub(n * h) / (n + 1);
        for (i, id) in slots.into_iter().enumerate() {
            let y = gap + i as u16 * (h + gap);
            out.push((id, Placed { x: 0, y, w: CLIENT_W.min(width), h }));
        }
    }

    let hub_w = width.saturating_sub(HUB_X + 1);
    let hub_y = height.saturating_sub(HUB_H + ENGINE_GAP + BOX_H) / 2;
    out.push((NodeId::Hub, Placed { x: HUB_X, y: hub_y, w: hub_w, h: HUB_H }));

    let hooks = t.hooks();
    let k = hooks.len() as u16;
    if k > 0 {
        let inner = hub_w.saturating_sub(2);
        let hook_w = (inner.saturating_sub(2 * (k - 1)) / k).min(HOOK_MAX_W);
        let used = k * hook_w + 2 * (k - 1);
        let start = HUB_X + 1 + inner.saturating_sub(used) / 2;
        for (i, hook) in hooks.iter().enumerate() {
            let x = start + i as u16 * (hook_w + 2);
            out.push((NodeId::Hook(hook.clone()), Placed { x, y: hub_y + 1, w: hook_w, h: BOX_H }));
        }
    }

    let engines: Vec<&str> = t.engines().map(|(name, _)| name).collect();
    let m = engines.len() as u16;
    let engine_y = hub_y + HUB_H + ENGINE_GAP;
    for (i, name) in engines.into_iter().enumerate() {
        let center = HUB_X + hub_w * (i as u16 + 1) / (m + 1);
        let x = center.saturating_sub(ENGINE_W / 2);
        out.push((NodeId::Engine(name.to_string()), Placed { x, y: engine_y, w: ENGINE_W, h: BOX_H }));
    }

    out
}
```

- [ ] **Step 5: Ejecutar para verlos pasar**

Run: `cargo test -p jevalan-tui`
Expected: todos en verde (`30 passed` en la crate).

- [ ] **Step 6: Lint y formato**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings`

- [ ] **Step 7: Commit**

```bash
git add src/crates/jevalan-tui
git commit -m "Disponer los nodos de la topología con orden y compostura" -m "Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
```

---

## Task 6: Prueba de rataflow y geometría de paquetes — Sonnet 5.5

Prueba rápida: su resultado es **una decisión escrita en la spec**, no código de producto. Lo único que se queda es `widgets/geometry.rs`, que sirve con rataflow y con el plan B.

**Files:**
- Create: `src/crates/jevalan-tui/src/widgets/mod.rs`, `src/crates/jevalan-tui/src/widgets/geometry.rs`
- Create (temporal, se borra en el Step 6): `src/crates/jevalan-tui/examples/rataflow_spike.rs`, `src/crates/jevalan-tui/tests/rataflow_spike.rs`
- Modify: `src/crates/jevalan-tui/Cargo.toml`, `src/crates/jevalan-tui/src/lib.rs`, spec §11

**Interfaces:**
- Produces: `jevalan_tui::widgets::geometry::point_along(points: &[(f64, f64)], t: f64) -> Option<(f64, f64)>` y la decisión **rataflow** o **plan B** anotada en la spec §11, que manda en la Tarea 9.

- [ ] **Step 1: Geometría de paquetes (TDD)**

`src/crates/jevalan-tui/src/lib.rs` añade `pub mod widgets;`. `src/crates/jevalan-tui/src/widgets/mod.rs`:
```rust
pub mod geometry;
```

Tests primero en `src/crates/jevalan-tui/src/widgets/geometry.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_by_arc_length() {
        assert_eq!(point_along(&[(0.0, 0.0), (10.0, 0.0)], 0.5), Some((5.0, 0.0)));
        assert_eq!(point_along(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 0.75), Some((10.0, 5.0)));
        assert_eq!(point_along(&[(0.0, 0.0), (10.0, 0.0)], 2.0), Some((10.0, 0.0)));
        assert_eq!(point_along(&[(0.0, 0.0), (10.0, 0.0)], -1.0), Some((0.0, 0.0)));
    }

    #[test]
    fn degenerate_paths() {
        assert_eq!(point_along(&[], 0.5), None);
        assert_eq!(point_along(&[(3.0, 4.0)], 0.5), Some((3.0, 4.0)));
        assert_eq!(point_along(&[(3.0, 4.0), (3.0, 4.0)], 0.5), Some((3.0, 4.0)));
    }
}
```

Run: `cargo test -p jevalan-tui geometry` → FAIL (`cannot find function point_along`). Después, encima de los tests:
```rust
//! Geometría pura para dibujar paquetes sobre aristas.

/// Punto a la fracción `t` (0..=1) de la longitud de una polilínea; `None` si no hay puntos.
pub fn point_along(points: &[(f64, f64)], t: f64) -> Option<(f64, f64)> {
    let first = *points.first()?;
    let len = |a: (f64, f64), b: (f64, f64)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let total: f64 = points.windows(2).map(|w| len(w[0], w[1])).sum();
    if total == 0.0 {
        return Some(first);
    }
    let mut left = t.clamp(0.0, 1.0) * total;
    for w in points.windows(2) {
        let l = len(w[0], w[1]);
        if l > 0.0 && left <= l {
            let k = left / l;
            return Some((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k));
        }
        left -= l;
    }
    points.last().copied()
}
```

Run: `cargo test -p jevalan-tui geometry` → `2 passed`.

- [ ] **Step 2: Añadir rataflow y leer su API**

Añade `rataflow = "0.1"` y `ratatui = "0.30"` a `[dependencies]` de `src/crates/jevalan-tui/Cargo.toml`. Los ejemplos **no** vienen en el paquete de crates.io: léelos en GitHub (`https://github.com/furkankly/rataflow/tree/main/examples`: `basic.rs`, `custom_nodes.rs`, `custom_edges.rs`, `custom_layout.rs`). Del código fuente de la 0.1.0 ya sabemos esto:
- `Node::new(id, position, dimensions, content)` y `.with_parent("hub")` (posición relativa al padre).
- `Edge::new(id, source, target)`; `Flow::with_graph(nodes, edges)?`; `flow.add_node(node)?`; `flow.remove_node(id)`; `flow.set_node_positions(iter)`; `flow.edge_content_mut(id) -> Option<&mut E>`; `flow.nodes_content_mut()`.
- Vista: `pan(dx, dy)`, `zoom_in()`, `zoom_out()`, `request_fit_view()`, `select_next_node()`, `select_prev_node()`, `selected_nodes()`; entrada: `handle_key_event`, `handle_mouse_event`.
- `trait EdgeContent: Debug + Default { fn compute_path(&self, ctx: &EdgePathContext) -> Path; fn render(&self, ctx: &EdgeRenderContext, buf: &mut Buffer); }`. En `render`: `ctx.path.points` (puntos públicos, coordenadas de mundo), `ctx.render_path(&EdgeStyle::default(), None, buf)`, `ctx.world_to_terminal(pos) -> (i32, i32)`, `ctx.is_in_bounds(x, y)`.
- `trait NodeContent: Debug { fn render(&self, ctx: &NodeRenderContext, buf: &mut Buffer); }`; `ctx.area`, `ctx.selected`.

- [ ] **Step 3: Escribir el ejemplo de prueba**

`src/crates/jevalan-tui/examples/rataflow_spike.rs`, un programa que:
1. Crea un nodo `hub` con tres hijos (`is-malicious`, `jev-skill-router`, `jev-belay`) usando `.with_parent("hub")`, dos clientes a la izquierda y `jev`/`laya` debajo.
2. Define `#[derive(Debug, Default)] struct PacketEdge { packets: Vec<(f64, ratatui::style::Color)> }` cuyo `render` llama a `ctx.render_path(...)` y luego, para cada paquete, usa `point_along` sobre `ctx.path.points` (convertidos a `(f64, f64)`), `ctx.world_to_terminal` e `is_in_bounds`, y escribe `●` con su color en esa celda del `buf`.
3. Cada 16 ms avanza el progreso de un paquete en una arista cliente→hub con `edge_content_mut`.
4. `a` añade un cliente (nodo + arista) y `d` quita el último (`remove_node`); flechas = `pan`, `+`/`-` = zoom, `0` = `request_fit_view`, `n` = `select_next_node`, `q` = salir.
5. Dibuja el `Flow` en el 70 % izquierdo del terminal y un `Paragraph` con el nodo seleccionado en el 30 % derecho.

Ejecútalo: `cargo run -p jevalan-tui --example rataflow_spike`.

- [ ] **Step 4: Comprobar con TestBackend**

`src/crates/jevalan-tui/tests/rataflow_spike.rs`: construye el mismo grafo con un paquete a mitad de una arista, dibújalo en un `TestBackend` de 80×20 dentro de un sub-`Rect` y comprueba que el texto del buffer contiene `●`, `is-malicious` y `laya`. Run: `cargo test -p jevalan-tui --test rataflow_spike`.

- [ ] **Step 5: Anotar la decisión en la spec**

Sustituye en §11 la línea «Resultado de la prueba de rataflow: *(se completa en la primera tarea del plan)*» por el resultado real, criterio por criterio (§7.5: 1 contenedor padre/hijo, 2 paquete en `EdgeContent`, 3 añadir/quitar en caliente, 4 pan/zoom/ajustar/selección, 5 sub-`Rect`, 6 `TestBackend`), cada uno con «sí» o «no» y una frase. Termina con la decisión: **rataflow** si pasan 1, 2 y 3; **plan B** si falla alguno de esos tres.

- [ ] **Step 6: Limpiar y commitear**

Borra `examples/rataflow_spike.rs` y `tests/rataflow_spike.rs`. Si la decisión es **plan B**, quita también `rataflow` de `Cargo.toml`.

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add Cargo.lock src/crates/jevalan-tui docs/superpowers/specs/2026-10-07-rust-tui-dashboard-design.md
git commit -m "Dejar constancia del veredicto sobre rataflow y de la geometría de los paquetes" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 7: Tema, modo de efectos, contrato de pantalla y App — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-tui/src/theme.rs`, `src/crates/jevalan-tui/src/fx.rs`, `src/crates/jevalan-tui/src/screen.rs`, `src/crates/jevalan-tui/src/app.rs`
- Modify: `src/crates/jevalan-tui/src/lib.rs`, `src/crates/jevalan-tui/Cargo.toml` (si la Tarea 6 quitó `ratatui`, vuelve a ponerlo: `ratatui = "0.30"`)

**Interfaces:**
- Consumes: `Store`, `Topology`, `Cue`, `PacketStatus`, `fake::{HOOKS, ENGINES}`.
- Produces:
  - `theme`: constantes `ALLOW, DENY, ABSTAIN, FAILED, IDLE, ACCENT, TEXT` y `verdict(Verdict)`, `packet(PacketStatus)`, `text()`, `dim()`, `accent()`, `title()`, `error()` → `Style`.
  - `fx::FxMode { Off, Events (por defecto), Full }` con `next()`, `as_str()`, `Display`, `FromStr` (error: `"fx desconocido: … (usa off, events o full)"`).
  - `screen::Msg { Key, Mouse, Resize, Tick(Instant), Event(Event) }`, `screen::Nav { Push(Box<dyn Screen>), Pop }`, `screen::KeyHint { key, desc }`, `screen::Ctx { store, topo, fx, now, paused, source, source_closed, cues }` + `Ctx::new(fx, now)`, `trait Screen { update(&mut self, &mut Ctx, &Msg) -> Option<Nav>; draw(&mut self, &Ctx, &mut Frame, Rect); keys(&self) -> &'static [KeyHint]; animating(&self) -> bool (por defecto false) }`.
  - `app::App`: `new(root, fx, now)`, `update(Msg)`, `draw(&mut Frame)`, `needs_redraw()`, `mark_source_closed()`, `depth()`, `queued()`, campos públicos `ctx`, `help`, `quit`; constantes `MIN_WIDTH = 80`, `MIN_HEIGHT = 24`, `MAX_PAUSED = 10_000`, `GLOBAL_KEYS`.
  - Regla de los `Cue`: se acumulan en `ctx.cues`; en cada `Msg::Tick` la pantalla de arriba los ve en su `update` y, al terminar, se vacían.

- [ ] **Step 1: Registrar módulos**

`src/crates/jevalan-tui/src/lib.rs` (mantén `widgets`):
```rust
pub mod app;
pub mod fake;
pub mod fx;
pub mod screen;
pub mod store;
pub mod theme;
pub mod topology;
pub mod widgets;
```

- [ ] **Step 2: Tema**

`src/crates/jevalan-tui/src/theme.rs`:
```rust
//! Paleta y estilos: la única fuente de colores de la TUI.

use crate::topology::PacketStatus;
use jevalan_events::Verdict;
use ratatui::style::{Color, Modifier, Style};

pub const ALLOW: Color = Color::Green;
pub const DENY: Color = Color::Red;
pub const ABSTAIN: Color = Color::Yellow;
pub const FAILED: Color = Color::LightRed;
pub const IDLE: Color = Color::DarkGray;
pub const ACCENT: Color = Color::Cyan;
pub const TEXT: Color = Color::Gray;

pub fn verdict(v: Verdict) -> Style {
    Style::new().fg(match v {
        Verdict::Allow => ALLOW,
        Verdict::Deny => DENY,
        Verdict::Abstain => ABSTAIN,
    })
}

pub fn packet(s: PacketStatus) -> Style {
    Style::new().fg(match s {
        PacketStatus::Ok => ALLOW,
        PacketStatus::Failed => FAILED,
        PacketStatus::Denied => DENY,
        PacketStatus::Abstain => ABSTAIN,
    })
}

pub fn text() -> Style {
    Style::new().fg(TEXT)
}

pub fn dim() -> Style {
    Style::new().fg(IDLE)
}

pub fn accent() -> Style {
    Style::new().fg(ACCENT)
}

pub fn title() -> Style {
    accent().add_modifier(Modifier::BOLD)
}

pub fn error() -> Style {
    Style::new().fg(FAILED).add_modifier(Modifier::BOLD)
}
```

- [ ] **Step 3: Modo de efectos (TDD)**

Tests primero en `src/crates/jevalan-tui/src/fx.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_and_parses() {
        assert_eq!(FxMode::default(), FxMode::Events);
        assert_eq!(FxMode::Off.next().next().next(), FxMode::Off);
        for m in [FxMode::Off, FxMode::Events, FxMode::Full] {
            assert_eq!(m.as_str().parse::<FxMode>(), Ok(m));
        }
        assert!("loud".parse::<FxMode>().is_err());
    }
}
```
Run: `cargo test -p jevalan-tui fx` → FAIL. Luego, encima:
```rust
//! Modo de efectos visuales.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FxMode {
    Off,
    #[default]
    Events,
    Full,
}

impl FxMode {
    pub fn next(self) -> Self {
        match self {
            FxMode::Off => FxMode::Events,
            FxMode::Events => FxMode::Full,
            FxMode::Full => FxMode::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FxMode::Off => "off",
            FxMode::Events => "events",
            FxMode::Full => "full",
        }
    }
}

impl fmt::Display for FxMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FxMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "off" => Ok(FxMode::Off),
            "events" => Ok(FxMode::Events),
            "full" => Ok(FxMode::Full),
            other => Err(format!("fx desconocido: {other} (usa off, events o full)")),
        }
    }
}
```
Run: `cargo test -p jevalan-tui fx` → `1 passed`.

- [ ] **Step 4: Contrato de pantalla**

`src/crates/jevalan-tui/src/screen.rs`:
```rust
//! Contrato de pantalla y contexto compartido.

use crate::fake;
use crate::fx::FxMode;
use crate::store::Store;
use crate::topology::{Cue, Topology};
use jevalan_events::Event;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use std::time::Instant;

#[derive(Debug, Clone)]
pub enum Msg {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Tick(Instant),
    Event(Event),
}

pub enum Nav {
    Push(Box<dyn Screen>),
    Pop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyHint {
    pub key: &'static str,
    pub desc: &'static str,
}

/// Estado compartido por todas las pantallas.
pub struct Ctx {
    pub store: Store,
    pub topo: Topology,
    pub fx: FxMode,
    pub now: Instant,
    pub paused: bool,
    pub source: &'static str,
    pub source_closed: bool,
    /// Cues del último tick; caducan al terminar el tick.
    pub cues: Vec<Cue>,
}

impl Ctx {
    pub fn new(fx: FxMode, now: Instant) -> Self {
        Self {
            store: Store::new(),
            // ponytail: hooks y motores fijos del generador; el daemon real los dará por config
            topo: Topology::new(&fake::HOOKS, &fake::ENGINES),
            fx,
            now,
            paused: false,
            source: "fake",
            source_closed: false,
            cues: Vec::new(),
        }
    }
}

pub trait Screen {
    fn update(&mut self, ctx: &mut Ctx, msg: &Msg) -> Option<Nav>;
    fn draw(&mut self, ctx: &Ctx, f: &mut Frame, area: Rect);
    fn keys(&self) -> &'static [KeyHint];

    /// `true` mientras la pantalla tenga una animación propia en curso (efectos).
    fn animating(&self) -> bool {
        false
    }
}
```

- [ ] **Step 5: Tests de la App que fallan**

`src/crates/jevalan-tui/src/app.rs` (solo el módulo de tests):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Cue;
    use jevalan_events::{EventKind, SCHEMA_VERSION};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyModifiers;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Pantalla de prueba: apunta lo que recibe; `x` apila otra igual, `z` pide salir.
    struct Probe {
        seen: Rc<RefCell<Vec<String>>>,
    }

    impl Screen for Probe {
        fn update(&mut self, _ctx: &mut Ctx, msg: &Msg) -> Option<Nav> {
            if let Msg::Key(k) = msg {
                self.seen.borrow_mut().push(format!("{:?}", k.code));
                return match k.code {
                    KeyCode::Char('x') => Some(Nav::Push(Box::new(Probe { seen: self.seen.clone() }))),
                    KeyCode::Char('z') => Some(Nav::Pop),
                    _ => None,
                };
            }
            None
        }

        fn draw(&mut self, _ctx: &Ctx, f: &mut Frame, area: Rect) {
            f.render_widget(Paragraph::new("probe"), area);
        }

        fn keys(&self) -> &'static [KeyHint] {
            &[KeyHint { key: "x", desc: "apilar" }]
        }
    }

    fn app() -> (App, Rc<RefCell<Vec<String>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        (App::new(Box::new(Probe { seen: seen.clone() }), FxMode::Events, Instant::now()), seen)
    }

    fn key(c: KeyCode) -> Msg {
        Msg::Key(KeyEvent::new(c, KeyModifiers::NONE))
    }

    fn req(trace: &str) -> Msg {
        Msg::Event(Event {
            v: SCHEMA_VERSION,
            id: trace.into(),
            ts: String::new(),
            trace_id: trace.into(),
            seq: 1,
            source: "test".into(),
            kind: EventKind::RequestReceived { endpoint: "/".into(), client: "crush".into() },
        })
    }

    #[test]
    fn push_and_pop_screens() {
        let (mut a, _) = app();
        a.update(key(KeyCode::Char('x')));
        assert_eq!(a.depth(), 2);
        a.update(key(KeyCode::Esc));
        assert_eq!(a.depth(), 1);
        a.update(key(KeyCode::Esc));
        assert_eq!(a.depth(), 1, "esc en la raíz no hace nada");
        a.update(key(KeyCode::Char('z')));
        assert_eq!(a.depth(), 1, "la raíz no se puede sacar");
    }

    #[test]
    fn global_keys_are_not_forwarded() {
        let (mut a, seen) = app();
        a.update(key(KeyCode::Char('f')));
        assert_eq!(a.ctx.fx, FxMode::Full);
        a.update(key(KeyCode::Char('n')));
        assert_eq!(*seen.borrow(), vec!["Char('n')"]);
        a.update(key(KeyCode::Char('q')));
        assert!(a.quit);
    }

    #[test]
    fn help_swallows_keys_until_closed() {
        let (mut a, seen) = app();
        a.update(key(KeyCode::Char('?')));
        assert!(a.help);
        a.update(key(KeyCode::Char('q')));
        assert!(!a.quit, "con la ayuda abierta, q no sale");
        a.update(key(KeyCode::Esc));
        assert!(!a.help);
        assert!(seen.borrow().is_empty());
    }

    #[test]
    fn pause_queues_events_and_resume_applies_them() {
        let (mut a, _) = app();
        a.update(key(KeyCode::Char('p')));
        a.update(req("t1"));
        assert_eq!(a.queued(), 1);
        assert!(a.ctx.store.trace("t1").is_none());
        a.update(key(KeyCode::Char('p')));
        assert_eq!(a.queued(), 0);
        assert!(a.ctx.store.trace("t1").is_some());
        assert_eq!(a.ctx.cues, vec![Cue::ClientJoined("crush".into())]);
        a.update(Msg::Tick(a.ctx.now));
        assert!(a.ctx.cues.is_empty(), "los cues caducan con el tick");
    }

    #[test]
    fn long_pause_drops_oldest_events() {
        let (mut a, _) = app();
        a.update(key(KeyCode::Char('p')));
        for i in 0..MAX_PAUSED + 3 {
            a.update(req(&format!("t{i}")));
        }
        assert_eq!(a.queued(), MAX_PAUSED);
        assert_eq!(a.ctx.store.dropped(), 3);
    }

    #[test]
    fn redraw_only_when_needed() {
        let (mut a, _) = app();
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| a.draw(f)).unwrap();
        assert!(!a.needs_redraw(), "en reposo no se pinta");
        a.update(req("t1"));
        assert!(a.needs_redraw());
        term.draw(|f| a.draw(f)).unwrap();
        assert!(a.needs_redraw(), "hay un paquete en vuelo");
        a.update(Msg::Tick(a.ctx.now + crate::topology::PACKET_TTL));
        term.draw(|f| a.draw(f)).unwrap();
        assert!(!a.needs_redraw());
        a.update(key(KeyCode::Char('f')));
        term.draw(|f| a.draw(f)).unwrap();
        assert!(a.needs_redraw(), "fx=full pinta siempre");
    }

    #[test]
    fn tiny_terminal_shows_a_notice() {
        let (mut a, _) = app();
        let mut term = Terminal::new(TestBackend::new(40, 10)).unwrap();
        term.draw(|f| a.draw(f)).unwrap();
        let text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("terminal demasiado pequeño"));
    }

    #[test]
    fn help_overlay_lists_global_and_screen_keys() {
        let (mut a, _) = app();
        a.update(key(KeyCode::Char('?')));
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| a.draw(f)).unwrap();
        let text: String = term.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("pausar / reanudar"));
        assert!(text.contains("apilar"));
    }
}
```
Run: `cargo test -p jevalan-tui app` → FAIL (`cannot find type App`).

- [ ] **Step 6: Implementar la App**

Encima de los tests:
```rust
//! Shell de la TUI al estilo Elm: un estado, mensajes, `update` y `draw`.

use crate::fx::FxMode;
use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use crate::theme;
use jevalan_events::Event;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Alignment, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use std::collections::VecDeque;
use std::time::Instant;

pub const MIN_WIDTH: u16 = 80;
pub const MIN_HEIGHT: u16 = 24;
/// Eventos que se guardan en pausa; al pasarse se descartan los más antiguos.
pub const MAX_PAUSED: usize = 10_000;

pub const GLOBAL_KEYS: &[KeyHint] = &[
    KeyHint { key: "q", desc: "salir" },
    KeyHint { key: "?", desc: "ayuda" },
    KeyHint { key: "f", desc: "efectos off / events / full" },
    KeyHint { key: "p", desc: "pausar / reanudar" },
    KeyHint { key: "esc", desc: "atrás" },
];

pub struct App {
    pub ctx: Ctx,
    stack: Vec<Box<dyn Screen>>,
    pub help: bool,
    pub quit: bool,
    queued: VecDeque<Event>,
    dirty: bool,
}

impl App {
    pub fn new(root: Box<dyn Screen>, fx: FxMode, now: Instant) -> Self {
        Self {
            ctx: Ctx::new(fx, now),
            stack: vec![root],
            help: false,
            quit: false,
            queued: VecDeque::new(),
            dirty: true,
        }
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    pub fn queued(&self) -> usize {
        self.queued.len()
    }

    pub fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Key(k) if k.kind != KeyEventKind::Press => return,
            Msg::Key(k) => {
                self.dirty = true;
                if self.global_key(k) {
                    return;
                }
            }
            Msg::Event(e) => {
                if self.ctx.paused {
                    if self.queued.len() == MAX_PAUSED {
                        self.queued.pop_front();
                        self.ctx.store.note_dropped();
                    }
                    self.queued.push_back(e.clone());
                } else {
                    self.apply(e.clone());
                }
                self.dirty = true;
                return;
            }
            Msg::Tick(now) => {
                self.ctx.now = *now;
                let cues = self.ctx.topo.tick(*now);
                self.dirty |= !cues.is_empty();
                self.ctx.cues.extend(cues);
            }
            Msg::Mouse(_) | Msg::Resize(..) => self.dirty = true,
        }
        let top = self.stack.last_mut().expect("siempre hay pantalla raíz");
        match top.update(&mut self.ctx, &msg) {
            Some(Nav::Push(screen)) => {
                self.stack.push(screen);
                self.dirty = true;
            }
            Some(Nav::Pop) => self.pop(),
            None => {}
        }
        if matches!(msg, Msg::Tick(_)) {
            self.ctx.cues.clear();
        }
    }

    /// Teclas globales; devuelve `true` si la tecla quedó atendida.
    fn global_key(&mut self, k: &KeyEvent) -> bool {
        if self.help {
            if matches!(k.code, KeyCode::Esc | KeyCode::Char('?')) {
                self.help = false;
            }
            return true;
        }
        match k.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('f') => self.ctx.fx = self.ctx.fx.next(),
            KeyCode::Char('p') => {
                self.ctx.paused = !self.ctx.paused;
                if !self.ctx.paused {
                    while let Some(e) = self.queued.pop_front() {
                        self.apply(e);
                    }
                }
            }
            KeyCode::Esc if self.stack.len() > 1 => self.pop(),
            _ => return false,
        }
        true
    }

    fn pop(&mut self) {
        if self.stack.len() > 1 {
            self.stack.pop();
            self.dirty = true;
        }
    }

    fn apply(&mut self, e: Event) {
        let now = self.ctx.now;
        if self.ctx.store.ingest(e.clone(), now) {
            let cues = self.ctx.topo.reduce(&e, now);
            self.ctx.cues.extend(cues);
        }
    }

    /// La fuente de eventos se cerró; se avisa en la cabecera.
    pub fn mark_source_closed(&mut self) {
        if !self.ctx.source_closed {
            self.ctx.source_closed = true;
            self.dirty = true;
        }
    }

    /// Hay que pintar si cambió algo, hay paquetes en vuelo, la pantalla anima o los efectos van a tope.
    pub fn needs_redraw(&self) -> bool {
        self.dirty
            || self.ctx.topo.has_live_packets()
            || self.ctx.fx == FxMode::Full
            || self.stack.last().is_some_and(|s| s.animating())
    }

    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        self.dirty = false;
        if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
            let msg = Paragraph::new("terminal demasiado pequeño").alignment(Alignment::Center);
            f.render_widget(msg, area);
            return;
        }
        let top = self.stack.last_mut().expect("siempre hay pantalla raíz");
        top.draw(&self.ctx, f, area);
        if self.help {
            draw_help(f, area, top.keys());
        }
    }
}

fn draw_help(f: &mut Frame, area: Rect, keys: &[KeyHint]) {
    let lines: Vec<Line> = GLOBAL_KEYS
        .iter()
        .chain(keys)
        .map(|k| Line::from(vec![Span::styled(format!("{:>9}  ", k.key), theme::accent()), Span::raw(k.desc)]))
        .collect();
    let w = 48.min(area.width);
    let h = (lines.len() as u16 + 2).min(area.height);
    let popup = Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, popup);
    f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" ayuda ").title_style(theme::title())), popup);
}
```
Run: `cargo test -p jevalan-tui app` → `8 passed`.

- [ ] **Step 7: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add src/crates/jevalan-tui
git commit -m "Erigir el armazón de la TUI: tema, pantallas y aplicación al estilo Elm" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 8: Hilo del generador, bucle de terminal, binario y esqueleto del dashboard — Sonnet 5.5

Al terminar esta tarea, `jevalan tui --fake` arranca y enseña la cabecera viva, los tres paneles vacíos y el pie.

**Files:**
- Modify: `src/crates/jevalan-tui/src/fake.rs` (imports + `rfc3339`, `spawn`, `emit` + 2 tests)
- Create: `src/crates/jevalan-tui/src/run.rs`, `src/crates/jevalan-tui/src/screens/mod.rs`, `src/crates/jevalan-tui/src/screens/dashboard.rs`
- Create: `src/crates/jevalan/Cargo.toml`, `src/crates/jevalan/src/main.rs`, `src/crates/jevalan/tests/cli.rs`
- Modify: `src/crates/jevalan-tui/src/lib.rs`, `src/crates/jevalan-tui/Cargo.toml` (dev-dependency `insta`)

**Interfaces:**
- Consumes: todo lo de las Tareas 2–7.
- Produces:
  - `fake::rfc3339(SystemTime) -> String`, `fake::spawn(rate: f64, seed: u64) -> Receiver<Event>`.
  - `run::run(rx: Receiver<Event>, fx: FxMode) -> io::Result<()>`.
  - `screens::dashboard::{Dashboard, Focus, header(&Ctx) -> Line, footer(&[KeyHint]) -> Line, areas(Rect) -> [Rect; 5]}`; `Dashboard::new()`, campo público `focus`. Orden de `areas`: cabecera (1), topología (mín. 8), métricas (3), feed (7), pie (1).
  - Binario `jevalan tui --fake [--fx off|events|full] [--fake-rate N] [--fake-seed N]`; `JEVALAN_FX` equivale a `--fx`; sin `--fake` sale con código 2.

- [ ] **Step 1: Tests del hilo que fallan**

En `src/crates/jevalan-tui/src/fake.rs`, añade estos dos tests al final del módulo `tests`:
```rust
    #[test]
    fn rfc3339_formats_utc() {
        assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_secs(1_778_414_400)), "2026-05-10T12:00:00Z");
        assert_eq!(rfc3339(UNIX_EPOCH + Duration::from_secs(951_868_799)), "2000-02-29T23:59:59Z");
    }

    #[test]
    fn spawn_streams_ordered_traces() {
        let rx = spawn(50.0, 1);
        let mut last_seq = std::collections::HashMap::new();
        for _ in 0..40 {
            let e = rx.recv_timeout(Duration::from_secs(5)).expect("el generador emite");
            assert!(e.ts.ends_with('Z'));
            let prev = last_seq.insert(e.trace_id.clone(), e.seq).unwrap_or(0);
            assert_eq!(e.seq, prev + 1, "{} llega en orden", e.trace_id);
        }
    }
```
Run: `cargo test -p jevalan-tui fake` → FAIL (`cannot find function rfc3339`).

- [ ] **Step 2: Implementar el hilo**

Sustituye la línea `use std::time::Duration;` de `fake.rs` por:
```rust
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
```
y añade, justo antes de `#[cfg(test)]`:
```rust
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

/// Lanza un hilo que emite trazas ficticias a `rate` peticiones por segundo, cada
/// evento en su momento. El hilo termina cuando se suelta el `Receiver`.
pub fn spawn(rate: f64, seed: u64) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || emit(tx, rate.max(0.1), seed));
    rx
}

fn emit(tx: Sender<Event>, rate: f64, seed: u64) {
    let mut rng = Rng::new(seed);
    let start = Instant::now();
    let mut next = start;
    let mut n = 0u64;
    let mut pending: Vec<(Instant, Event)> = Vec::new();
    loop {
        let now = Instant::now();
        if now >= next {
            let elapsed = now - start;
            let client = pick_client(&mut rng, elapsed);
            n += 1;
            for (offset, e) in trace(&mut rng, &format!("t{n:06}"), client, down_engine(elapsed)) {
                pending.push((now + offset, e));
            }
            next += Duration::from_secs_f64((0.5 + rng.unit()) / rate);
        }
        let (mut due, rest): (Vec<_>, Vec<_>) = pending.into_iter().partition(|(at, _)| *at <= now);
        pending = rest;
        due.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.seq.cmp(&b.1.seq)));
        for (_, mut e) in due {
            e.ts = rfc3339(SystemTime::now());
            if tx.send(e).is_err() {
                return;
            }
        }
        let wake = pending.iter().map(|(at, _)| *at).min().map_or(next, |at| at.min(next));
        thread::sleep(wake.saturating_duration_since(Instant::now()).min(Duration::from_millis(50)));
    }
}
```
Run: `cargo test -p jevalan-tui fake` → `10 passed`.

- [ ] **Step 3: Esqueleto del dashboard (TDD)**

`src/crates/jevalan-tui/Cargo.toml`, añade al final:
```toml
[dev-dependencies]
insta = "1"
```
`src/crates/jevalan-tui/src/screens/mod.rs`:
```rust
pub mod dashboard;
```
Añade `pub mod screens;` a `src/crates/jevalan-tui/src/lib.rs`. Escribe `src/crates/jevalan-tui/src/screens/dashboard.rs` completo (tests incluidos):
```rust
//! Pantalla principal: topología, métricas y feed de decisiones.

use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use crate::theme;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

const KEYS: &[KeyHint] = &[
    KeyHint { key: "tab", desc: "foco topología / feed" },
    KeyHint { key: "←↑↓→ hjkl", desc: "mover la vista (topología)" },
    KeyHint { key: "+ -", desc: "zoom" },
    KeyHint { key: "0", desc: "ajustar a la vista" },
    KeyHint { key: "n N", desc: "nodo siguiente / anterior" },
    KeyHint { key: "↑↓ enter", desc: "elegir decisión y abrir su traza (feed)" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Topology,
    Feed,
}

pub struct Dashboard {
    pub focus: Focus,
}

impl Dashboard {
    pub fn new() -> Self {
        Self { focus: Focus::Topology }
    }
}

impl Default for Dashboard {
    fn default() -> Self {
        Self::new()
    }
}

/// Cabecera: fuente, ritmo, modo de efectos y avisos.
pub fn header(ctx: &Ctx) -> Line<'static> {
    let mut spans = vec![
        Span::styled("jevalan", theme::title()),
        Span::styled(
            format!(" · {} · {:.1} req/s · fx:{}", ctx.source, ctx.store.rate(ctx.now), ctx.fx),
            theme::text(),
        ),
    ];
    if ctx.paused {
        spans.push(Span::styled(" · PAUSA", theme::error()));
    }
    if ctx.source_closed {
        spans.push(Span::styled(" · fuente: cerrada", theme::error()));
    }
    if ctx.store.dropped() > 0 {
        spans.push(Span::styled(format!(" · descartados: {}", ctx.store.dropped()), theme::error()));
    }
    Line::from(spans)
}

/// Pie: atajos de la pantalla y los globales imprescindibles.
pub fn footer(keys: &[KeyHint]) -> Line<'static> {
    let mut spans = Vec::new();
    for k in keys.iter().chain(&[KeyHint { key: "?", desc: "ayuda" }, KeyHint { key: "q", desc: "salir" }]) {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", theme::dim()));
        }
        spans.push(Span::styled(k.key, theme::accent()));
        spans.push(Span::styled(format!(" {}", k.desc), theme::dim()));
    }
    Line::from(spans)
}

/// Reparto vertical: cabecera, topología, métricas, feed, pie.
pub fn areas(area: Rect) -> [Rect; 5] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(3),
        Constraint::Length(7),
        Constraint::Length(1),
    ])
    .areas(area)
}

fn panel(title: &str, focused: bool) -> Block<'static> {
    let style = if focused { theme::accent() } else { theme::dim() };
    Block::bordered().border_style(style).title(Span::styled(format!(" {title} "), theme::title()))
}

impl Screen for Dashboard {
    fn update(&mut self, _ctx: &mut Ctx, msg: &Msg) -> Option<Nav> {
        if let Msg::Key(k) = msg
            && k.kind == KeyEventKind::Press
            && k.code == KeyCode::Tab
        {
            self.focus = match self.focus {
                Focus::Topology => Focus::Feed,
                Focus::Feed => Focus::Topology,
            };
        }
        None
    }

    fn draw(&mut self, ctx: &Ctx, f: &mut Frame, area: Rect) {
        let [head, topo, metrics, feed, foot] = areas(area);
        f.render_widget(Paragraph::new(header(ctx)), head);
        f.render_widget(panel("Topología", self.focus == Focus::Topology), topo);
        f.render_widget(panel("Métricas", false), metrics);
        f.render_widget(panel("Decisiones", self.focus == Focus::Feed), feed);
        f.render_widget(Paragraph::new(footer(&KEYS[..1])), foot);
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
    use std::time::Instant;

    fn render(d: &mut Dashboard, ctx: &Ctx) -> String {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| d.draw(ctx, f, f.area())).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn header_shows_source_rate_and_warnings() {
        let mut ctx = Ctx::new(FxMode::Full, Instant::now());
        let text = |l: Line| l.spans.iter().map(|s| s.content.to_string()).collect::<String>();
        assert_eq!(text(header(&ctx)), "jevalan · fake · 0.0 req/s · fx:full");
        ctx.paused = true;
        ctx.source_closed = true;
        ctx.store.note_dropped();
        assert_eq!(
            text(header(&ctx)),
            "jevalan · fake · 0.0 req/s · fx:full · PAUSA · fuente: cerrada · descartados: 1"
        );
    }

    #[test]
    fn tab_toggles_focus() {
        let mut d = Dashboard::new();
        let mut ctx = Ctx::new(FxMode::Events, Instant::now());
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(d.focus, Focus::Feed);
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(d.focus, Focus::Topology);
    }

    #[test]
    fn recovers_after_the_terminal_grows_back() {
        let mut app = crate::app::App::new(Box::new(Dashboard::new()), FxMode::Events, Instant::now());
        let mut small = Terminal::new(TestBackend::new(40, 10)).unwrap();
        small.draw(|f| app.draw(f)).unwrap();
        assert!(small.backend().to_string().contains("terminal demasiado pequeño"));
        let mut big = Terminal::new(TestBackend::new(80, 24)).unwrap();
        big.draw(|f| app.draw(f)).unwrap();
        assert!(big.backend().to_string().contains("jevalan · fake"));
    }

    #[test]
    fn skeleton_snapshot() {
        let ctx = Ctx::new(FxMode::Events, Instant::now());
        insta::assert_snapshot!(render(&mut Dashboard::new(), &ctx));
    }
}
```
Run: `INSTA_UPDATE=always cargo test -p jevalan-tui dashboard` → `4 passed`. Abre `src/crates/jevalan-tui/src/screens/snapshots/jevalan_tui__screens__dashboard__tests__skeleton_snapshot.snap` y comprueba que tiene, de arriba abajo: la línea `jevalan · fake · 0.0 req/s · fx:events`, el panel `Topología` (borde de acento), `Métricas`, `Decisiones` y el pie `tab foco topología / feed · ? ayuda · q salir`.

- [ ] **Step 4: Bucle de terminal**

`src/crates/jevalan-tui/src/run.rs`:
```rust
//! Bucle de terminal: lee teclado, ratón y eventos, y pinta solo cuando hace falta.

use crate::app::App;
use crate::fx::FxMode;
use crate::screen::Msg;
use crate::screens::dashboard::Dashboard;
use jevalan_events::Event;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event as TermEvent};
use ratatui::crossterm::execute;
use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub fn run(rx: Receiver<Event>, fx: FxMode) -> io::Result<()> {
    // ratatui::init encadena este hook: primero restaura el terminal y después suelta el ratón.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        previous(info);
    }));
    let mut terminal = ratatui::init();
    execute!(io::stdout(), EnableMouseCapture)?;
    let result = event_loop(&mut terminal, &rx, fx);
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, rx: &Receiver<Event>, fx: FxMode) -> io::Result<()> {
    let mut app = App::new(Box::new(Dashboard::new()), fx, Instant::now());
    loop {
        if app.needs_redraw() {
            terminal.draw(|f| app.draw(f))?;
        }
        if event::poll(Duration::from_millis(16))? {
            loop {
                match event::read()? {
                    TermEvent::Key(k) => app.update(Msg::Key(k)),
                    TermEvent::Mouse(m) => app.update(Msg::Mouse(m)),
                    TermEvent::Resize(w, h) => app.update(Msg::Resize(w, h)),
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        app.update(Msg::Tick(Instant::now()));
        loop {
            match rx.try_recv() {
                Ok(e) => app.update(Msg::Event(e)),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    app.mark_source_closed();
                    break;
                }
            }
        }
        if app.quit {
            return Ok(());
        }
    }
}
```
`src/crates/jevalan-tui/src/lib.rs` queda así:
```rust
pub mod app;
pub mod fake;
pub mod fx;
pub mod run;
pub mod screen;
pub mod screens;
pub mod store;
pub mod theme;
pub mod topology;
pub mod widgets;
```

- [ ] **Step 5: Binario (TDD)**

`src/crates/jevalan/Cargo.toml`:
```toml
[package]
name = "jevalan"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
jevalan-tui = { path = "../jevalan-tui" }
clap = { version = "4", features = ["derive", "env"] }
```
Test primero, `src/crates/jevalan/tests/cli.rs`:
```rust
use std::process::Command;

fn jevalan(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jevalan")).args(args).env_remove("JEVALAN_FX").output().unwrap()
}

#[test]
fn tui_without_a_source_exits_with_2() {
    let out = jevalan(&["tui"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--fake"));
}

#[test]
fn unknown_fx_mode_is_rejected() {
    let out = jevalan(&["tui", "--fake", "--fx", "loud"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("fx desconocido"));
}
```
Run: `cargo test -p jevalan` → FAIL (no hay `main`). Luego `src/crates/jevalan/src/main.rs`:
```rust
use clap::{Parser, Subcommand};
use jevalan_tui::fx::FxMode;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(name = "jevalan", version, about = "Hub local de decisiones")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Dashboard de terminal.
    Tui {
        /// Alimenta la TUI con trazas ficticias (por ahora, la única fuente).
        #[arg(long)]
        fake: bool,
        /// Efectos visuales: off, events o full.
        #[arg(long, env = "JEVALAN_FX", default_value = "events")]
        fx: FxMode,
        /// Peticiones ficticias por segundo.
        #[arg(long, default_value_t = 2.0)]
        fake_rate: f64,
        /// Semilla del generador; sin ella, cada arranque es distinto.
        #[arg(long)]
        fake_seed: Option<u64>,
    },
}

fn main() -> ExitCode {
    let Cli { cmd: Cmd::Tui { fake, fx, fake_rate, fake_seed } } = Cli::parse();
    if !fake {
        eprintln!("por ahora la única fuente es --fake");
        return ExitCode::from(2);
    }
    let seed =
        fake_seed.unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64));
    match jevalan_tui::run::run(jevalan_tui::fake::spawn(fake_rate, seed), fx) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
```
Run: `cargo test -p jevalan` → `2 passed`.

- [ ] **Step 6: Probarlo a mano**

Run (en una terminal real, no en el agente si no tiene TTY): `cargo run -p jevalan -- tui --fake --fake-rate 5`
Expected: la cabecera muestra un ritmo distinto de `0.0 req/s` en unos segundos; `tab` cambia el borde resaltado entre Topología y Decisiones; `?` abre la ayuda y `esc` la cierra; `p` muestra `PAUSA`; `q` sale y deja la consola como estaba. Si el agente no tiene terminal interactiva, dilo en el informe en vez de darlo por comprobado.

- [ ] **Step 7: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add Cargo.lock crates
git commit -m "Poner en marcha el binario y el esqueleto del dashboard, alimentados por trazas de fantasía" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 9: Widget de topología — Sonnet 5.5

Lee primero la decisión de la Tarea 6 en la spec §11. Sigue la variante **A (rataflow)** o la **B (plan B)**; la interfaz pública y los tests son los mismos.

**Files:**
- Create: `src/crates/jevalan-tui/src/widgets/topology.rs`
- Modify: `src/crates/jevalan-tui/src/widgets/mod.rs` (`pub mod topology;`), `src/crates/jevalan-tui/src/screens/dashboard.rs`

**Interfaces:**
- Consumes: `Topology` (todos sus accesores), `layout`, `Placed`, `NodeId`, `progress`, `PACKET_TTL`, `ClientState`, `EngineState`, `geometry::point_along`, `theme`, `FxMode`, `Msg`.
- Produces (en `jevalan_tui::widgets::topology`):
  ```rust
  pub struct TopologyView { /* solo estado de vista: Flow de rataflow o desplazamiento/escala, selección y última caja de cada nodo */ }
  impl TopologyView {
      pub fn new() -> Self;
      /// Dibuja la topología en `area`. Con `fx == FxMode::Full`, cada paquete deja una estela de dos `·` tenues detrás.
      pub fn render(&mut self, topo: &Topology, now: Instant, fx: FxMode, area: Rect, buf: &mut Buffer);
      /// Pan/zoom/ajustar/seleccionar. Devuelve `true` si la vista cambió.
      pub fn handle(&mut self, msg: &Msg, area: Rect) -> bool;
      pub fn selected(&self) -> Option<&NodeId>;
      /// Caja en pantalla de un nodo según el último `render` (la usan los efectos).
      pub fn node_area(&self, id: &NodeId) -> Option<Rect>;
  }
  ```
- Aspecto (común a A y B):
  - Etiquetas: cliente = su nombre; `Overflow` = `+N`; hub = `jevalan`; hook = su nombre; motor = `jev ● up` o `laya ✖ down`. Las etiquetas se recortan al ancho de la caja.
  - Estilos: cliente `Idle` → `theme::dim()`; motor `Down` → `theme::error()`; nodo seleccionado → borde `theme::accent()` en negrita.
  - Aristas: cliente↔hub (una por cliente visible y otra para `Overflow` si `overflow() > 0`), hook→hook siguiente, y una por cada par de `engine_edges()`.
  - Paquete: `●` con `theme::packet(status)` en `point_along(arista, progress)`. Resuelve los extremos con `topo.display(&p.from)` / `topo.display(&p.to)`. Si la arista recorre el sentido contrario, usa `1 - progress`. Si no existe la arista (por ejemplo, el cliente se acaba de ir), **omite el paquete**.
  - Teclas: flechas/`hjkl` mueven la vista, `+`/`-` zoom, `0` ajustar, `n`/`N` siguiente/anterior nodo en el orden de `layout`. Ratón: arrastrar = mover, rueda = zoom, clic = seleccionar el nodo bajo el puntero.

- [ ] **Step 1: Tests que fallan**

`src/crates/jevalan-tui/src/widgets/topology.rs`, módulo de tests (adáptalo solo si cambia algún nombre de la interfaz de arriba):
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{ENGINES, HOOKS};
    use crate::topology::{NodeId, PACKET_TTL, Topology};
    use jevalan_events::{Event, EventKind, SCHEMA_VERSION};
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::layout::Rect;
    use std::time::Instant;

    fn req(trace: &str, client: &str) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: trace.into(),
            ts: String::new(),
            trace_id: trace.into(),
            seq: 1,
            source: "test".into(),
            kind: EventKind::RequestReceived { endpoint: "/".into(), client: client.into() },
        }
    }

    fn text(buf: &Buffer, area: Rect) -> String {
        let mut s = String::new();
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn draws_nodes_and_a_packet_in_flight() {
        let now = Instant::now();
        let mut topo = Topology::new(&HOOKS, &ENGINES);
        topo.reduce(&req("a", "crush"), now);
        let area = Rect::new(0, 0, 100, 20);
        let mut buf = Buffer::empty(area);
        TopologyView::new().render(&topo, now + PACKET_TTL / 2, FxMode::Events, area, &mut buf);
        let out = text(&buf, area);
        for label in ["crush", "jevalan", "is-malicious", "jev-belay", "jev ● up", "laya ● up", "●"] {
            assert!(out.contains(label), "falta {label:?} en\n{out}");
        }
    }

    #[test]
    fn long_names_never_draw_outside_the_area() {
        let now = Instant::now();
        let mut topo = Topology::new(&HOOKS, &ENGINES);
        topo.reduce(&req("a", &"x".repeat(48)), now);
        let full = Rect::new(0, 0, 120, 30);
        let area = Rect::new(10, 5, 90, 16);
        let mut buf = Buffer::empty(full);
        TopologyView::new().render(&topo, now, FxMode::Events, area, &mut buf);
        for y in full.top()..full.bottom() {
            for x in full.left()..full.right() {
                if !area.contains((x, y).into()) {
                    assert_eq!(buf[(x, y)].symbol(), " ", "celda pintada fuera del área en ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn packet_to_a_departed_client_does_not_panic() {
        let now = Instant::now();
        let mut topo = Topology::new(&HOOKS, &ENGINES);
        topo.reduce(&req("a", "cron"), now);
        topo.tick(now + crate::topology::CLIENT_GONE);
        let area = Rect::new(0, 0, 100, 20);
        let mut buf = Buffer::empty(area);
        TopologyView::new().render(&topo, now + crate::topology::CLIENT_GONE, FxMode::Events, area, &mut buf);
    }

    #[test]
    fn n_cycles_selection_in_layout_order() {
        let now = Instant::now();
        let mut topo = Topology::new(&HOOKS, &ENGINES);
        topo.reduce(&req("a", "crush"), now);
        let area = Rect::new(0, 0, 100, 20);
        let mut view = TopologyView::new();
        let mut buf = Buffer::empty(area);
        view.render(&topo, now, FxMode::Events, area, &mut buf);
        let n = Msg::Key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(view.handle(&n, area));
        assert_eq!(view.selected(), Some(&NodeId::Client("crush".into())));
        view.handle(&n, area);
        assert_eq!(view.selected(), Some(&NodeId::Hub));
        assert!(view.node_area(&NodeId::Hub).is_some());
    }

    #[test]
    fn snapshot_with_traffic() {
        let t0 = Instant::now();
        let mut topo = Topology::new(&HOOKS, &ENGINES);
        let mut rng = crate::fake::Rng::new(3);
        for (i, client) in ["crush", "vscode", "cli"].iter().enumerate() {
            for (offset, e) in crate::fake::trace(&mut rng, &format!("t{i}"), client, None) {
                topo.reduce(&e, t0 + offset);
            }
        }
        let area = Rect::new(0, 0, 100, 18);
        let mut buf = Buffer::empty(area);
        TopologyView::new().render(&topo, t0 + PACKET_TTL / 3, FxMode::Events, area, &mut buf);
        insta::assert_snapshot!(text(&buf, area));
    }
}
```
Run: `cargo test -p jevalan-tui widgets::topology` → FAIL.

- [ ] **Step 2A: Implementación con rataflow (si la spec §11 dice «rataflow»)**

Esqueleto (ajusta las llamadas exactas a la API real, como en la Tarea 6):
```rust
//! Dibujo de la topología sobre rataflow.

use crate::fx::FxMode;
use crate::screen::Msg;
use crate::theme;
use crate::topology::{ClientState, EngineState, NodeId, Placed, Topology, layout, progress};
use crate::widgets::geometry::point_along;
use rataflow::{Edge, Flow, Node};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::collections::BTreeMap;
use std::time::Instant;

/// Clave estable de un nodo en rataflow: "client:crush", "overflow", "hub", "hook:x", "engine:x".
fn key(id: &NodeId) -> String {
    match id {
        NodeId::Client(n) => format!("client:{n}"),
        NodeId::Overflow => "overflow".into(),
        NodeId::Hub => "hub".into(),
        NodeId::Hook(n) => format!("hook:{n}"),
        NodeId::Engine(n) => format!("engine:{n}"),
    }
}

#[derive(Debug)]
struct NodeBox {
    label: String,
    style: ratatui::style::Style,
}
// impl rataflow::NodeContent for NodeBox: borde + etiqueta recortada al ancho de ctx.area; con ctx.selected, borde de acento.

#[derive(Debug, Default)]
struct PacketEdge {
    /// (progreso 0..=1 en el sentido de la arista, estilo)
    packets: Vec<(f64, ratatui::style::Style)>,
    trail: bool,
}
// impl rataflow::EdgeContent for PacketEdge: compute_path = recta (o step); render = ctx.render_path(..) y luego cada
// paquete con point_along + ctx.world_to_terminal + ctx.is_in_bounds; si trail, dos «·» tenues en progreso-0.05 y -0.10.

pub struct TopologyView {
    flow: Flow<NodeBox, PacketEdge>,
    boxes: BTreeMap<NodeId, Rect>,
    last_layout: Vec<(NodeId, Placed)>,
}
```
Algoritmo de `render`:
1. `let placed = layout(topo, area.width, area.height);`. Si difiere de `last_layout`: quita los nodos que ya no están, añade los nuevos (hooks con `.with_parent("hub")` y posición relativa al hub; todos con arrastrar/borrar/conectar desactivados) y llama a `set_node_positions`. Guarda `last_layout`.
2. Actualiza el contenido de cada nodo (etiqueta y estilo según el estado actual) con `nodes_content_mut`.
3. Sincroniza las aristas deseadas (id `"{key(a)}->{key(b)}"`): añade las que falten y quita las que sobren.
4. Vacía `packets` de todas las aristas y, por cada `topo.packets()`, mételo en la arista que corresponda (en su sentido o en el contrario, con `1 - progress`); si no existe, omítelo. `trail = fx == FxMode::Full`.
5. Dibuja el `Flow` en `area` y guarda en `boxes` la caja en pantalla de cada nodo, para `node_area` y para el clic.

- [ ] **Step 2B: Implementación propia (si la spec §11 dice «plan B»)**

Mismo `TopologyView`, sin rataflow:
- Estado de vista: `offset: (i32, i32)`, `zoom: f64` (1.0; `+`/`-` multiplican por 1.25; entre 0.5 y 3.0), `selected: Option<NodeId>`, `boxes: BTreeMap<NodeId, Rect>`.
- `render`: `layout(topo, (area.width as f64 * zoom) as u16, (area.height as f64 * zoom) as u16)`, desplazado por `offset` y recortado a `area`. Primero las aristas: un `ratatui::widgets::canvas::Canvas` con `Marker::Braille` y una `canvas::Line` entre los centros de cada par de cajas. Luego las cajas, con `Block::bordered()` + `Paragraph` de la etiqueta recortada. Por último los paquetes, con `point_along(&[centro_a, centro_b], t)` → `buf[(x, y)].set_symbol("●").set_style(theme::packet(status))`, solo si `(x, y)` cae dentro de `area`.
- `handle`: flechas/`hjkl` → `offset ± (2, 1)`; `0` → `offset = (0, 0)`, `zoom = 1.0`; `n`/`N` recorren el orden de `layout`; ratón: `Drag(Left)` desplaza, `ScrollUp/ScrollDown` hace zoom, `Down(Left)` selecciona el nodo cuya caja contiene el punto.

- [ ] **Step 3: Pasar los tests**

Run: `INSTA_UPDATE=always cargo test -p jevalan-tui widgets::topology` → `5 passed`. Revisa el `.snap`: tienen que verse tres clientes a la izquierda, el hub con los tres hooks, `jev`/`laya` debajo y al menos un `●`.

- [ ] **Step 4: Meterlo en el dashboard**

En `screens/dashboard.rs`:
- `Dashboard` gana `topo_view: TopologyView` y `topo_area: Rect` (se guarda en `draw`).
- `draw`: dentro del panel «Topología», `self.topo_view.render(&ctx.topo, ctx.now, ctx.fx, inner, f.buffer_mut())`, donde `inner = panel(...).inner(topo)`. Si `ctx.topo.packets()` está vacío y no hay clientes, pinta centrado `esperando consultas…` con `theme::dim()`.
- `update`: con `focus == Focus::Topology`, reenvía `Msg::Key` a `self.topo_view.handle(msg, self.topo_area)`. Reenvía siempre `Msg::Mouse` cuando el puntero está dentro de `topo_area`.
- Actualiza el snapshot del esqueleto: `INSTA_UPDATE=always cargo test -p jevalan-tui dashboard` y revisa que ahora aparecen los nodos y el texto `esperando consultas…`.

- [ ] **Step 5: Probarlo a mano**

`cargo run -p jevalan -- tui --fake --fake-rate 5`: los paquetes viajan cliente → hub → hooks → motores y vuelven; los clientes callados se ponen en gris y se van; aparece `+N` cuando hay más de 5; `jev` o `laya` se ponen en rojo cuando caen (hacia el segundo 40–48 o 90–100 de la ejecución). Si no hay TTY, dilo en el informe.

- [ ] **Step 6: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add Cargo.lock src/crates/jevalan-tui
git commit -m "Animar la topología con paquetes que viajan con la debida fidelidad a la telemetría" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 10: Barra de métricas, feed y foco del dashboard — Sonnet 5.5

**Files:**
- Create: `src/crates/jevalan-tui/src/widgets/metrics.rs`, `src/crates/jevalan-tui/src/widgets/feed.rs`
- Modify: `src/crates/jevalan-tui/src/widgets/mod.rs`, `src/crates/jevalan-tui/src/screens/dashboard.rs`

**Interfaces:**
- Consumes: `Ctx`, `Store` (`verdicts`, `errors`, `engine`, `client`, `hook`, `decisions`, `sparkline`, `rate`), `NodeId`, `TopologyView::selected()`, `theme`.
- Produces:
  - `metrics::summary(ctx: &Ctx) -> Line<'static>`
  - `metrics::detail(ctx: &Ctx, id: &NodeId) -> Line<'static>`
  - `metrics::render(ctx: &Ctx, selected: Option<&NodeId>, area: Rect, buf: &mut Buffer)`: a la izquierda, `Sparkline` de `store.sparkline(now)` (30 columnas, las 30 más recientes); a la derecha, `detail` si hay selección o `summary` si no.
  - `feed::row(d: &Decision) -> Line<'static>`
  - `feed::render(ctx: &Ctx, selected: usize, focused: bool, area: Rect, buf: &mut Buffer)`
  - `Dashboard` gana `feed_selected: usize`; con foco en el feed, `↑`/`↓` mueven la selección (acotada a `[0, n-1]`) y `enter` devuelve `Some(Nav::Push(Box::new(TraceScreen::new(trace_id))))`. `TraceScreen` llega en la Tarea 11: hasta entonces, deja `enter` sin efecto y añade el `Push` en la Tarea 11.

Formatos exactos:
- `summary`: `allow {a}% · deny {d}% · abstain {b}% · err {e} · jev {ms} · laya {ms}`, donde `{ms}` es `{last_ms}ms` o `—` si el motor aún no ha respondido. `allow` va con `theme::verdict(Allow)`, etc.
- `detail`:
  - cliente → `{name} · {requests} peticiones · visto hace {s}s`
  - hook → `{name} · allow {a} · deny {d} · abstain {b}`
  - motor → `{name} · {calls} llamadas · {failures} fallos · media {avg:.0}ms` (`media —` sin datos)
  - hub → `jevalan · {total} decisiones`
  - overflow → `+{n} clientes más`
- `row`: `{hh:mm:ss} {verdict:<7} {client:<10} {hook:<16} {confidence:.2}`. `hh:mm:ss` sale de `ts[11..19]` si `ts.len() >= 19`; si no, `--:--:--`. Los campos se recortan a su ancho.

- [ ] **Step 1: Tests que fallan**

`src/crates/jevalan-tui/src/widgets/metrics.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::screen::Ctx;
    use crate::topology::NodeId;
    use jevalan_events::{Event, EventKind, SCHEMA_VERSION, Verdict};
    use std::time::{Duration, Instant};

    fn ev(trace: &str, seq: u64, kind: EventKind) -> Event {
        Event { v: SCHEMA_VERSION, id: "x".into(), ts: String::new(), trace_id: trace.into(), seq, source: "t".into(), kind }
    }

    fn plain(l: Line) -> String {
        l.spans.iter().map(|s| s.content.to_string()).collect()
    }

    fn ctx() -> Ctx {
        let now = Instant::now();
        let mut c = Ctx::new(FxMode::Events, now);
        c.store.ingest(ev("a", 1, EventKind::RequestReceived { endpoint: "/".into(), client: "crush".into() }), now);
        c.store.ingest(ev("a", 2, EventKind::EngineRequest { engine: "jev".into(), hook: "is-malicious".into() }), now);
        c.store.ingest(ev("a", 3, EventKind::EngineResponse { engine: "jev".into(), hook: "is-malicious".into(), ok: true, duration_ms: 120 }), now);
        c.store.ingest(ev("a", 4, EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 3 }), now);
        c.store.ingest(ev("a", 5, EventKind::DecisionMade { verdict: Verdict::Deny, confidence: 0.9, stops_at: "is-malicious".into(), route: None }), now);
        c.now = now + Duration::from_secs(3);
        c
    }

    #[test]
    fn summary_line() {
        assert_eq!(plain(summary(&ctx())), "allow 0% · deny 100% · abstain 0% · err 0 · jev 120ms · laya —");
    }

    #[test]
    fn detail_lines() {
        let c = ctx();
        assert_eq!(plain(detail(&c, &NodeId::Client("crush".into()))), "crush · 1 peticiones · visto hace 3s");
        assert_eq!(plain(detail(&c, &NodeId::Hook("is-malicious".into()))), "is-malicious · allow 0 · deny 1 · abstain 0");
        assert_eq!(plain(detail(&c, &NodeId::Engine("jev".into()))), "jev · 1 llamadas · 0 fallos · media 120ms");
        assert_eq!(plain(detail(&c, &NodeId::Engine("laya".into()))), "laya · 0 llamadas · 0 fallos · media —");
        assert_eq!(plain(detail(&c, &NodeId::Hub)), "jevalan · 1 decisiones");
    }
}
```
`src/crates/jevalan-tui/src/widgets/feed.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Decision;
    use jevalan_events::Verdict;
    use std::time::Instant;

    fn plain(l: Line) -> String {
        l.spans.iter().map(|s| s.content.to_string()).collect()
    }

    fn decision(ts: &str, client: &str) -> Decision {
        Decision {
            trace_id: "t".into(),
            ts: ts.into(),
            at: Instant::now(),
            verdict: Verdict::Allow,
            client: client.into(),
            hook: "jev-belay".into(),
            confidence: 0.876,
        }
    }

    #[test]
    fn row_format() {
        assert_eq!(
            plain(row(&decision("2026-10-07T14:02:11Z", "crush"))),
            "14:02:11 allow   crush      jev-belay        0.88"
        );
        assert!(plain(row(&decision("", "a-very-long-client-name"))).starts_with("--:--:-- allow   a-very-lon "));
    }
}
```
Run: `cargo test -p jevalan-tui widgets` → FAIL.

- [ ] **Step 2: Implementar `metrics` y `feed`**

Escribe `summary`, `detail`, `row` y los dos `render` según las interfaces y formatos de arriba. El `render` del feed usa `ratatui::widgets::List` con `ListState::default().with_selected(Some(selected))` y resalta la fila con `theme::accent()` invertido **solo** si `focused`. Run: `cargo test -p jevalan-tui widgets` → en verde.

- [ ] **Step 3: Tests del foco del dashboard que fallan**

Añade a los tests de `screens/dashboard.rs`:
```rust
    #[test]
    fn enter_on_an_empty_feed_does_nothing() {
        let mut d = Dashboard::new();
        let mut ctx = Ctx::new(FxMode::Events, Instant::now());
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert!(d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))).is_none());
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
        assert_eq!(d.feed_selected, 0);
    }

    #[test]
    fn feed_selection_is_clamped() {
        let mut d = Dashboard::new();
        let now = Instant::now();
        let mut ctx = Ctx::new(FxMode::Events, now);
        let mut rng = crate::fake::Rng::new(1);
        for i in 0..2 {
            for (_, e) in crate::fake::trace(&mut rng, &format!("t{i}"), "crush", None) {
                ctx.store.ingest(e, now);
            }
        }
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        for _ in 0..5 {
            d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
        }
        assert_eq!(d.feed_selected, 1);
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)));
        assert_eq!(d.feed_selected, 0);
    }
```
Run: `cargo test -p jevalan-tui dashboard` → FAIL (`no field feed_selected`).

- [ ] **Step 4: Conectar el dashboard**

En `Dashboard`: campo `pub feed_selected: usize`. En `update`, con foco en el feed: `↑`/`↓` acotados a `ctx.store.decisions().count().saturating_sub(1)`; antes de usarlo, corrige `feed_selected` si las decisiones han rotado. En `draw`: `metrics::render(ctx, self.topo_view.selected(), inner_metrics, buf)`, `feed::render(ctx, self.feed_selected, self.focus == Focus::Feed, inner_feed, buf)`. El pie muestra `KEYS[..1]` + los atajos del panel con foco (topología: `KEYS[1..5]`; feed: `KEYS[5..]`).

Añade un snapshot de dashboard con tráfico: 3 trazas de `fake::trace` (semilla 3) metidas en `ctx.store` y `ctx.topo` con `now` fijo, renderizado a 100×30. Run: `INSTA_UPDATE=always cargo test -p jevalan-tui dashboard` y revisa el `.snap`: métricas con porcentajes y sparkline, y el feed con 3 filas.

- [ ] **Step 5: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add src/crates/jevalan-tui
git commit -m "Ilustrar las métricas y el feed de decisiones con primoroso detalle" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 11: Pantalla de traza — Sonnet 5.5

**Files:**
- Modify: `src/crates/jevalan-events/src/lib.rs` (`EventKind::name`)
- Create: `src/crates/jevalan-tui/src/screens/trace.rs`
- Modify: `src/crates/jevalan-tui/src/screens/mod.rs`, `src/crates/jevalan-tui/src/screens/dashboard.rs` (`enter` → `Push`)

**Interfaces:**
- Consumes: `Store::trace`, `TraceRecord`, `theme`, `Screen`.
- Produces:
  - `EventKind::name(&self) -> &'static str` → el `type` del JSON (`"REQUEST_RECEIVED"`, …).
  - `screens::trace::TraceScreen::new(trace_id: String)`, que implementa `Screen` (`↑`/`↓` hacen scroll; `esc` lo gestiona la `App`).
  - `screens::trace::detail(kind: &EventKind) -> String`:
    - `RequestReceived` → `client {client} · {endpoint}`
    - `HookStart` → `digest {input_digest}`
    - `Routed` → `→ {target} ({reason})`
    - `ConfidenceScore` → `score {score:.2}`
    - `HookEnd` → `{verdict} · {duration_ms} ms`
    - `EngineRequest` → `→ {engine}`
    - `EngineResponse` → `{engine} ok · {duration_ms} ms` o `{engine} fallo · {duration_ms} ms`
    - `DecisionMade` → `{verdict} · conf {confidence:.2}`, más ` · para en {stops_at}` si `stops_at` no está vacío, más ` · ruta {route}` si hay ruta
    - `Error` → `{stage}: {message}`
    - `Lagged` → `perdidos {dropped}`
  - Hook de una fila: el campo `hook` o `stage` del evento si lo tiene; si no, `-`.

- [ ] **Step 1: `EventKind::name` (TDD)**

Test en `src/crates/jevalan-events/src/lib.rs`, dentro de `tests`:
```rust
    #[test]
    fn name_matches_the_json_type() {
        for file in FIXTURES {
            let raw = fixture(file);
            let event: Event = serde_json::from_str(&raw).unwrap();
            let json: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(event.kind.name(), json["type"]);
        }
    }
```
Implementa `impl EventKind { pub fn name(&self) -> &'static str { match self { ... } } }` con las 10 variantes. Run: `cargo test -p jevalan-events` → `6 passed`.

- [ ] **Step 2: Tests de la pantalla que fallan**

`src/crates/jevalan-tui/src/screens/trace.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::screen::Ctx;
    use jevalan_events::{EventKind, Verdict};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::time::Instant;

    fn render(s: &mut TraceScreen, ctx: &Ctx) -> String {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| s.draw(ctx, f, f.area())).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn details_per_kind() {
        let d = EventKind::DecisionMade {
            verdict: Verdict::Deny,
            confidence: 0.912,
            stops_at: "is-malicious".into(),
            route: None,
        };
        assert_eq!(detail(&d), "deny · conf 0.91 · para en is-malicious");
        let r = EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: false, duration_ms: 800 };
        assert_eq!(detail(&r), "laya fallo · 800 ms");
    }

    #[test]
    fn shows_the_timeline_of_a_trace() {
        let now = Instant::now();
        let mut ctx = Ctx::new(FxMode::Events, now);
        for (offset, e) in crate::fake::trace(&mut crate::fake::Rng::new(5), "t1", "crush", None) {
            ctx.store.ingest(e, now + offset);
        }
        let out = render(&mut TraceScreen::new("t1".into()), &ctx);
        assert!(out.contains("traza t1"));
        assert!(out.contains("cliente crush"));
        assert!(out.contains("REQUEST_RECEIVED"));
        assert!(out.contains("DECISION_MADE"));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn evicted_trace_shows_a_notice() {
        let ctx = Ctx::new(FxMode::Events, Instant::now());
        let out = render(&mut TraceScreen::new("gone".into()), &ctx);
        assert!(out.contains("traza descartada"));
    }
}
```
Run: `cargo test -p jevalan-tui trace` → FAIL.

- [ ] **Step 3: Implementar**

`TraceScreen { trace_id: String, scroll: usize }`. `draw`:
- Cabecera: `traza {id} · cliente {client|?} · {veredicto final|en curso}`, con el veredicto en `theme::verdict`.
- Debajo, un `Table` con las columnas `seq` (4), `+ms` (7), `tipo` (17), `hook` (17) y `detalle` (el resto). `+ms` = `at - primer at`, en milisegundos. La fila de `ERROR` va en `theme::error()` y la de `DECISION_MADE`, con el color del veredicto.
- Pie: `↑↓ desplazar · esc volver`.
- Si `ctx.store.trace(id)` es `None`: solo el texto centrado `traza descartada (ya no está en memoria) · esc para volver`.

`update`: `↑`/`↓` mueven `scroll`, acotado al número de eventos. Registra `pub mod trace;` en `screens/mod.rs`. En el dashboard, `enter` con foco en el feed devuelve `Some(Nav::Push(Box::new(TraceScreen::new(trace_id))))` para la decisión seleccionada.

Run: `INSTA_UPDATE=always cargo test -p jevalan-tui trace` y revisa el `.snap`.

- [ ] **Step 4: Test de extremo a extremo con la App**

En los tests de `screens/dashboard.rs`:
```rust
    #[test]
    fn enter_opens_the_trace_and_esc_returns() {
        let now = Instant::now();
        let mut app = crate::app::App::new(Box::new(Dashboard::new()), FxMode::Events, now);
        for (_, e) in crate::fake::trace(&mut crate::fake::Rng::new(2), "t1", "crush", None) {
            app.update(Msg::Event(e));
        }
        app.update(Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        app.update(Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
        assert_eq!(app.depth(), 2);
        app.update(Msg::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
        assert_eq!(app.depth(), 1);
    }
```
Run: `cargo test -p jevalan-tui` → en verde.

- [ ] **Step 5: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add crates
git commit -m "Ofrecer la crónica pormenorizada de cada traza" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 12: Efectos con tachyonfx — Sonnet 5.5

**Files:**
- Modify: `src/crates/jevalan-tui/Cargo.toml` (`tachyonfx = "0.25"`), `src/crates/jevalan-tui/src/fx.rs`, `src/crates/jevalan-tui/src/screens/dashboard.rs`, `src/crates/jevalan-tui/src/widgets/topology.rs` (estela en `Full`, si no la hiciste en la Tarea 9)

**Interfaces:**
- Consumes: `Cue`, `NodeId`, `FxMode`, `TopologyView::node_area`, `theme`.
- Produces (en `fx.rs`):
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum FxKind { Flash, FadeIn, FadeOut, Blink }
  /// Qué efecto toca para un cue en un modo dado (lógica pura y testeable).
  pub fn effect_for(cue: &Cue, mode: FxMode) -> Option<(FxKind, NodeId)>;
  pub struct FxState { /* tachyonfx::EffectManager<String> + último instante procesado */ }
  impl FxState {
      pub fn new() -> Self;
      pub fn on_cue(&mut self, cue: &Cue, mode: FxMode, area_of: impl Fn(&NodeId) -> Option<Rect>);
      pub fn on_start(&mut self, mode: FxMode, area: Rect);
      pub fn process(&mut self, mode: FxMode, now: Instant, buf: &mut Buffer, area: Rect);
      pub fn is_running(&self) -> bool;
  }
  ```
- Tabla de `effect_for` (con `mode == Off` siempre `None`; `Events` y `Full` dan lo mismo):

| Cue | Resultado |
|---|---|
| `Denied(h)` | `(Flash, Hook(h))` |
| `ClientJoined(c)` | `(FadeIn, Client(c))` |
| `ClientLeft(c)` | `(FadeOut, Client(c))` (usa la caja del último `render`) |
| `EngineDown(e)` | `(Blink, Engine(e))` |
| `Error(_)` | `None` |

- Construcción con tachyonfx (comprueba los nombres exactos en docs.rs de `tachyonfx` 0.25):
  - `Flash` → `fx::fade_from_fg(theme::DENY, (400, Interpolation::QuadOut))`.
  - `FadeIn` → `fx::fade_from_fg(Color::Black, (500, Interpolation::QuadOut))`.
  - `FadeOut` → `fx::dissolve((500, Interpolation::Linear))`.
  - `Blink` → `fx::sequence(&[fade_to_fg(theme::DENY, 150), fade_from_fg(theme::DENY, 150)])` repetido 3 veces.
  - Todos con `.with_area(rect)` (la caja del nodo).
  - Arranque (`on_start`, solo `Events`/`Full`): `fx::coalesce((600, Interpolation::QuadOut))` sobre todo el dashboard.
  - `Full`: efecto ambiental con clave única `"ambient"` → `fx::never_complete(fx::ping_pong(fx::hsl_shift_fg([0.0, 0.0, 8.0], 3000)))` sobre el área de la topología. Si el modo deja de ser `Full`, cancélalo con `cancel_unique_effect("ambient")`.
  - `process`: si el modo es `Off`, descarta todos los efectos y no pinta nada. Si no, `manager.process_effects(delta.into(), buf, area)`, donde `delta = now - último instante` (el primer frame usa 0).

- [ ] **Step 1: Tests que fallan**

En `fx.rs`, dentro de `tests`:
```rust
    #[test]
    fn effect_table() {
        use crate::topology::{Cue, NodeId};
        assert_eq!(effect_for(&Cue::Denied("h".into()), FxMode::Off), None);
        assert_eq!(effect_for(&Cue::Denied("h".into()), FxMode::Events), Some((FxKind::Flash, NodeId::Hook("h".into()))));
        assert_eq!(effect_for(&Cue::ClientJoined("c".into()), FxMode::Full), Some((FxKind::FadeIn, NodeId::Client("c".into()))));
        assert_eq!(effect_for(&Cue::ClientLeft("c".into()), FxMode::Events), Some((FxKind::FadeOut, NodeId::Client("c".into()))));
        assert_eq!(effect_for(&Cue::EngineDown("jev".into()), FxMode::Events), Some((FxKind::Blink, NodeId::Engine("jev".into()))));
        assert_eq!(effect_for(&Cue::Error("x".into()), FxMode::Full), None);
    }

    #[test]
    fn off_mode_never_runs_effects() {
        use ratatui::buffer::Buffer;
        use ratatui::layout::Rect;
        let area = Rect::new(0, 0, 20, 5);
        let mut fx = FxState::new();
        fx.on_start(FxMode::Off, area);
        fx.on_cue(&crate::topology::Cue::Denied("h".into()), FxMode::Off, |_| Some(area));
        let mut buf = Buffer::empty(area);
        fx.process(FxMode::Off, std::time::Instant::now(), &mut buf, area);
        assert!(!fx.is_running());
    }
```
Run: `cargo test -p jevalan-tui fx` → FAIL.

- [ ] **Step 2: Implementar `effect_for` y `FxState`**

Según la tabla de arriba. Run: `cargo test -p jevalan-tui fx` → en verde.

- [ ] **Step 3: Conectarlo al dashboard**

- `Dashboard` gana `fx: FxState` y `started: bool`.
- En `update(Msg::Tick)`: por cada `ctx.cues`, `self.fx.on_cue(cue, ctx.fx, |id| self.topo_view.node_area(id))`.
- En `draw`: la primera vez, `self.fx.on_start(ctx.fx, area)`; después de pintar todos los widgets, `self.fx.process(ctx.fx, ctx.now, f.buffer_mut(), area)`.
- `fn animating(&self) -> bool { self.fx.is_running() }`, para que la `App` siga pintando mientras dure un efecto.
- Si la `TopologyView` aún no pinta la estela en `Full`, añádela ahora: dos `·` con `theme::dim()` en `progress - 0.05` y `progress - 0.10`.
- Transición al cambiar de pantalla (solo `Full`): `TraceScreen` gana su propio `FxState`; en su primer `draw`, si `ctx.fx == FxMode::Full`, añade `fx::sweep_in(Motion::LeftToRight, 10, 0, theme::ACCENT, (400, Interpolation::QuadOut))` sobre su área y lo procesa como el dashboard; su `animating()` devuelve `self.fx.is_running()`. Al volver al dashboard no hay transición. Test: con `FxMode::Off`, el primer `draw` de `TraceScreen` deja `animating() == false`.

- [ ] **Step 4: Probarlo a mano**

`cargo run -p jevalan -- tui --fake --fake-rate 5`:
- `events`: destello rojo en `is-malicious` con cada deny; fundido al entrar un cliente; disolución al irse; parpadeo del motor caído; transición de entrada al arrancar.
- `f` cambia a `full`: fondo con un vaivén suave y estela en los paquetes.
- `f` otra vez, a `off`: nada de efectos, solo paquetes. Y sin tráfico, la CPU en reposo (en `off`/`events`).

Si no hay TTY, dilo en el informe.

- [ ] **Step 5: Suite, lint y commit**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
```bash
git add Cargo.lock src/crates/jevalan-tui
git commit -m "Engalanar el dashboard con efectos que solo brillan cuando algo acontece" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```

---

## Task 13: Documentación y verificación final — Sonnet 5.5

**Files:**
- Modify: `docs/local-development.md`

- [ ] **Step 1: Documentar el arranque en Rust**

Añade a `docs/local-development.md` una sección `## Rust TUI (preview)` con:
- `cargo run -p jevalan -- tui --fake` y los flags `--fx off|events|full`, `--fake-rate N`, `--fake-seed N`, más la variable `JEVALAN_FX`.
- Las teclas globales (`q`, `?`, `f`, `p`, `esc`) y las del dashboard.
- La nota de Windows sobre el `link.exe` de Git Bash, con el comando del PATH recortado.
- Comprobaciones: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

- [ ] **Step 2: Comprobar los criterios de éxito de la spec (§1 y §9)**

Run: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` → todo en verde. Copia en el informe el resumen `test result` de cada crate.

Run: `cargo tree -p jevalan-tui -e normal --depth 1` y comprueba que solo aparecen `jevalan-events`, `ratatui`, `rataflow` (si se eligió) y `tachyonfx`.

Run: `grep -rnE "ratatui|rataflow|tachyonfx|Instant::now" src/crates/jevalan-tui/src/topology src/crates/jevalan-tui/src/store.rs src/crates/jevalan-tui/src/widgets/geometry.rs`
Expected: sin resultados. En `fake.rs` solo pueden aparecer en `spawn`/`emit`.

Comprobación manual (si hay TTY), `cargo run -p jevalan -- tui --fake`:
1. Los paquetes recorren cliente → hub → hooks → motor → vuelta, y los deny, los fallos y la entrada y salida de clientes se ven.
2. Al cerrar la fuente, el grafo se queda quieto. Para probarlo, cambia temporalmente `--fake-rate` a 0.1 y espera: entre petición y petición no hay movimiento, salvo con `fx=full`.
3. Con `fx=events` y sin paquetes, la CPU del proceso queda cerca de 0 %.
4. `tab`, `enter` sobre una decisión, línea de tiempo, `esc` y vuelta al dashboard.

Si algo no se puede comprobar sin TTY, déjalo escrito en el informe como **no verificado**.

- [ ] **Step 3: Commit**

```bash
git add docs/local-development.md
git commit -m "Documentar con esmero cómo invocar el dashboard en Rust" -m "Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>"
```
