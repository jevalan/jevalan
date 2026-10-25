# Editor visual de flujos — banco de trabajo (primera entrega) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Abrir un `config/flows/*.yaml`, recorrer e inspeccionar su grafo, editar nodos y puertos con el teclado, validar en vivo con el parser real y guardar por parches sobre el texto original, sin publicar jamás el borrador.

**Architecture:** Un crate nuevo, `src/crates/jevalan-edit`, con el documento (texto original + `FlowDef` en curso), el parcheador, el grafo, el inspector, la pantalla y su bucle de terminal. El editor reutiliza `jevalan-flow` (el parser es la autoridad), `jevalan-events` y los widgets de pintura de `jevalan-tui` (`widgets::flow_graph`, `widgets::geometry`, `flow_layout`, `theme` y `live::spawn` para la telemetría). El daemon gana dos rutas que validan y ejecutan el borrador **en el sitio**, sin tocar su `Registry`.

**Tech Stack:** Rust (edición 2024, `rust-version.workspace = true`), `ratatui` 0.30 + `rataflow` 0.1 (por medio de `jevalan-tui`), `serde`/`serde_json`/`serde_yaml` 0.9, `axum` 0.8 en el daemon, `reqwest` 0.12 (con un runtime `tokio` de un solo hilo, como `src/crates/jevalan/src/hook.rs`), `clap` 4 en la CLI.

**Spec:** `docs/superpowers/specs/2026-10-10-flow-editor-design.md`

## Correcciones mínimas a la spec (leídas contra el código real)

La spec es el contrato y se ejecuta tal cual, salvo en estos seis puntos, donde el código real no permite cumplirla al pie de la letra. La corrección propuesta es la más pequeña que he encontrado; ninguna cambia el alcance ni el comportamiento prometido.

1. **El nombre del flujo tiene que viajar en el cuerpo de las dos rutas nuevas.** La sección 5 escribe `POST /v1/flows/validate` con `{ yaml }` y `POST /v1/flows/draft/run` con `{ yaml, input, transport, cassette? }`, pero `jevalan_flow::parse(name, yaml, backends, default_backend)` **exige** el nombre, y `validate` lo juzga (`FlowError::BadName`, y `passthrough` está reservado). Además la propia sección 5 pide que los eventos del borrador se distingan por `flow: "<nombre> (borrador)"`, de donde se deduce que el nombre se conoce. **Corrección:** ambos cuerpos llevan un campo `flow: String` (el tallo del fichero, que el editor ya tiene); el nombre se usa para `parse` y solo se sufija con `" (borrador)"` en los eventos, porque un nombre con paréntesis no pasa `valid_name`.
2. **La forma de la respuesta de `validate` no es la que usa hoy `GET /v1/flows`.** La sección 5 dice «la misma forma que ya usa `GET /v1/flows` para un flujo inválido —`{ ok: bool, flow?: <definición>, error? }`—», pero esa ruta devuelve hoy `{ "flows": {...}, "invalid": {...} }` ([`decide::flows`](../../src/crates/jevalan-daemon/src/decide.rs#L19-L21)). **Corrección:** se implementa la forma escrita en la spec (`{ok, flow?, error?}`) y **no se toca** `GET /v1/flows`; el veredicto de un flujo inválido viaja con HTTP 200 y `ok: false`, que es lo que el `ok` de la spec pide.
3. **`FlowGraph` no se puede reutilizar «tal cual» para seleccionar.** El pintor guarda su grafo en un campo privado, no expone la selección y **rehace** el grafo entero en `build()` cuando cambia el `Arc<Flow>` o el área ([`flow_graph.rs:188-230`](../../src/crates/jevalan-tui/src/widgets/flow_graph.rs#L188-L230)), así que una selección puesta desde fuera se perdería en el primer fotograma. **Corrección (aditiva, la sección 7 exige selección):** `FlowGraph` gana un campo `selected: Option<String>` y un método `select`, y `build()` los aplica; además se hacen públicos los dos constructores de identificadores que ya existían privados (`key` y `edge_id`).
4. **Un nodo inalcanzable no se dibuja.** `flow_layout::columns` solo recorre lo alcanzable desde `start` ([`flow_layout.rs:23-61`](../../src/crates/jevalan-tui/src/flow_layout.rs#L23-L61)), y `validate` garantiza la alcanzabilidad de todo flujo válido; el borrador, en cambio, **no** está validado: un nodo recién añadido, aún sin cablear, desaparecería del grafo y no habría forma de seleccionarlo para cablearlo. **Corrección (aditiva):** `columns` coloca los nodos inalcanzables en una columna propia al final. Para un flujo válido no hay ninguno, de modo que el dashboard no cambia.
5. **Los puertos que un tipo admite no son públicos.** El editor necesita ofrecer los puertos que un nodo puede cablear —incluidos los que aún no lo están— sin copiar las reglas de `validate` (D6). **Corrección (aditiva):** `jevalan_flow` publica `answer_ports(&NodeDef) -> Vec<String>`, que es exactamente la tabla que `validate` ya usa en privado para las preguntas de un `batch`; el editor le añade los puertos comunes.
6. **El guion manual no puede escribir en `config/flows/tool-risk-local.yaml`.** La sección 9 pide abrir ese fichero, cambiar un umbral y guardar; la sección 3 del encargo recuerda que ese flujo **sirve decisiones reales** a un plugin, y el vigilante de `config/flows/` recarga en caliente cuanto se guarda. **Corrección:** el guion edita una **copia** en el directorio temporal de la sesión y comprueba que `config/flows/` queda intacto; el banco (`lab check`, `lab offline`) se ejecuta después para probar que sigue en verde. Ninguna tarea de este plan escribe en `config/flows/`.

## Global Constraints

- **D1 — El YAML es el documento.** El editor abre `config/flows/*.yaml` tal cual y, al guardar, reescribe **solo** los nodos tocados: comentarios, orden y calibraciones de lo demás sobreviven.
- **D2 — El borrador no se publica.** El daemon valida y ejecuta el borrador sin meterlo en su `Registry` y sin emitir `FLOW_LOADED`. Ninguna tarea escribe en `config/flows/`.
- **D4 — Teclado primero, sin ratón.** El editor no habilita la captura del ratón.
- **D5 — Guardado manual**, con copia `.bak` y aviso si el fichero cambió por debajo. El guardado está **deshabilitado** mientras la validación dé error.
- **D6 — Validación con el parser real:** `jevalan_flow::parse` es la autoridad. El editor no copia sus comprobaciones; solo ofrece la tabla de puertos que la propia `validate` usa (`answer_ports`).
- **D7 — La medida del nodo editado no entra aquí**; la tercera entrega la traerá. En esta entrega el editor **no** llama a `POST /v1/flows/draft/run` (sección 10 de la spec): esa ruta nace con su prueba de integración.
- **Fuera de alcance:** nodos `call`/`ensemble`/árbitro, edición de `config/capabilities/*.yaml`, ratón, deshacer multi-nivel (el deshacer se limita al campo en edición), editor web.
- **Versiones y convenciones:** edición 2024 y `rust-version.workspace = true` heredados del workspace; los crates nuevos usan dependencias por ruta como los vecinos, y `members = ["src/crates/*"]` ya los recoge (no hay que tocar el `Cargo.toml` raíz).
- **Idioma:** comentarios, textos del plan y mensajes de commit en español ceremonioso, el registro del repositorio; los identificadores siguen el idioma del código vecino (español en el editor: `Documento`, `Borrador`, `Parche`, `guardar`).
- **Comandos:** en una sesión de agente confinada, antepóngase a la primera orden de cada tarea `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'` (véase [local-development.md](../../local-development.md)); el `target/` del repositorio no es escribible por procesos hijos confinados. Los pasos de **commit** los ejecuta quien tenga el repositorio en escritura; `cargo fmt` y `git` son procesos hijos y fallan bajo el sandbox.
- **Verificación de cierre del repositorio** (tras la última tarea): `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run -p jevalan -- lab check --lab-dir lab --config config/lab/config.yaml` y `cargo run -p jevalan -- lab offline --lab-dir lab --config config/lab/config.yaml`, todos en verde.

## Review Focus

Las cinco cosas que la spec da por supuestas y que más probablemente muerdan a quien use este software. Cada una tiene su prueba en la tarea que posee el código.

1. **Un fichero con finales de línea CRLF** (este repositorio se desarrolla en Windows, y basta que alguien abra un flujo con otro editor) debe seguir siendo CRLF tras el parche: las líneas intactas byte a byte, y las nuevas con el mismo final de línea. La expectativa razonable de quien guarda es que el editor no le reescriba el fichero entero.
2. **Un nodo escrito en una sola línea** (`  risks: { type: noul, instructions: "x" }`) no debe corromperse a ciegas: el parcheador no lo reconoce como tramo y el guardado se niega **nombrándolo**, en vez de cortar dentro de un valor entrecomillado.
3. **El fichero cambió por debajo y además hay cambios propios** no debe perder trabajo ni pisar la mano ajena: no se escribe nada, se ofrece recargar o guardar como `<nombre>.editado.yaml`, y el original queda intacto.
4. **Un nodo recién añadido, aún sin cablear** (inalcanzable desde `start`) debe tener su columna en el grafo y ser alcanzable con las flechas, para poder cablearlo; no puede desaparecer de la pantalla ni romper la disposición.
5. **Un YAML que no parsea, o vacío** debe abrir el editor en solo lectura con el error en la banda inferior, sin pánico y sin pintar un grafo fantasma.

## Estructura de ficheros

| Fichero | Responsabilidad | Tarea |
|---|---|---|
| `src/crates/jevalan-daemon/src/draft.rs` (nuevo) | Las dos rutas del borrador: validar y ejecutar sin publicar | 1, 2 |
| `src/crates/jevalan-daemon/src/lib.rs` (modificado) | `pub mod draft` y las dos rutas nuevas | 1, 2 |
| `src/crates/jevalan-daemon/tests/draft.rs` (nuevo) | Pruebas de integración de las dos rutas contra un daemon de pruebas | 1, 2 |
| `src/crates/jevalan-daemon/tests/common/mod.rs` (modificado) | `start_with_flows_and` (catálogo a medida), `connect` y `next_json` compartidos | 1, 2 |
| `src/crates/jevalan-edit/Cargo.toml`, `src/lib.rs` (nuevos) | El crate del editor y su superficie pública | 3 |
| `src/crates/jevalan-edit/src/patch.rs` (nuevo) | Tramos de nodo y aplicación de parches: el guardado fiel a D1 | 3 |
| `src/crates/jevalan-edit/src/documento.rs` (nuevo) | Texto original, `FlowDef` en curso, huella, guardado atómico y `.bak` | 4 |
| `src/crates/jevalan-tui/src/widgets/flow_graph.rs` (modificado) | `caja`, `arista` y `select`: la selección que la sección 7 exige | 5 |
| `src/crates/jevalan-tui/src/flow_layout.rs` (modificado) | Columna propia para los nodos inalcanzables del borrador | 5 |
| `src/crates/jevalan-edit/src/grafo.rs` (nuevo) | Flujo de dibujo, paradas del cursor y puertos de cada tipo | 5 |
| `src/crates/jevalan-flow/src/validate.rs`, `src/lib.rs` (modificados) | `answer_ports` público, sin duplicar reglas | 5 |
| `src/crates/jevalan-edit/src/inspector.rs` (nuevo) | Las filas editables de un nodo y el campo en edición | 6 |
| `src/crates/jevalan-edit/src/edicion.rs` (nuevo) | `Borrador`: campos, opciones, nodos, puertos, validación y cliente del daemon | 6, 7, 9 |
| `src/crates/jevalan-edit/src/telemetria.rs` (nuevo) | El bus `/events` y el último evento del flujo publicado | 8 |
| `src/crates/jevalan-edit/src/daemon.rs` (nuevo) | Cliente de `/v1/flows/validate`, con el parser local como caída | 9 |
| `src/crates/jevalan-edit/src/vista.rs` (nuevo) | Cabecera, grafo, inspector, banda inferior y menú de una línea | 10, 11 |
| `src/crates/jevalan-edit/src/app.rs`, `src/run.rs` (nuevos) | Estado, foco, teclado, confirmaciones y bucle de terminal | 10, 11 |
| `src/crates/jevalan/src/edit.rs` (nuevo), `src/main.rs`, `Cargo.toml` (modificados) | El subcomando `jevalan edit` | 12 |
| `docs/local-development.md` (modificado) | Tabla de rutas (tarea 1), rutas de borrador (tarea 2), sección del editor y guion manual (tarea 12) | 1, 2, 12 |

---

### Task 1: `POST /v1/flows/validate`, el parser real sin tocar el registro

**Files:**
- Create: `src/crates/jevalan-daemon/src/draft.rs`
- Modify: `src/crates/jevalan-daemon/src/lib.rs` (módulo y ruta, líneas 2-16 y 69-82)
- Modify: `src/crates/jevalan-daemon/tests/common/mod.rs` (helper `start_with_flows_and`, líneas 190-204)
- Test: `src/crates/jevalan-daemon/tests/draft.rs`
- Modify: `docs/local-development.md` (tabla de rutas, líneas 143-155)

**Interfaces:**
- Consumes: `jevalan_flow::parse(name, yaml, backends, default_backend) -> Result<Flow, FlowError>`; `AppState.cfg` (`Config::backends`, `Config::default_backend`); `proxy::error_response(StatusCode, &str) -> Response`; `AppState.flows` (`Registry::list()`).
- Produces: `jevalan_daemon::draft::validate(State<AppState>, Bytes) -> Response`, ruta `POST /v1/flows/validate`, y el cuerpo `{ flow: String, yaml: String }`. Respuesta `{"ok": true, "flow": <Flow>}` o `{"ok": false, "error": "<mensaje del FlowError>"}`, ambas con HTTP 200. Además, y para las dos tareas de daemon: `common::start_with_flows_and(backend: &str, names: &[&str], dir: &TempDir) -> String`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-daemon/tests/draft.rs
mod common;

use common::{TempDir, start_with_flows_and, scripted_backend};
use serde_json::{Value, json};

/// El flujo local de `tool.risk`, tal cual se sirve: cuatro riesgos en un `batch` y reglas `route`.
const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

/// POST con cuerpo JSON; devuelve el estado y la respuesta ya leída.
async fn post(daemon: &str, ruta: &str, cuerpo: Value) -> (u16, Value) {
    let respuesta = reqwest::Client::new().post(format!("{daemon}{ruta}")).json(&cuerpo).send().await.unwrap();
    let estado = respuesta.status().as_u16();
    (estado, respuesta.json().await.unwrap())
}

#[tokio::test]
async fn validate_accepts_a_good_flow_and_names_the_error_of_a_broken_one() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (estado, bueno) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": LOCAL })).await;
    assert_eq!(estado, 200);
    assert_eq!(bueno["ok"], true);
    assert_eq!(bueno["flow"]["name"], "tool-risk-local");
    assert_eq!(bueno["flow"]["nodes"]["risks"]["questions"].as_object().unwrap().len(), 4);

    // Una expresión CEL cortada: el error ha de ser el del parser, y ha de nombrar la regla.
    let roto = LOCAL.replace("answers.risks.destructive >= 0.85", "answers.risks.destructive >");
    let (estado, malo) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": &roto })).await;
    assert_eq!(estado, 200);
    assert_eq!(malo["ok"], false);
    assert!(malo["error"].as_str().unwrap().contains("risks.route"), "{}", malo["error"]);
    assert!(malo.get("flow").is_none());
}

#[tokio::test]
async fn validate_never_touches_the_registry() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (_, bueno) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": LOCAL })).await;
    assert_eq!(bueno["ok"], true);

    // El flujo es válido, y aun así no se publica: el registro sigue vacío y nada emite FLOW_LOADED.
    let listado: Value = reqwest::get(format!("{daemon}/v1/flows")).await.unwrap().json().await.unwrap();
    assert!(listado["flows"].as_object().unwrap().is_empty(), "{listado}");
    assert!(listado["invalid"].as_object().unwrap().is_empty(), "{listado}");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'; cargo test -p jevalan-daemon --test draft`
Expected: FAIL de compilación: `unresolved import common::start_with_flows_and` (la ruta `/v1/flows/validate` aún no existe; el test tampoco compila).

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-daemon/src/draft.rs
//! Borradores del editor: validar y ejecutar un flujo que no entra en el registro.

use crate::AppState;
use crate::bus::new_trace_id;
use crate::flowrun::run_flow;
use crate::hub::transport::{Io, Recordings, Transport};
use crate::proxy::error_response;
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use jevalan_flow::{Flow, parse};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, PoisonError};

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
```

```rust
// src/crates/jevalan-daemon/src/lib.rs — junto a los demás módulos
pub mod draft;

// src/crates/jevalan-daemon/src/lib.rs — en `router`, tras la ruta de `/v1/flows`
        .route("/v1/flows/validate", post(draft::validate))
```

```rust
// src/crates/jevalan-daemon/tests/common/mod.rs — sustituye a `start_with_flows`
/// Daemon con los flujos de `dir` cargados y vigilados, y el catálogo de backends que se le diga;
/// todos apuntan a `backend`. El primero de `names` es el backend por defecto.
pub async fn start_with_flows_and(backend: &str, names: &[&str], dir: &TempDir) -> String {
    let backends: Vec<(&str, &str, Option<&str>)> = names.iter().map(|n| (*n, backend, None)).collect();
    let mut cfg = cfg_with(&backends, None);
    cfg.flows_dir = dir.0.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = AppState::new(cfg);
    let watcher = state.load_flows().unwrap();
    tokio::spawn(async move {
        let _watcher = watcher;
        axum::serve(listener, router(state)).await
    });
    format!("http://{addr}")
}

/// Daemon con los flujos de `dir` cargados y vigilados; ambos backends de los ejemplos apuntan a `backend`.
pub async fn start_with_flows(backend: &str, dir: &TempDir) -> String {
    start_with_flows_and(backend, &["ollama", "typesafe", "openrouter"], dir).await
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-daemon --test draft`
Expected: PASS — `test result: ok. 2 passed`.

- [ ] **Step 5: Run the daemon suite to prove nothing else moved**

Run: `cargo test -p jevalan-daemon`
Expected: PASS — toda la suite del daemon en verde (los tests de `flows.rs` siguen usando `start_with_flows`, que ahora delega en el helper nuevo con el mismo orden de backends).

- [ ] **Step 6: Document the route**

En `docs/local-development.md`, tabla de rutas (líneas 143-155), añade entre `GET /v1/flows` y `POST /v1/hub`:

```markdown
| `POST /v1/flows/validate` | Validates a flow text without publishing it: `{flow, yaml}` → `{ok, flow?}` or `{ok: false, error}` |
```

- [ ] **Step 7: Commit**

```bash
git add src/crates/jevalan-daemon/src/draft.rs src/crates/jevalan-daemon/src/lib.rs src/crates/jevalan-daemon/tests/draft.rs src/crates/jevalan-daemon/tests/common/mod.rs docs/local-development.md
git commit -m "feat(daemon): validar un borrador de flujo sin publicarlo"
```

### Task 2: `POST /v1/flows/draft/run`, la medida que no publica

**Files:**
- Modify: `src/crates/jevalan-daemon/src/draft.rs`
- Modify: `src/crates/jevalan-daemon/src/lib.rs` (ruta nueva)
- Modify: `src/crates/jevalan-daemon/tests/common/mod.rs` (helpers `connect` y `next_json`)
- Modify: `src/crates/jevalan-daemon/tests/flows.rs` (usa los helpers compartidos, líneas 28-41)
- Test: `src/crates/jevalan-daemon/tests/draft.rs`
- Modify: `docs/local-development.md` (tabla de rutas y una nota en la sección `Flows`)

**Interfaces:**
- Consumes: `draft::leer` (tarea 1); `flowrun::run_flow(&AppState, name: &str, &Flow, &Value, &Tracer, &Io<'_>) -> Ran`; `flowrun::{Ran, Finish}`; `hub::transport::{Transport, Recordings, Io}`; `bus::{new_trace_id, Tracer}`; `common::{connect, next_json, answers, say}`.
- Produces: `jevalan_daemon::draft::draft_run(State<AppState>, Bytes) -> Response`, ruta `POST /v1/flows/draft/run`, cuerpo `{ flow: String, yaml: String, input: Value, transport: "live"|"replay"|"record", cassette?: Recordings }`. Respuesta 200 `{flow, outcome, data?, trace_id, path, confidence}`; 502 `{error, flow, trace_id, path}`; 422 `{error, flow}` si el borrador no valida; 400 si el JSON o el transporte no valen. Con `transport: "record"`, añade `cassette`. Los eventos del borrador firman con `flow: "<nombre> (borrador)"` y **nunca** hay `FLOW_LOADED`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-daemon/tests/draft.rs — añade arriba lo que falte del `use`
use common::{TempDir, answers, connect, next_json, say, scripted_backend, start_with_flows_and};
use std::time::Duration;

/// Una entrada que pasa las dos reglas fijas y llega al nodo `batch`.
fn entrada() -> Value {
    json!({ "tool_name": "Bash", "tool_input": { "command": "ls -la" } })
}

/// Grabaciones de un `batch`: una por pregunta, con la clave completa `"risks.<pregunta>"`.
fn cassette(p: [f64; 4]) -> Value {
    let claves = ["destructive", "exfiltration", "privilege", "secret_exposure"];
    Value::Object(
        claves
            .into_iter()
            .zip(p)
            .map(|(clave, p)| {
                let completa = format!("risks.{clave}");
                (
                    completa.clone(),
                    json!({
                        "status": 200,
                        "body": { "answers": { (completa.clone()): { "type": "noul", "noul": p, "confidence": 0.9 } } }
                    }),
                )
            })
            .collect(),
    )
}

#[tokio::test]
async fn draft_run_walks_the_borrador_and_leaves_the_registry_untouched() {
    let (backend, guion) = scripted_backend().await;
    say(
        &guion,
        "risks",
        200,
        answers(&[
            ("risks.destructive", "noul", json!(0.9), 0.9),
            ("risks.exfiltration", "noul", json!(0.1), 0.9),
            ("risks.privilege", "noul", json!(0.1), 0.9),
            ("risks.secret_exposure", "noul", json!(0.1), 0.9),
        ]),
    );
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (estado, ran) = post(
        &daemon,
        "/v1/flows/draft/run",
        json!({ "flow": "tool-risk-local", "yaml": LOCAL, "input": entrada(), "transport": "live" }),
    )
    .await;

    assert_eq!(estado, 200);
    assert_eq!(ran["flow"], "tool-risk-local");
    // La salida `deny` de este flujo declara `outcome: ok` con `verdict: deny` en sus datos.
    assert_eq!((ran["outcome"].as_str(), ran["data"]["verdict"].as_str()), (Some("ok"), Some("deny")));
    // El camino: las dos reglas fijas y el nodo `batch`, que enruta a `deny`.
    assert_eq!(
        ran["path"].as_array().unwrap().iter().map(|p| p["node"].as_str().unwrap()).collect::<Vec<_>>(),
        ["rm_root", "pipe_sh", "risks"]
    );
    assert_eq!(ran["path"][2]["port"], "deny");
    assert!(ran["confidence"].as_f64().is_some(), "la confianza de la ejecución viaja: {ran}");

    let listado: Value = reqwest::get(format!("{daemon}/v1/flows")).await.unwrap().json().await.unwrap();
    assert!(listado["flows"].as_object().unwrap().is_empty(), "{listado}");
}

#[tokio::test]
async fn draft_run_marks_its_events_as_borrador_and_never_emits_flow_loaded() {
    let (backend, guion) = scripted_backend().await;
    say(
        &guion,
        "risks",
        200,
        answers(&[
            ("risks.destructive", "noul", json!(0.1), 0.9),
            ("risks.exfiltration", "noul", json!(0.1), 0.9),
            ("risks.privilege", "noul", json!(0.1), 0.9),
            ("risks.secret_exposure", "noul", json!(0.1), 0.9),
        ]),
    );
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let mut ws = connect(&daemon).await;
    assert_eq!(next_json(&mut ws).await["type"], "BACKENDS");

    let (estado, _) = post(
        &daemon,
        "/v1/flows/draft/run",
        json!({ "flow": "tool-risk-local", "yaml": LOCAL, "input": entrada(), "transport": "live" }),
    )
    .await;
    assert_eq!(estado, 200);

    let mut tipos = Vec::new();
    let mut flujos = Vec::new();
    loop {
        let evento = next_json(&mut ws).await;
        tipos.push(evento["type"].as_str().unwrap_or_default().to_string());
        if let Some(f) = evento["payload"]["flow"].as_str() {
            flujos.push(f.to_string());
        }
        if evento["type"] == "DECISION_MADE" {
            break;
        }
    }
    assert!(!tipos.contains(&"FLOW_LOADED".to_string()), "{tipos:?}");
    assert!(flujos.iter().all(|f| f.ends_with(" (borrador)")), "{flujos:?}");
    assert!(flujos.iter().any(|f| f == "tool-risk-local (borrador)"), "{flujos:?}");
}

#[tokio::test]
async fn draft_run_replays_a_cassette_without_touching_a_backend() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (estado, ran) = post(
        &daemon,
        "/v1/flows/draft/run",
        json!({
            "flow": "tool-risk-local", "yaml": LOCAL, "input": entrada(), "transport": "replay",
            "cassette": cassette([0.1, 0.1, 0.1, 0.1]),
        }),
    )
    .await;

    assert_eq!(estado, 200);
    assert_eq!(ran["data"]["verdict"], "allow");
    assert_eq!(ran["path"][2]["answer"]["destructive"], 0.1);
}

#[tokio::test]
async fn draft_run_refuses_an_unknown_transport_and_an_invalid_draft() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (estado, malo) = post(
        &daemon,
        "/v1/flows/draft/run",
        json!({ "flow": "tool-risk-local", "yaml": LOCAL, "input": entrada(), "transport": "telepatía" }),
    )
    .await;
    assert_eq!(estado, 400);
    assert!(malo["error"].as_str().unwrap().contains("transporte desconocido"), "{malo}");

    let roto = LOCAL.replace("type: batch", "type: batalla");
    let (estado, malo) = post(
        &daemon,
        "/v1/flows/draft/run",
        json!({ "flow": "tool-risk-local", "yaml": roto, "input": entrada(), "transport": "live" }),
    )
    .await;
    assert_eq!(estado, 422);
    assert!(malo["error"].as_str().unwrap().contains("batalla"), "{malo}");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-daemon --test draft`
Expected: FAIL de compilación: `no function or associated item named 'next_json' found` / la ruta `/v1/flows/draft/run` devuelve 404 y las aserciones no llegan a correr.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-daemon/tests/common/mod.rs — al final, compartido con `flows.rs`
use futures_util::StreamExt;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

/// Conexión al bus de eventos del daemon de pruebas.
pub async fn connect(
    daemon: &str,
) -> impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin {
    connect_async(format!("ws://{}/events", daemon.trim_start_matches("http://"))).await.unwrap().0
}

/// El siguiente evento del bus, ya leído como JSON; falla si no llega en tres segundos.
pub async fn next_json<S>(ws: &mut S) -> serde_json::Value
where
    S: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let siguiente = tokio::time::timeout(Duration::from_secs(3), ws.next()).await.expect("sin evento a tiempo");
    let Message::Text(texto) = siguiente.unwrap().unwrap() else { panic!("se esperaba texto") };
    serde_json::from_str(&texto).unwrap()
}
```

```rust
// src/crates/jevalan-daemon/tests/flows.rs — borra `connect` y `next_json` locales y trae los compartidos
use common::{GUARD, ROUTE, TempDir, answer, connect, eventually, next_json, say, scripted_backend, start_with_flows};
use futures_util::StreamExt;
use serde_json::{Value, json};
```

```rust
// src/crates/jevalan-daemon/src/draft.rs — añade `use` y la ruta
use crate::flowrun::Finish;
use crate::bus::Tracer;
use std::sync::{Arc, Mutex, PoisonError};

/// Cuerpo de `POST /v1/flows/draft/run`.
#[derive(Deserialize)]
struct Draft {
    /// Nombre del flujo, que solo firma los eventos; el registro no lo ve.
    flow: String,
    yaml: String,
    /// La entrada del flujo, con la misma forma que la de `POST /v1/hub` para `tool.risk`.
    input: Value,
    /// `live`, `replay` o `record`.
    transport: String,
    /// Grabaciones para `replay` (clave: el nodo, o `"<nodo>.<pregunta>"` en un `batch`).
    #[serde(default)]
    cassette: Option<Recordings>,
}

/// El nombre con el que un borrador firma sus eventos: así la TUI no cree que el flujo cambió.
fn borrador(flow: &str) -> String {
    format!("{flow} (borrador)")
}

/// `POST /v1/flows/draft/run`: ejecuta el borrador una vez, sin publicarlo.
pub async fn draft_run(State(state): State<AppState>, body: Bytes) -> Response {
    let req: Draft = match serde_json::from_slice(&body) {
        Ok(req) => req,
        Err(e) => return error_response(StatusCode::BAD_REQUEST, &format!("JSON inválido: {e}")),
    };
    let flow = match leer(&state, &req.flow, &req.yaml) {
        Ok(flow) => Arc::new(flow),
        Err(reason) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": reason, "flow": req.flow })))
                .into_response();
        }
    };
    // El transporte se elige antes de gastar nada: un nombre desconocido no llega al motor.
    let grabado = Arc::new(Mutex::new(Recordings::new()));
    let transport = match req.transport.as_str() {
        "live" => Transport::Live,
        "replay" => Transport::Replay(Arc::new(req.cassette.clone().unwrap_or_default())),
        "record" => Transport::Record(grabado.clone()),
        otro => return error_response(StatusCode::BAD_REQUEST, &format!("transporte desconocido: {otro}")),
    };
    let tracer = state.bus.tracer(new_trace_id());
    let io = Io::new(&transport);
    let ran = run_flow(&state, &borrador(&req.flow), &flow, &req.input, &tracer, &io).await;
    let (estado, mut respuesta) = match ran.finish {
        Finish::Done { outcome, data } => {
            let mut respuesta =
                json!({ "flow": req.flow, "outcome": outcome, "trace_id": tracer.trace_id(), "path": ran.path });
            if let Some(data) = data {
                respuesta["data"] = data;
            }
            (StatusCode::OK, respuesta)
        }
        Finish::Failed { message } => {
            let respuesta =
                json!({ "error": message, "flow": req.flow, "trace_id": tracer.trace_id(), "path": ran.path });
            (StatusCode::BAD_GATEWAY, respuesta)
        }
    };
    // La confianza del borrador es la del último nodo que respondió; `null` si ninguno lo hizo.
    respuesta["confidence"] = json!(io.measured().2);
    if req.transport == "record" {
        respuesta["cassette"] = json!(grabado.lock().unwrap_or_else(PoisonError::into_inner).clone());
    }
    (estado, Json(respuesta)).into_response()
}
```

```rust
// src/crates/jevalan-daemon/src/lib.rs — en `router`, junto a la anterior
        .route("/v1/flows/draft/run", post(draft::draft_run))
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-daemon --test draft`
Expected: PASS — `test result: ok. 6 passed`.

- [ ] **Step 5: Run the whole daemon suite**

Run: `cargo test -p jevalan-daemon`
Expected: PASS — incluidas las pruebas de `flows.rs` con los helpers compartidos.

- [ ] **Step 6: Document the route**

En `docs/local-development.md`: añade a la tabla de rutas, tras la de `validate`:

```markdown
| `POST /v1/flows/draft/run` | Runs a flow text once without publishing it: `{flow, yaml, input, transport, cassette?}` → the `Ran` (`outcome`, `path`, `confidence`) |
```

Y al final de la sección `## Flows`, tras el párrafo del vigilante:

```markdown
A draft never enters the registry: `POST /v1/flows/validate` and `POST /v1/flows/draft/run` parse the
text with the same `jevalan_flow::parse` and the daemon's backend catalogue, and run it with the same
`Run` and `hub::execute` path, but nothing is published and no `FLOW_LOADED` is emitted. The events of
a draft sign as `flow: "<name> (borrador)"` so the dashboard never mistakes them for a reload. This is
what lets the visual editor (`jevalan edit`) measure a work-in-progress flow without putting the one
serving `tool.risk` at risk.
```

- [ ] **Step 7: Commit**

```bash
git add src/crates/jevalan-daemon/src/draft.rs src/crates/jevalan-daemon/src/lib.rs src/crates/jevalan-daemon/tests/draft.rs src/crates/jevalan-daemon/tests/flows.rs src/crates/jevalan-daemon/tests/common/mod.rs docs/local-development.md
git commit -m "feat(daemon): ejecutar el borrador de un flujo sin publicarlo"
```

### Task 3: El crate del editor y el parcheador

**Files:**
- Create: `src/crates/jevalan-edit/Cargo.toml`
- Create: `src/crates/jevalan-edit/src/lib.rs`
- Create: `src/crates/jevalan-edit/src/patch.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/patch.rs`

**Interfaces:**
- Consumes: `jevalan_flow::NodeDef`; `serde_yaml::to_string(&NodeDef)`; `jevalan_flow::parse` y `validate` (solo en las pruebas).
- Produces: el crate `jevalan-edit` y, en `patch`: `Tramo { inicio: usize, fin: usize }` con `rango() -> Range<usize>`; `Parche::{ Sustituir { nombre: String, lineas: Vec<String> }, Borrar { nombre: String }, Insertar { nombre: String, lineas: Vec<String> } }`; `tramos(lineas: &[&str]) -> Vec<(String, Tramo)>`; `bloque(nombre: &str, def: &NodeDef) -> Vec<String>`; `aplicar(texto: &str, parches: &[Parche]) -> (String, Vec<String>)`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-edit/src/patch.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_flow::{FlowDef, NodeDef, parse, validate};

    /// El flujo real, con sus comentarios de calibración, como texto de trabajo.
    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");
    const BACKENDS: [&str; 1] = ["kev"];

    fn def(yaml: &str) -> FlowDef {
        serde_yaml::from_str(yaml).unwrap_or_else(|e| panic!("{e}"))
    }

    /// El parche que arma `Documento` para un nodo tocado.
    fn parche(nombre: &str, d: &NodeDef) -> Parche {
        Parche::Sustituir { nombre: nombre.into(), lineas: bloque(nombre, d) }
    }

    #[test]
    fn los_comentarios_y_el_orden_sobreviven_al_parche() {
        let mut d = def(LOCAL);
        let when = d.nodes["risks"].route[1].when.replace("0.55", "0.6");
        d.nodes.get_mut("risks").unwrap().route[1].when = when;
        let nuevo = aplicar(LOCAL, &[parche("risks", &d.nodes["risks"])]).0;

        // Lo que D1 protege: la cabecera escrita a mano.
        assert!(nuevo.contains("# tool.risk servido en local (Kev o Laya)"), "{nuevo}");
        assert!(nuevo.contains("# Réplica sobria de Toolgate"), "{nuevo}");
        assert!(nuevo.contains("0.55 → ask, 0.85 → deny"), "la calibración del comentario sigue: {nuevo}");
        // El cambio está, y el valor viejo ya no se codea.
        assert!(nuevo.contains(">= 0.6"), "{nuevo}");
        assert!(!nuevo.contains(">= 0.55"), "{nuevo}");
        // Los nodos que no se tocan quedan byte a byte, con sus comillas raras.
        assert!(nuevo.contains(r#"has(input.tool_input.command) && input.tool_input.command.matches(r"rm\s+-"#), "{nuevo}");
        assert!(nuevo.contains("source: fail-mode"), "las salidas siguen: {nuevo}");
        // El límite de D1, escrito para que nadie se llame a engaño: los comentarios de dentro del
        // nodo tocado se van con él, porque su tramo entero se sustituye.
        assert!(!nuevo.contains("# Gana la primera que sea verdadera"), "{nuevo}");

        // Y el texto vuelve a parsear al mismo `Flow` que el `FlowDef` en curso, que es la prueba de D1.
        let leido = parse("tool-risk-local", &nuevo, &BACKENDS, "kev").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(leido, validate("tool-risk-local", d, &BACKENDS, "kev").unwrap());
    }

    #[test]
    fn el_texto_parcheado_conserva_crlf() {
        let crlf = LOCAL.replace('\n', "\r\n");
        let mut d = def(&crlf);
        d.nodes.get_mut("risks").unwrap().questions.get_mut("privilege").unwrap().instructions = "Otra pregunta".into();
        let nuevo = aplicar(&crlf, &[parche("risks", &d.nodes["risks"])]).0;

        // Ninguna línea suelta: el fichero sigue siendo CRLF de la primera a la última.
        assert!(nuevo.split('\n').filter(|l| !l.is_empty()).all(|l| l.ends_with('\r')), "{nuevo}");
        let leido: FlowDef = serde_yaml::from_str(&nuevo).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(leido, d);
    }

    #[test]
    fn un_nodo_en_linea_no_se_parchea_a_ciegas() {
        let texto = "start: a\nnodes:\n  a: { type: noul, instructions: \"¿Rompe algo?\", out: { \"true\": b, \"false\": b } }\noutputs:\n  b: { outcome: ok }\n";
        let d = def(texto);
        let (nuevo, perdidos) = aplicar(texto, &[parche("a", &d.nodes["a"])]);
        assert_eq!(perdidos, ["a"], "un nodo en línea no se reconoce, y se dice cuál");
        assert_eq!(nuevo, texto, "y el texto queda intacto: {nuevo}");
    }

    #[test]
    fn solo_se_reescribe_el_nodo_nombrado() {
        let texto = "# los risks viejos, ya no se usan\nstart: risk\nnodes:\n  risk:\n    type: noul\n    instructions: \"x\"\n    out: { \"true\": risks, \"false\": risks }\n  # ojo: risks es el nodo delicado\n  risks:\n    type: noul\n    instructions: \"y\"\n    out: { \"true\": allow, \"false\": allow }\noutputs:\n  allow: { outcome: ok }\n";
        let mut d = def(texto);
        d.nodes.get_mut("risks").unwrap().instructions = "y, editada".into();
        let nuevo = aplicar(texto, &[parche("risks", &d.nodes["risks"])]).0;

        // El comentario que nombra `risks` sigue donde estaba, y `risk` no se ha rozado.
        assert!(nuevo.contains("# los risks viejos, ya no se usan"), "{nuevo}");
        assert!(nuevo.contains("  # ojo: risks es el nodo delicado"), "el comentario del nodo vecino se queda con él: {nuevo}");
        assert!(nuevo.contains("    instructions: \"x\""), "el otro nodo, intacto: {nuevo}");
        assert!(nuevo.contains("y, editada"), "{nuevo}");
        let leido: FlowDef = serde_yaml::from_str(&nuevo).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(leido, d);
    }

    #[test]
    fn los_nodos_nuevos_van_tras_el_ultimo_y_los_borrados_desaparecen() {
        let texto = "start: a\nnodes:\n  a:\n    type: noul\n    instructions: \"x\"\n    out: { \"true\": b, \"false\": b }\n  b:\n    type: noul\n    instructions: \"y\"\n    out: { \"true\": ok, \"false\": ok }\noutputs:\n  ok: { outcome: ok }\n";
        let d = def(texto);
        let mut nuevo_b = d.nodes["b"].clone();
        nuevo_b.instructions = "y, la nueva".into();
        let (nuevo, perdidos) = aplicar(
            texto,
            &[Parche::Borrar { nombre: "a".into() }, Parche::Insertar { nombre: "c".into(), lineas: bloque("c", &nuevo_b) }],
        );

        assert!(perdidos.is_empty(), "{perdidos:?}");
        assert!(!nuevo.contains("  a:"), "el borrado se lleva su tramo: {nuevo}");
        let (pos_c, pos_salidas) = (nuevo.find("  c:").unwrap(), nuevo.find("outputs:").unwrap());
        assert!(nuevo.find("  b:").unwrap() < pos_c && pos_c < pos_salidas, "el nuevo va tras el último nodo: {nuevo}");
        let leido: FlowDef = serde_yaml::from_str(&nuevo).unwrap();
        assert!(leido.nodes.contains_key("c") && !leido.nodes.contains_key("a"));
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'; cargo test -p jevalan-edit patch::`
Expected: FAIL de compilación: `failed to load manifest for workspace member src/crates/jevalan-edit` (el crate aún no existe).

- [ ] **Step 3: Write the crate and the patcher**

```toml
# src/crates/jevalan-edit/Cargo.toml
[package]
name = "jevalan-edit"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true

[dependencies]
jevalan-events.workspace = true
jevalan-flow = { path = "../jevalan-flow" }
# Los widgets de pintura, el tema, `flow_layout` y la fuente en vivo: se reutilizan, no se copian.
jevalan-tui = { path = "../jevalan-tui" }
ratatui = "0.30"
serde.workspace = true
serde_json.workspace = true
serde_yaml = "0.9"
# Para hablar con el daemon con un runtime propio, como hace `src/crates/jevalan/src/hook.rs`.
tokio = { version = "1", features = ["rt", "net", "time"] }
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json"] }
```

```rust
// src/crates/jevalan-edit/src/lib.rs
//! Editor visual de flujos: el documento, el parcheador, el grafo, el inspector y su pantalla.

pub mod patch;
```

```rust
// src/crates/jevalan-edit/src/patch.rs
//! Parcheador: reescribe en el texto original solo los nodos tocados, respetando comentarios y orden.

use jevalan_flow::NodeDef;
use std::collections::BTreeMap;
use std::ops::Range;

/// Tramo de líneas que ocupa un nodo dentro del bloque `nodes:`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tramo {
    /// Línea del encabezado `  <nodo>:`.
    pub inicio: usize,
    /// Primera línea que ya no pertenece al nodo.
    pub fin: usize,
}

impl Tramo {
    pub fn rango(&self) -> Range<usize> {
        self.inicio..self.fin
    }
}

/// Lo que hay que reescribir en el texto. Un parche por nodo, y como mucho uno de cada clase.
#[derive(Debug, Clone, PartialEq)]
pub enum Parche {
    /// Sustituye el tramo del nodo por su bloque serializado.
    Sustituir { nombre: String, lineas: Vec<String> },
    /// Borra el tramo del nodo, con los comentarios que cuelgan de él.
    Borrar { nombre: String },
    /// Inserta el bloque al final del bloque `nodes:`.
    Insertar { nombre: String, lineas: Vec<String> },
}

/// Espacios iniciales de una línea.
fn sangria(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

fn es_comentario(l: &str) -> bool {
    l.trim_start().starts_with('#')
}

/// Línea propia del nivel raíz: sin sangría y con contenido (una clave como `outputs:`).
fn es_raiz(l: &str) -> bool {
    !l.trim().is_empty() && !es_comentario(l) && sangria(l) == 0
}

/// Nombre del nodo si la línea es un encabezado del bloque `nodes:`: dos espacios y dos puntos.
/// Un nodo escrito en línea (`  a: { type: noul, ... }`) no es un encabezado: no se reconoce, y el
/// que lo pida se quedará sin tramo antes que cortar dentro de un valor.
fn nombre_de_nodo(l: &str) -> Option<String> {
    let resto = l.strip_prefix("  ")?;
    if resto.starts_with(' ') || es_comentario(l) {
        return None;
    }
    let (nombre, cola) = resto.split_once(':')?;
    let (nombre, cola) = (nombre.trim(), cola.trim());
    let es_encabezado = !nombre.is_empty() && (cola.is_empty() || cola.starts_with('#'));
    es_encabezado.then(|| nombre.trim_matches('"').to_string())
}

/// Primera línea del bloque `nodes:` y primera que ya no le pertenece.
fn bloque_nodes(lineas: &[&str]) -> Option<(usize, usize)> {
    let cabecera = lineas.iter().position(|l| l.trim_end() == "nodes:")?;
    let vacia_final = lineas.last().is_some_and(|l| l.is_empty());
    let fin = (cabecera + 1..lineas.len())
        .find(|i| es_raiz(lineas[*i]))
        .unwrap_or(lineas.len().saturating_sub(usize::from(vacia_final)));
    Some((cabecera + 1, fin))
}

/// Recorta del final del tramo las líneas en blanco y los comentarios del nivel del encabezado: son
/// del nodo siguiente, no de este.
fn recorta_cola(lineas: &[&str], inicio: usize, fin: usize) -> usize {
    let mut fin = fin;
    while fin > inicio {
        let anterior = lineas[fin - 1];
        if anterior.trim().is_empty() || (es_comentario(anterior) && sangria(anterior) <= 2) {
            fin -= 1;
        } else {
            break;
        }
    }
    fin
}

/// El tramo de cada nodo del bloque `nodes:`, en el orden en que aparecen.
pub fn tramos(lineas: &[&str]) -> Vec<(String, Tramo)> {
    let Some((inicio, fin)) = bloque_nodes(lineas) else { return Vec::new() };
    let cabeceras: Vec<(usize, String)> =
        (inicio..fin).filter_map(|i| nombre_de_nodo(lineas[i]).map(|n| (i, n))).collect();
    cabeceras
        .iter()
        .enumerate()
        .map(|(k, (i, nombre))| {
            let crudo = cabeceras.get(k + 1).map_or(fin, |(j, _)| *j);
            (nombre.clone(), Tramo { inicio: *i, fin: recorta_cola(lineas, *i + 1, crudo) })
        })
        .collect()
}

/// El bloque YAML de un nodo, ya sangrado: la primera línea es `  <nombre>:`.
/// `serde_yaml` no parte las líneas (el emisor va sin anchura), así que una `instructions` larga
/// queda en una sola línea; es el precio de reescribir el nodo con el serializador.
pub fn bloque(nombre: &str, def: &NodeDef) -> Vec<String> {
    let cuerpo = serde_yaml::to_string(def).unwrap_or_default();
    let mut lineas = vec![format!("  {nombre}:")];
    lineas.extend(cuerpo.split('\n').filter(|l| !l.is_empty()).map(|l| format!("    {l}")));
    lineas
}

/// Aplica los parches al texto original; devuelve el texto nuevo y los nombres que no se pudieron
/// tocar (un nodo que el texto no escribe en forma de bloque, por ejemplo).
pub fn aplicar(texto: &str, parches: &[Parche]) -> (String, Vec<String>) {
    let mut lineas: Vec<String> = texto.split('\n').map(str::to_string).collect();
    let tramos: BTreeMap<String, Tramo> = {
        let vista: Vec<&str> = lineas.iter().map(String::as_str).collect();
        tramos(&vista).into_iter().collect()
    };
    // El fichero conserva su final de línea: las líneas que se insertan llevan el mismo.
    let cr = if texto.contains("\r\n") { "\r" } else { "" };
    let con_final = |ls: &[String]| -> Vec<String> { ls.iter().map(|l| format!("{l}{cr}")).collect() };

    let mut cambios: Vec<(Tramo, Vec<String>)> = Vec::new();
    let mut borrados: Vec<Tramo> = Vec::new();
    let mut insertados: Vec<(String, Vec<String>)> = Vec::new();
    let mut perdidos: Vec<String> = Vec::new();
    for parche in parches {
        match parche {
            Parche::Sustituir { nombre, lineas: bloque } => match tramos.get(nombre) {
                Some(tramo) => cambios.push((tramo.clone(), con_final(bloque))),
                None => perdidos.push(nombre.clone()),
            },
            Parche::Borrar { nombre } => match tramos.get(nombre) {
                Some(tramo) => borrados.push(tramo.clone()),
                None => perdidos.push(nombre.clone()),
            },
            Parche::Insertar { nombre, lineas: bloque } => insertados.push((nombre.clone(), con_final(bloque))),
        }
    }
    // De abajo arriba: así los índices de los tramos que quedan por tocar no se mueven.
    cambios.sort_by_key(|(tramo, _)| std::cmp::Reverse(tramo.inicio));
    borrados.sort_by_key(|tramo| std::cmp::Reverse(tramo.inicio));
    for (tramo, bloque) in cambios {
        lineas.splice(tramo.rango(), bloque);
    }
    for tramo in borrados {
        lineas.splice(tramo.rango(), std::iter::empty());
    }
    if !insertados.is_empty() {
        let vistas: Vec<String> = insertados.iter().flat_map(|(_, bloque)| bloque.clone()).collect();
        let indice = {
            let vista: Vec<&str> = lineas.iter().map(String::as_str).collect();
            bloque_nodes(&vista).map(|(_, fin)| fin)
        };
        match indice {
            Some(fin) => {
                lineas.splice(fin..fin, vistas);
            }
            // Sin bloque `nodes:` no hay dónde insertar: mejor decirlo que escribir en otro sitio.
            None => perdidos.extend(insertados.into_iter().map(|(nombre, _)| nombre)),
        }
    }
    (lineas.join("\n"), perdidos)
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 5 passed`.

- [ ] **Step 5: Prove the whole workspace still compiles**

Run: `cargo test --workspace --no-run`
Expected: PASS — el crate nuevo no rompe a nadie (`members = ["src/crates/*"]` ya lo recoge).

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-edit
git commit -m "feat(editor): parchear el YAML conservando comentarios, orden y finales de línea"
```

### Task 4: El documento, su huella y el guardado atómico

**Files:**
- Create: `src/crates/jevalan-edit/src/documento.rs`
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/documento.rs`

**Interfaces:**
- Consumes: `crate::patch::{aplicar, bloque, Parche}`; `jevalan_flow::FlowDef`.
- Produces: `documento::Documento` con `abrir(impl Into<PathBuf>) -> Result<Documento, String>`, `nombre() -> String`, `ruta() -> &Path`, `def() -> &FlowDef`, `def_mut() -> &mut FlowDef`, `original() -> &str`, `yaml() -> String`, `solo_lectura() -> Option<&str>`, `cambios() -> Cambios`, `cambio_por_debajo() -> Result<bool, String>`, `guardar() -> Result<usize, String>`, `guardar_como(&Path) -> Result<(), String>`, `recargar() -> Result<(), String>`; y `documento::Cambios { sustituidos, nuevos, borrados: Vec<String> }` con `total() -> usize` y `vacio() -> bool`, y `documento::huella(&str) -> String`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-edit/src/documento.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let nombre = format!("jevalan-edit-{}-{}", std::process::id(), huella(&format!("{:?}", std::time::Instant::now())));
            let dir = std::env::temp_dir().join(nombre);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, nombre: &str, texto: &str) -> PathBuf {
            let ruta = self.0.join(nombre);
            std::fs::write(&ruta, texto).unwrap();
            ruta
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    #[test]
    fn guardar_reescribe_solo_lo_tocado_y_deja_bak() {
        let tmp = Tmp::new();
        let ruta = tmp.put("tool-risk-local.yaml", LOCAL);
        let mut doc = Documento::abrir(&ruta).unwrap();
        assert!(doc.solo_lectura().is_none());
        assert!(doc.cambios().vacio(), "recién abierto no hay nada que guardar");
        assert_eq!(doc.nombre(), "tool-risk-local");

        let when = doc.def().nodes["risks"].route[1].when.replace("0.55", "0.6");
        doc.def_mut().nodes.get_mut("risks").unwrap().route[1].when = when;
        assert_eq!(doc.cambios().total(), 1);
        assert_eq!(doc.cambios().sustituidos, ["risks"]);

        assert_eq!(doc.guardar().unwrap(), 1);
        let escrito = std::fs::read_to_string(&ruta).unwrap();
        assert!(escrito.contains(">= 0.6") && !escrito.contains(">= 0.55"), "{escrito}");
        assert!(escrito.contains("# tool.risk servido en local"), "los comentarios sobreviven: {escrito}");
        assert_eq!(
            std::fs::read_to_string(tmp.0.join("tool-risk-local.yaml.bak")).unwrap(),
            LOCAL,
            "el `.bak` es la versión anterior, y solo se deja una vez"
        );
        assert!(doc.cambios().vacio(), "tras guardar no queda nada pendiente");
        assert!(!doc.cambio_por_debajo().unwrap(), "y el fichero es el que acabamos de escribir");
    }

    #[test]
    fn detecta_que_el_fichero_cambio_por_debajo() {
        let tmp = Tmp::new();
        let ruta = tmp.put("flujo.yaml", LOCAL);
        let mut doc = Documento::abrir(&ruta).unwrap();
        assert!(!doc.cambio_por_debajo().unwrap());

        std::fs::write(&ruta, LOCAL.replace("source: model", "source: model-local")).unwrap();
        assert!(doc.cambio_por_debajo().unwrap(), "y ahora sí");

        doc.recargar().unwrap();
        assert!(!doc.cambio_por_debajo().unwrap());
        assert!(doc.original().contains("model-local"), "recargar trae el texto ajeno");
        assert!(doc.cambios().vacio(), "y descarta el borrador");
    }

    #[test]
    fn un_yaml_imposible_se_abre_en_solo_lectura_y_no_se_guarda() {
        let tmp = Tmp::new();
        for (nombre, texto) in [("roto.yaml", "start: [esto no es un flujo"), ("vacio.yaml", "")] {
            let ruta = tmp.put(nombre, texto);
            let mut doc = Documento::abrir(&ruta).unwrap();
            assert!(doc.solo_lectura().is_some(), "{nombre} debía ser de solo lectura");
            assert!(doc.cambios().vacio(), "{nombre}: no hay nada que parchear");
            assert!(doc.guardar().is_err(), "{nombre}: un documento ilegible no se guarda");
            assert_eq!(std::fs::read_to_string(&ruta).unwrap(), texto, "{nombre}: el fichero no se toca");
        }
    }

    #[test]
    fn guardar_como_deja_el_original_intacto() {
        let tmp = Tmp::new();
        let ruta = tmp.put("tool-risk-local.yaml", LOCAL);
        let mut doc = Documento::abrir(&ruta).unwrap();
        let when = doc.def().nodes["risks"].route[1].when.replace("0.55", "0.6");
        doc.def_mut().nodes.get_mut("risks").unwrap().route[1].when = when;

        let aparte = tmp.0.join("tool-risk-local.editado.yaml");
        doc.guardar_como(&aparte).unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), LOCAL, "el original, byte a byte");
        assert!(std::fs::read_to_string(&aparte).unwrap().contains(">= 0.6"));
        assert!(!tmp.0.join("tool-risk-local.yaml.bak").exists(), "guardar aparte no deja `.bak` del original");
    }

    #[test]
    fn guardar_conserva_los_finales_de_linea() {
        let tmp = Tmp::new();
        let crlf = LOCAL.replace('\n', "\r\n");
        let ruta = tmp.put("tool-risk-local.yaml", &crlf);
        let mut doc = Documento::abrir(&ruta).unwrap();
        let when = doc.def().nodes["risks"].route[1].when.replace("0.55", "0.6");
        doc.def_mut().nodes.get_mut("risks").unwrap().route[1].when = when;
        doc.guardar().unwrap();

        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert!(texto.split('\n').filter(|l| !l.is_empty()).all(|l| l.ends_with('\r')), "{texto}");
        assert_eq!(std::fs::read(tmp.0.join("tool-risk-local.yaml.bak")).unwrap(), crlf.as_bytes());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-edit documento::`
Expected: FAIL de compilación: `cannot find function 'huella' in module 'documento'` / `use of undeclared crate or module 'documento'`.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod documento;
pub mod patch;
```

```rust
// src/crates/jevalan-edit/src/documento.rs
//! Documento: el texto tal cual, el `FlowDef` en curso y la huella del fichero que se abrió.

use crate::patch::{self, Parche};
use jevalan_flow::FlowDef;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Lo que hay que reescribir al guardar: el diff entre el `FlowDef` que se leyó y el que está en curso.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cambios {
    /// Nodos cuyo cuerpo cambió.
    pub sustituidos: Vec<String>,
    /// Nodos que no estaban.
    pub nuevos: Vec<String>,
    /// Nodos que se borraron.
    pub borrados: Vec<String>,
}

impl Cambios {
    /// Cuántos nodos hay que reescribir en total.
    pub fn total(&self) -> usize {
        self.sustituidos.len() + self.nuevos.len() + self.borrados.len()
    }

    pub fn vacio(&self) -> bool {
        self.total() == 0
    }
}

/// FNV-1a de 64 bits en hexadecimal: identifica el texto leído sin pretender ser criptográfico. Es
/// el mismo cálculo que `jevalan_lab::write::fnv1a64`, copiado para no depender del laboratorio.
pub fn huella(texto: &str) -> String {
    let hash = texto.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Lo que el editor tiene abierto. Única fuente de verdad de la edición.
pub struct Documento {
    ruta: PathBuf,
    /// El texto que hay en el disco, con sus comentarios y su orden.
    original: String,
    /// El `FlowDef` que se leyó, para saber qué se ha tocado.
    leido: FlowDef,
    /// El `FlowDef` en curso.
    def: FlowDef,
    /// Huella del texto vigente, para detectar que el fichero cambió por debajo.
    huella: String,
    /// Motivo por el que el YAML no se pudo leer; con él, el documento es de solo lectura.
    solo_lectura: Option<String>,
}

impl Documento {
    /// Abre `ruta`. Un YAML que no se entiende entra en **solo lectura**, con su motivo: se puede
    /// ver, pero no editar hasta que el fichero sea válido.
    pub fn abrir(ruta: impl Into<PathBuf>) -> Result<Self, String> {
        let ruta = ruta.into();
        let original =
            std::fs::read_to_string(&ruta).map_err(|e| format!("no se puede leer {}: {e}", ruta.display()))?;
        let (def, solo_lectura) = match serde_yaml::from_str::<FlowDef>(&original) {
            Ok(def) => (def, None),
            Err(e) => (vacio(), Some(e.to_string())),
        };
        Ok(Self { huella: huella(&original), leido: def.clone(), def, original, ruta, solo_lectura })
    }

    /// El nombre del flujo: el tallo del fichero, que es como lo conoce el daemon.
    pub fn nombre(&self) -> String {
        self.ruta.file_stem().and_then(|n| n.to_str()).unwrap_or_default().to_string()
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    pub fn def(&self) -> &FlowDef {
        &self.def
    }

    pub fn def_mut(&mut self) -> &mut FlowDef {
        &mut self.def
    }

    /// El texto vigente: el que se leyó o el que se escribió por última vez.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// El borrador entero como fichero de flujo, con la misma forma que un `config/flows/*.yaml`. Es lo que
    /// se envía al daemon para que lo juzgue con el parser real.
    pub fn yaml(&self) -> String {
        serde_yaml::to_string(&self.def).unwrap_or_default()
    }

    /// El motivo por el que el documento es de solo lectura, si lo es.
    pub fn solo_lectura(&self) -> Option<&str> {
        self.solo_lectura.as_deref()
    }

    /// El diff entre lo leído y lo que está en curso.
    pub fn cambios(&self) -> Cambios {
        let mut cambios = Cambios::default();
        for (nombre, def) in &self.def.nodes {
            match self.leido.nodes.get(nombre) {
                Some(antes) if antes == def => {}
                Some(_) => cambios.sustituidos.push(nombre.clone()),
                None => cambios.nuevos.push(nombre.clone()),
            }
        }
        for nombre in self.leido.nodes.keys() {
            if !self.def.nodes.contains_key(nombre) {
                cambios.borrados.push(nombre.clone());
            }
        }
        cambios
    }

    /// ¿El fichero cambió en el disco desde que se abrió, o desde el último guardado?
    pub fn cambio_por_debajo(&self) -> Result<bool, String> {
        let texto =
            std::fs::read_to_string(&self.ruta).map_err(|e| format!("no se puede leer {}: {e}", self.ruta.display()))?;
        Ok(huella(&texto) != self.huella)
    }

    /// Guarda por parches: sustituye los tramos tocados, borra los eliminados e inserta los nuevos.
    /// Se niega a escribir si algún tramo no se reconoce o si el texto no vuelve a leerse igual.
    pub fn guardar(&mut self) -> Result<usize, String> {
        if let Some(razon) = &self.solo_lectura {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        let texto = self.texto_listo()?;
        escribir_atomico(&self.ruta, &texto)?;
        let cuantos = self.cambios().total();
        self.original = texto;
        self.leido = self.def.clone();
        self.huella = huella(&self.original);
        Ok(cuantos)
    }

    /// Guarda el borrador en **otro** fichero, sin tocar el original: la salida cuando el fichero
    /// cambió por debajo y no se quiere pisar la mano ajena.
    pub fn guardar_como(&self, ruta: &Path) -> Result<(), String> {
        escribir_atomico(ruta, &self.texto_listo()?).map_err(|e| e.to_string())
    }

    /// Relee el fichero del disco y descarta el borrador.
    pub fn recargar(&mut self) -> Result<(), String> {
        *self = Self::abrir(self.ruta.clone())?;
        Ok(())
    }

    /// El texto del borrador, ya parcheado y comprobado; error si así no se puede escribir.
    fn texto_listo(&self) -> Result<String, String> {
        let cambios = self.cambios();
        let mut parches = Vec::new();
        for nombre in &cambios.borrados {
            parches.push(Parche::Borrar { nombre: nombre.clone() });
        }
        for nombre in &cambios.sustituidos {
            parches.push(Parche::Sustituir { nombre: nombre.clone(), lineas: patch::bloque(nombre, &self.def.nodes[nombre]) });
        }
        for nombre in &cambios.nuevos {
            parches.push(Parche::Insertar { nombre: nombre.clone(), lineas: patch::bloque(nombre, &self.def.nodes[nombre]) });
        }
        let (texto, perdidos) = patch::aplicar(&self.original, &parches);
        if !perdidos.is_empty() {
            return Err(format!("sin tramo que parchear: {}", perdidos.join(", ")));
        }
        // Última red: lo que se va a escribir tiene que volver a leerse como el mismo `FlowDef`. Si
        // el emisor de YAML hiciera algo raro con las comillas, no llega al disco.
        match serde_yaml::from_str::<FlowDef>(&texto) {
            Ok(leido) if leido == self.def => Ok(texto),
            Ok(_) => Err("el texto parcheado no vuelve a leerse igual: no se escribe".into()),
            Err(e) => Err(format!("el texto parcheado no es YAML válido: {e}")),
        }
    }
}

/// Un `FlowDef` sin nada: el documento de un YAML que no se pudo leer.
fn vacio() -> FlowDef {
    FlowDef {
        description: String::new(),
        defaults: Default::default(),
        start: String::new(),
        nodes: BTreeMap::new(),
        outputs: BTreeMap::new(),
    }
}

/// Escritura atómica: temporal en el mismo directorio, `sync_all` y renombrado sobre el destino.
/// Deja `<fichero>.bak` con la versión anterior si no existía ya. Sin dependencias nuevas.
fn escribir_atomico(ruta: &Path, texto: &str) -> Result<(), String> {
    let carpeta = ruta.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let nombre = ruta.file_name().and_then(|n| n.to_str()).ok_or("la ruta no nombra un fichero")?;
    let temporal = carpeta.join(format!(".{nombre}.tmp"));
    let copia = carpeta.join(format!("{nombre}.bak"));
    {
        let mut fichero =
            std::fs::File::create(&temporal).map_err(|e| format!("no se puede crear {}: {e}", temporal.display()))?;
        fichero.write_all(texto.as_bytes()).map_err(|e| e.to_string())?;
        fichero.sync_all().map_err(|e| e.to_string())?;
    }
    if ruta.exists() && !copia.exists() {
        std::fs::copy(ruta, &copia).map_err(|e| format!("no se puede dejar {}: {e}", copia.display()))?;
    }
    std::fs::rename(&temporal, ruta).map_err(|e| {
        let _ = std::fs::remove_file(&temporal);
        format!("no se puede escribir {}: {e}", ruta.display())
    })
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 10 passed`.

- [ ] **Step 5: Commit**

```bash
git add src/crates/jevalan-edit/src/documento.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): el documento, su huella y el guardado atómico con copia"
```

### Task 5: El grafo que se pinta y la selección

**Files:**
- Modify: `src/crates/jevalan-tui/src/widgets/flow_graph.rs` (identificadores públicos y `select`)
- Modify: `src/crates/jevalan-tui/src/flow_layout.rs` (nodos inalcanzables)
- Modify: `src/crates/jevalan-flow/src/validate.rs` y `src/crates/jevalan-flow/src/lib.rs` (`answer_ports` público)
- Create: `src/crates/jevalan-edit/src/grafo.rs`
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas dentro de los cuatro ficheros

**Interfaces:**
- Consumes: `jevalan_tui::flow_layout::{FlowNodeId, columns}`; `jevalan_tui::widgets::flow_graph`; `jevalan_flow::{Flow, Node, NodeDef, Defaults, DEFAULT_THRESHOLD, DEFAULT_MIN_CONFIDENCE, ERROR, LOW_CONFIDENCE}`.
- Produces: `flow_graph::caja(&FlowNodeId) -> String`, `flow_graph::arista(&FlowNodeId, &str) -> String`, `FlowGraph::select(Option<String>)`; `jevalan_flow::answer_ports(&NodeDef) -> Vec<String>`; y en `grafo`: `dibujo(nombre: &str, def: &FlowDef) -> Flow`, `puertos(&NodeDef) -> Vec<String>`, `Parada::{Nodo(String), Salida(String), Puerto { nodo: String, puerto: String }}` con `nodo() -> Option<&str>` y `resaltado(&FlowDef) -> Option<String>`, y `Grafo` con `nuevo()`, `rehacer(&mut self, nombre: &str, def: &FlowDef)`, `vacio()`, `parada() -> Option<&Parada>`, `nodo() -> Option<&str>`, `puerto() -> Option<(&str, &str)>`, `siguiente()`, `anterior()`, `resaltado(&FlowDef) -> Option<String>` y el campo público `flujo: Arc<Flow>`.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-flow/src/validate.rs — dentro de `mod tests`
    #[test]
    fn answer_ports_lists_the_ports_of_each_type() {
        let def = |yaml: &str| serde_yaml::from_str::<FlowDef>(yaml).unwrap();
        // Un `rule` y un `noul` sin criterios: `true` y `false`.
        assert_eq!(answer_ports(&def("type: rule\nwhen: \"true\"")), ["true", "false"]);
        assert_eq!(answer_ports(&def("type: noul")), ["true", "false"]);
        // Un `choice`: sus opciones, en el orden del mapa.
        assert_eq!(
            answer_ports(&def("type: choice\ncriteria: { b: \"B\", a: \"A\" }")),
            ["a", "b"]
        );
        // Un `score`: un tramo por nivel menos uno.
        assert_eq!(answer_ports(&def("type: score\ncriteria: [\"bajo\", \"medio\", \"alto\"]")), ["0..1", "1..2"]);
        // Un `batch` no cablea puertos de respuesta: enrutan sus reglas `route`.
        assert!(answer_ports(&def("type: batch\nquestions: { q: { type: noul } }")).is_empty());
    }
```

```rust
// src/crates/jevalan-tui/src/widgets/flow_graph.rs — dentro de `mod tests`
    #[test]
    fn los_identificadores_son_los_del_pintor() {
        assert_eq!(caja(&FlowNodeId::Node("risks".into())), "n:risks");
        assert_eq!(caja(&FlowNodeId::Output("allow".into())), "o:allow");
        assert_eq!(arista(&FlowNodeId::Node("risks".into()), "error"), "n:risks>error");
    }

    #[test]
    fn el_pintor_marca_la_caja_y_la_arista_seleccionadas() {
        let flow = guard();
        let mut pintor = FlowGraph::new();
        let area = Rect::new(0, 0, 98, 22);
        pintor.render(&flow, &FlowActivity::new(), Instant::now(), area, &mut Buffer::empty(area));
        assert!(pintor.graph.first_selected_node_id().is_none(), "sin selección no hay nada marcado");

        // La selección se aplica al momento: `build` solo rehace el grafo si cambia el flujo o el área.
        pintor.select(Some(caja(&FlowNodeId::Node("destructive".into()))));
        assert_eq!(pintor.graph.first_selected_node_id().as_deref(), Some("n:destructive"));

        // Y sobrevive al rehacido que provoca un cambio de área.
        let otra = Rect::new(0, 0, 99, 22);
        pintor.render(&flow, &FlowActivity::new(), Instant::now(), otra, &mut Buffer::empty(otra));
        assert_eq!(pintor.graph.first_selected_node_id().as_deref(), Some("n:destructive"));

        pintor.select(Some(arista(&FlowNodeId::Node("destructive".into()), "false")));
        assert_eq!(pintor.graph.first_selected_edge_id().as_deref(), Some("n:destructive>false"));

        // Un puerto que no existe no marca nada, y limpia lo anterior.
        pintor.select(Some(arista(&FlowNodeId::Node("destructive".into()), "inventado")));
        assert!(pintor.graph.first_selected_edge_id().is_none());
        assert!(pintor.graph.first_selected_node_id().is_none());
    }
```

```rust
// src/crates/jevalan-tui/src/flow_layout.rs — dentro de `mod tests`
    /// Un flujo de dibujo con un nodo suelto, como el que arma el editor desde un borrador a medias.
    fn con_suelto() -> Flow {
        let flow = guard();
        let mut nodes = flow.nodes.clone();
        let mut suelto = flow.nodes["destructive"].clone();
        suelto.out = [("true".to_string(), "allow".to_string())].into();
        nodes.insert("suelto".into(), suelto);
        Flow { nodes, ..flow }
    }

    #[test]
    fn un_nodo_inalcanzable_tiene_columna_propia() {
        let flow = con_suelto();
        let cols = columns(&flow);
        let suelto = slot_of(&cols, &FlowNodeId::Node("suelto".into()));
        let destructivo = slot_of(&cols, &FlowNodeId::Node("destructive".into()));
        assert!(suelto.col > destructivo.col, "el suelto va a una columna propia al final: {cols:?}");
        assert_eq!(cols.iter().filter(|(id, _)| *id == FlowNodeId::Node("suelto".into())).count(), 1);
        // Y sigue habiendo un sitio para cada cosa.
        let slots: BTreeSet<(u16, u16)> = cols.iter().map(|(_, s)| (s.col, s.row)).collect();
        assert_eq!(slots.len(), cols.len());
    }
```

```rust
// src/crates/jevalan-edit/src/grafo.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_flow::FlowDef;

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    fn def() -> FlowDef {
        serde_yaml::from_str(LOCAL).unwrap_or_else(|e| panic!("{e}"))
    }

    /// El borrador con un `noul` suelto, como el que añade el editor: sin cablear.
    fn con_suelto() -> FlowDef {
        let mut def = def();
        let mut nuevo = def.nodes["pipe_sh"].clone();
        nuevo.ty = NodeType::Noul;
        nuevo.when = None;
        nuevo.out.clear();
        def.nodes.insert("nuevo-1".into(), nuevo);
        def
    }

    #[test]
    fn las_paradas_recorren_nodos_y_puertos() {
        let paradas = paradas(&def());
        assert_eq!(paradas[0], Parada::Nodo("rm_root".into()));
        assert_eq!(paradas[1], Parada::Puerto { nodo: "rm_root".into(), puerto: "true".into() });
        assert_eq!(paradas[2], Parada::Puerto { nodo: "rm_root".into(), puerto: "false".into() });
        assert_eq!(paradas[3], Parada::Puerto { nodo: "rm_root".into(), puerto: "error".into() });
        // Un `rule` no admite `low-confidence`; un `batch` solo cablea su `error`.
        assert!(!paradas.contains(&Parada::Puerto { nodo: "rm_root".into(), puerto: "low-confidence".into() }));
        let del_batch: Vec<&Parada> = paradas.iter().filter(|p| p.nodo() == Some("risks")).collect();
        assert_eq!(del_batch.len(), 2, "el nodo y su puerto de error: {del_batch:?}");
        // Las salidas que cablea un `out` están; las que solo aparecen en un `route` de un `batch` no
        // son aristas del dibujo (el pintor solo cablea `out`) y se ven en el inspector.
        for salida in ["deny_static", "ask_static", "ask_error"] {
            assert!(paradas.contains(&Parada::Salida(salida.into())), "falta la salida {salida}");
        }
    }

    #[test]
    fn el_cursor_alcanza_el_puerto_sin_cablear() {
        let def = con_suelto();
        let mut grafo = Grafo::nuevo();
        grafo.rehacer("tool-risk-local", &def);
        assert!(!grafo.vacio());

        let sueltas: Vec<&Parada> = grafo.paradas.iter().filter(|p| p.nodo() == Some("nuevo-1")).collect();
        assert_eq!(sueltas.len(), 4, "el nodo y sus tres puertos de respuesta y error: {sueltas:?}");
        assert!(sueltas.iter().any(|p| matches!(p, Parada::Puerto { puerto, .. } if puerto == "true")));

        // Y el cursor llega hasta él con las flechas.
        let mut encontrado = false;
        for _ in 0..grafo.paradas.len() {
            encontrado |= grafo.nodo() == Some("nuevo-1");
            grafo.siguiente();
        }
        assert!(encontrado, "el nodo suelto ha de ser alcanzable");
    }

    #[test]
    fn el_flujo_de_dibujo_no_juzga() {
        let def = con_suelto();
        let dibujo = dibujo("tool-risk-local", &def);
        assert_eq!(dibujo.name, "tool-risk-local");
        assert_eq!(dibujo.nodes.len(), 5);
        // El suelto viaja con el backend del flujo y sin que nadie lo juzgue: mientras tanto, la
        // banda inferior es la que dice que el borrador no vale.
        assert_eq!(dibujo.nodes["nuevo-1"].backend, "kev");
        assert!(dibujo.nodes["nuevo-1"].out.is_empty());
    }

    #[test]
    fn el_resaltado_solo_marca_lo_cableado() {
        let def = def();
        assert_eq!(Parada::Nodo("risks".into()).resaltado(&def).as_deref(), Some("n:risks"));
        assert_eq!(
            Parada::Puerto { nodo: "risks".into(), puerto: "error".into() }.resaltado(&def).as_deref(),
            Some("n:risks>error")
        );
        assert!(
            Parada::Puerto { nodo: "risks".into(), puerto: "true".into() }.resaltado(&def).is_none(),
            "un puerto sin cablear no tiene arista que resaltar"
        );
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jevalan-flow answer_ports; cargo test -p jevalan-tui flow_graph:: flow_layout::; cargo test -p jevalan-edit grafo::`
Expected: FAIL de compilación: `cannot find function 'answer_ports'`, `cannot find function 'caja' in this scope`, `no method named 'select'`, `no function 'paradas'` (la columna del nodo inalcanzable tampoco existe aún).

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-tui/src/widgets/flow_graph.rs — bajo `edge_id`, y en `FlowGraph`
/// Identificador de una caja, tal como lo usa el pintor: `n:<nodo>` u `o:<salida>`.
pub fn caja(id: &FlowNodeId) -> String {
    key(id)
}

/// Identificador de una arista: `n:<nodo>><puerto>`.
pub fn arista(from: &FlowNodeId, port: &str) -> String {
    edge_id(from, port)
}
```

```rust
// src/crates/jevalan-tui/src/widgets/flow_graph.rs — el struct y sus métodos
pub struct FlowGraph {
    graph: Graph<NodeBox, FlowEdge>,
    built: Option<(Arc<Flow>, u16, u16)>,
    drag_from: Option<(u16, u16)>,
    /// Identificador de la caja o la arista seleccionada; rataflow la pinta con el acento.
    selected: Option<String>,
}

    pub fn new() -> Self {
        Self { graph: Graph::new(), built: None, drag_from: None, selected: None }
    }

    /// Marca la caja o la arista `id` (`n:<nodo>`, `o:<salida>` o `n:<nodo>><puerto>`); `None` limpia.
    /// Se aplica al momento, porque `build` solo rehace el grafo cuando cambia el flujo o el área.
    pub fn select(&mut self, id: Option<String>) {
        match &id {
            Some(id) if self.graph.node(id).is_some() => self.graph.select_node(id),
            Some(id) if self.graph.edge(id).is_some() => self.graph.select_edge(id),
            // Un puerto sin cablear no tiene arista que marcar: se limpia lo anterior y ya está.
            _ => self.graph.clear_selection(),
        }
        self.selected = id;
    }
```

```rust
// src/crates/jevalan-tui/src/widgets/flow_graph.rs — al final de `build`, tras el bucle de aristas
        // La selección se vuelve a aplicar: `build` acaba de rehacer el grafo entero.
        if let Some(id) = self.selected.clone() {
            if self.graph.node(&id).is_some() {
                self.graph.select_node(&id);
            } else if self.graph.edge(&id).is_some() {
                self.graph.select_edge(&id);
            }
        }
        self.built = Some((flow.clone(), area.width, area.height));
```

```rust
// src/crates/jevalan-tui/src/flow_layout.rs — `columns`, de la recolección del recorrido en adelante
    let mut post = Vec::new();
    dfs(&flow.start, flow, &mut BTreeSet::new(), &mut post);
    let alcanzables: Vec<&str> = post.into_iter().rev().collect();

    // Un nodo inalcanzable no sale del recorrido. Un flujo válido no tiene ninguno —`validate` los
    // denuncia—, pero el borrador del editor sí: un nodo recién añadido, aún sin cablear, ha de verse
    // para poder cablearlo. Va a una columna propia al final, en el orden de su nombre.
    let vistos: BTreeSet<&str> = alcanzables.iter().copied().collect();
    let mut topo = alcanzables;
    topo.extend(flow.nodes.keys().map(String::as_str).filter(|n| !vistos.contains(n)));

    let mut depth: BTreeMap<&str, u16> = BTreeMap::new();
    depth.insert(flow.start.as_str(), 0);
    for n in &topo {
        // El inalcanzable todavía no tiene profundidad: se le dará la última, en cuanto se sepa cuál es.
        let Some(d) = depth.get(*n).copied() else { continue };
        if let Some(node) = flow.nodes.get(*n) {
            for t in node.out.values() {
                let e = depth.entry(t.as_str()).or_insert(0);
                *e = (*e).max(d + 1);
            }
        }
    }
    let ultima = depth.values().copied().max().map_or(0, |m| m + 1);
    for n in &topo {
        depth.entry(*n).or_insert(ultima);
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
```

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod documento;
pub mod grafo;
pub mod patch;
```

```rust
// src/crates/jevalan-edit/src/grafo.rs
//! Grafo del editor: el flujo que se pinta, las paradas del cursor y la selección.

use jevalan_flow::{
    DEFAULT_MIN_CONFIDENCE, DEFAULT_THRESHOLD, Defaults, ERROR, Flow, FlowDef, LOW_CONFIDENCE, Node, NodeDef, NodeType,
    answer_ports,
};
use jevalan_tui::flow_layout::{FlowNodeId, columns};
use jevalan_tui::widgets::flow_graph;
use std::collections::BTreeMap;
use std::sync::Arc;

/// El flujo que se pinta, armado desde el borrador **sin juzgarlo**: mientras el flujo no valide, el
/// grafo sigue enseñando lo que hay —y lo que se acaba de añadir—. Quien juzga es
/// `jevalan_flow::parse` (D6), no esto.
pub fn dibujo(nombre: &str, def: &FlowDef) -> Flow {
    Flow {
        name: nombre.to_string(),
        description: def.description.clone(),
        start: def.start.clone(),
        nodes: def.nodes.iter().map(|(n, d)| (n.clone(), nodo(d, &def.defaults))).collect(),
        outputs: def.outputs.iter().map(|(n, o)| (n.clone(), o.clone())).collect(),
    }
}

/// Un `NodeDef` como nodo de dibujo, con los valores por defecto del flujo donde los haya.
fn nodo(def: &NodeDef, defaults: &Defaults) -> Node {
    Node {
        ty: def.ty,
        instructions: def.instructions.clone(),
        when: def.when.clone(),
        criteria: def.criteria.clone(),
        threshold: def.threshold.unwrap_or(DEFAULT_THRESHOLD),
        backend: def.backend.clone().or_else(|| defaults.backend.clone()).unwrap_or_default(),
        model: def.model.clone().or_else(|| defaults.model.clone()).unwrap_or_default(),
        min_confidence: def.min_confidence.or(defaults.min_confidence).unwrap_or(DEFAULT_MIN_CONFIDENCE),
        out: def.out.clone(),
        // Los rangos y las reglas de `route` los calcula `validate`; para pintar no hacen falta.
        ranges: Vec::new(),
        questions: def.questions.iter().map(|(q, d)| (q.clone(), nodo(d, defaults))).collect(),
        route: def.route.iter().map(|r| (r.when.clone(), r.to.clone())).collect(),
        else_branch: def.else_branch.clone(),
    }
}

/// Puertos que el editor ofrece cablear en un nodo: los de respuesta que su tipo admite —la misma
/// tabla que usa `validate`, D6—, más los comunes. Ni un `rule` ni un `batch` admiten `low-confidence`.
pub fn puertos(def: &NodeDef) -> Vec<String> {
    let mut puertos = answer_ports(def);
    puertos.push(ERROR.to_string());
    if !matches!(def.ty, NodeType::Rule | NodeType::Batch) {
        puertos.push(LOW_CONFIDENCE.to_string());
    }
    puertos
}

/// Una parada del cursor del grafo: una caja o un puerto de un nodo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parada {
    Nodo(String),
    Salida(String),
    /// El puerto `puerto` del nodo `nodo`, cableado o no.
    Puerto { nodo: String, puerto: String },
}

impl Parada {
    /// El nodo al que mira el inspector: el propio, o el del puerto.
    pub fn nodo(&self) -> Option<&str> {
        match self {
            Parada::Nodo(n) => Some(n),
            Parada::Puerto { nodo, .. } => Some(nodo),
            Parada::Salida(_) => None,
        }
    }

    /// El identificador con el que el pintor resalta esta parada; un puerto sin cablear no tiene.
    pub fn resaltado(&self, def: &FlowDef) -> Option<String> {
        match self {
            Parada::Nodo(n) => Some(flow_graph::caja(&FlowNodeId::Node(n.clone()))),
            Parada::Salida(n) => Some(flow_graph::caja(&FlowNodeId::Output(n.clone()))),
            Parada::Puerto { nodo, puerto } => def
                .nodes
                .get(nodo)
                .filter(|d| d.out.contains_key(puerto))
                .map(|_| flow_graph::arista(&FlowNodeId::Node(nodo.clone()), puerto)),
        }
    }
}

/// El grafo del borrador: sus paradas en el orden del dibujo y la que está seleccionada.
pub struct Grafo {
    paradas: Vec<Parada>,
    cursor: usize,
    /// El flujo de dibujo, en un `Arc` estable: el pintor solo rehace su grafo si cambia el puntero.
    pub flujo: Arc<Flow>,
}

impl Default for Grafo {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl Grafo {
    /// Un grafo sin nada que pintar.
    pub fn nuevo() -> Self {
        Self { paradas: Vec::new(), cursor: 0, flujo: Arc::new(flujo_vacio()) }
    }

    /// Rehace las paradas con el borrador y guarda su flujo de dibujo.
    pub fn rehacer(&mut self, nombre: &str, def: &FlowDef) {
        let antes = self.parada().cloned();
        self.paradas = paradas(def);
        self.flujo = Arc::new(dibujo(nombre, def));
        // Si la parada de antes sigue existiendo, el cursor se queda en ella: editar un campo no debe
        // mover al usuario de sitio.
        self.cursor = antes
            .and_then(|p| self.paradas.iter().position(|q| *q == p))
            .unwrap_or_else(|| self.cursor.min(self.paradas.len().saturating_sub(1)));
    }

    /// ¿No hay nada que pintar? Un YAML que no se pudo leer, o un flujo sin `start`.
    pub fn vacio(&self) -> bool {
        self.paradas.is_empty()
    }

    pub fn parada(&self) -> Option<&Parada> {
        self.paradas.get(self.cursor)
    }

    /// El nodo al que mira el inspector.
    pub fn nodo(&self) -> Option<&str> {
        self.parada().and_then(Parada::nodo)
    }

    /// El puerto seleccionado, si la parada es un puerto.
    pub fn puerto(&self) -> Option<(&str, &str)> {
        match self.parada()? {
            Parada::Puerto { nodo, puerto } => Some((nodo, puerto)),
            _ => None,
        }
    }

    pub fn siguiente(&mut self) {
        if !self.paradas.is_empty() {
            self.cursor = (self.cursor + 1).min(self.paradas.len() - 1);
        }
    }

    pub fn anterior(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// El identificador que el pintor ha de resaltar con la parada de ahora.
    pub fn resaltado(&self, def: &FlowDef) -> Option<String> {
        self.parada().and_then(|p| p.resaltado(def))
    }
}

/// Las paradas, en el orden del dibujo: cada nodo con sus puertos detrás, y luego las salidas.
fn paradas(def: &FlowDef) -> Vec<Parada> {
    if def.start.is_empty() {
        return Vec::new();
    }
    let flow = dibujo("", def);
    let mut paradas = Vec::new();
    for (id, _) in columns(&flow) {
        match id {
            FlowNodeId::Node(nombre) => {
                paradas.push(Parada::Nodo(nombre.clone()));
                if let Some(d) = def.nodes.get(&nombre) {
                    paradas.extend(puertos(d).into_iter().map(|p| Parada::Puerto { nodo: nombre.clone(), puerto: p }));
                }
            }
            FlowNodeId::Output(nombre) => paradas.push(Parada::Salida(nombre)),
        }
    }
    paradas
}

/// Un flujo sin nada, para el grafo de un documento que no se pudo leer.
fn flujo_vacio() -> Flow {
    Flow {
        name: String::new(),
        description: String::new(),
        start: String::new(),
        nodes: BTreeMap::new(),
        outputs: BTreeMap::new(),
    }
}
```

```rust
// src/crates/jevalan-flow/src/validate.rs — junto a `exists`, y `question_ports` se va: es esta misma
/// Puertos de respuesta que un nodo de esta forma admite: los que `validate` exige cablear, sin
/// contar `error` ni `low-confidence`, que son comunes. Un `batch` no cablea puertos de respuesta:
/// enrutan sus reglas `route`. El editor los ofrece para poder cablearlos (D6: una sola autoridad).
pub fn answer_ports(d: &NodeDef) -> Vec<String> {
    match d.ty {
        // Los mismos que un `noul` suelto: `true` y `false`, con criterios o sin ellos.
        NodeType::Noul | NodeType::Rule => vec!["true".into(), "false".into()],
        NodeType::Choice => match &d.criteria {
            Some(Criteria::Options(m)) => m.keys().cloned().collect(),
            _ => Vec::new(),
        },
        // Un nivel por tramo `i..i+1`, como los rangos que saca un `score` de sus niveles.
        NodeType::Score => match &d.criteria {
            Some(Criteria::Levels(l)) => (0..l.len().saturating_sub(1)).map(|i| format!("{i}..{}", i + 1)).collect(),
            _ => Vec::new(),
        },
        NodeType::Batch => Vec::new(),
    }
}
```

```rust
// src/crates/jevalan-flow/src/validate.rs — en la rama de `rule` de `node()`, y en `batch()`
        check_ports(name, d, def, &answer_ports(d), false)?;
```

```rust
// src/crates/jevalan-flow/src/validate.rs — borra `question_ports` entera y usa `answer_ports` en `batch`
        let wired: BTreeMap<String, String> = answer_ports(qd).into_iter().map(|p| (p, name.to_string())).collect();
```

```rust
// src/crates/jevalan-flow/src/lib.rs
pub use validate::{Flow, FlowError, Node, answer_ports, parse, validate};
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p jevalan-flow; cargo test -p jevalan-tui; cargo test -p jevalan-edit`
Expected: PASS — las pruebas nuevas en verde y las viejas también: las de `validate` (el refactor de `question_ports` a `answer_ports` no cambia ninguna decisión, porque a `batch` nunca le llega una pregunta `rule` ni `batch`) y las del pintor (`agent_guard_with_activity_snapshot` es un `insta` y no cambia: con un flujo válido no hay nodos inalcanzables).

- [ ] **Step 5: Run the three crates whole, sin filtros**

Run: `cargo test -p jevalan-flow -p jevalan-tui -p jevalan-edit`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-tui/src/widgets/flow_graph.rs src/crates/jevalan-tui/src/flow_layout.rs src/crates/jevalan-flow/src/validate.rs src/crates/jevalan-flow/src/lib.rs src/crates/jevalan-edit/src/grafo.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): el grafo del borrador, con selección de nodos y puertos"
```

### Task 6: El inspector y la edición de campos

**Files:**
- Create: `src/crates/jevalan-edit/src/inspector.rs`
- Create: `src/crates/jevalan-edit/src/edicion.rs`
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/inspector.rs` y `src/crates/jevalan-edit/src/edicion.rs`

**Interfaces:**
- Consumes: `crate::documento::{Documento, huella}`; `jevalan_flow::{parse, FlowError, NodeDef, NodeType, Criteria}`.
- Produces: `inspector::{Campo, Fila, filas, Inspector}` con `Campo::{Instructions, When, Threshold, MinConfidence, Backend, Model, RouteWhen(usize), RouteTo(usize), Else, Opcion(String), Nivel(usize)}`, `filas(&NodeDef) -> Vec<Fila>` y `Inspector { cursor: usize, edicion: Option<String> }` con `nuevo()`, `ajustar(usize)`, `bajar(usize)`, `subir()`, `empezar(&str)`, `cancelar()`, `escribir(char)`, `borrar()`, `texto() -> Option<&str>`; y en `edicion`: `Borrador { doc: Documento, validez: Validez }` con `nuevo(Documento)`, `catalogo(Vec<String>, String)`, `revisar()`, `nombre() -> String`, `campo(&str, &Campo, &str) -> Result<(), String>`, `valor(&str, &Campo) -> Option<String>`, `anadir_opcion(&str, &str) -> Result<(), String>`, `quitar_opcion(&str, &str) -> Result<(), String>`, `guardar() -> Result<usize, String>`, `recargar() -> Result<(), String>`, más `Validez { ok: bool, error: Option<String>, nodo: Option<String> }` y `nodo_de(&FlowError) -> Option<String>`.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-edit/src/inspector.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    fn defs() -> jevalan_flow::FlowDef {
        serde_yaml::from_str(LOCAL).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn las_filas_de_una_regla_llevan_su_when_y_ni_backend_ni_modelo() {
        let filas = filas(&defs().nodes["rm_root"]);
        assert_eq!(filas[0].campo, Campo::Instructions);
        assert_eq!(filas[1].campo, Campo::When);
        // Un `rule` no tiene backend ni modelo propios: los pone el motor.
        assert!(!filas.iter().any(|f| f.campo == Campo::Backend), "{filas:?}");
        assert_eq!(filas.len(), 2);
    }

    #[test]
    fn las_filas_de_un_batch_llevan_sus_reglas_y_su_else() {
        let filas = filas(&defs().nodes["risks"]);
        let etiquetas: Vec<&str> = filas.iter().map(|f| f.etiqueta.as_str()).collect();
        assert_eq!(
            etiquetas,
            ["instructions", "route 0 when", "route 0 to", "route 1 when", "route 1 to", "else", "min_confidence", "backend", "model"]
        );
        assert_eq!(filas[5].valor, "allow", "el `else` del flujo local");
    }

    #[test]
    fn las_filas_de_un_noul_llevan_su_umbral_y_sus_criterios() {
        let filas = filas(&defs().nodes["risks"].questions["privilege"]);
        let etiquetas: Vec<&str> = filas.iter().map(|f| f.etiqueta.as_str()).collect();
        // Los criterios `true`/`false` son un `BTreeMap`: `false` va antes que `true`.
        assert_eq!(
            etiquetas,
            ["instructions", "threshold", "criterio false", "criterio true", "min_confidence", "backend", "model"]
        );
    }

    #[test]
    fn el_cursor_y_el_texto_en_edicion_no_se_salen() {
        let mut inspector = Inspector::nuevo();
        inspector.ajustar(0);
        assert_eq!(inspector.cursor, 0);
        inspector.ajustar(2);
        inspector.bajar(2);
        assert_eq!(inspector.cursor, 1);
        inspector.subir();
        inspector.subir();
        assert_eq!(inspector.cursor, 0);

        inspector.empezar("0.55");
        inspector.escribir('6');
        assert_eq!(inspector.texto(), Some("0.556"));
        inspector.borrar();
        inspector.borrar();
        assert_eq!(inspector.texto(), Some("0.5"));
        inspector.cancelar();
        assert_eq!(inspector.texto(), None);
    }
}
```

```rust
// src/crates/jevalan-edit/src/edicion.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    /// El `choice` mínimo de un flujo, para las pruebas de las opciones.
    const CHOICE: &str = r#"
defaults: { backend: kev, model: "kev-latest" }
start: kind
nodes:
  kind:
    type: choice
    instructions: "¿Qué es?"
    criteria: { a: "A", b: "B" }
    out: { a: allow, b: allow }
outputs:
  allow: { outcome: ok }
"#;

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let nombre = format!("jevalan-edicion-{}-{}", std::process::id(), crate::documento::huella("t"));
            let dir = std::env::temp_dir().join(nombre);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, nombre: &str, texto: &str) -> PathBuf {
            let ruta = self.0.join(nombre);
            std::fs::write(&ruta, texto).unwrap();
            ruta
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Un borrador listo para editar, con el catálogo de `config/lab/config.local.yaml`.
    fn borrador(texto: &str, nombre: &str) -> (Tmp, Borrador) {
        let tmp = Tmp::new();
        let ruta = tmp.put(nombre, texto);
        let mut borrador = Borrador::nuevo(Documento::abrir(&ruta).unwrap());
        borrador.catalogo(vec!["kev".into(), "laya".into()], "kev".into());
        borrador.revisar();
        (tmp, borrador)
    }

    #[test]
    fn el_catalogo_de_backends_es_el_que_juzga_los_backends() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
        // Sin catálogo, el mismo flujo no valida: no es que el flujo cambie, es que no se sabe.
        borrador.catalogo(Vec::new(), "ollama".into());
        borrador.revisar();
        assert!(!borrador.validez.ok);
        assert!(borrador.validez.error.as_deref().unwrap().contains("backend desconocido"), "{:?}", borrador.validez);
    }

    #[test]
    fn editar_una_regla_route_deja_el_borrador_invalido_y_señala_la_regla() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        borrador.campo("risks", &Campo::RouteWhen(1), "answers.risks.destructive >=").unwrap();
        assert!(!borrador.validez.ok);
        assert_eq!(borrador.validez.nodo.as_deref(), Some("risks.route"));
        assert!(borrador.guardar().is_err(), "no se guarda un flujo inválido (D5)");

        // El cambio del guion manual: 0.55 → 0.6 en la regla del `ask`.
        let cuando = "answers.risks.destructive >= 0.6 || answers.risks.exfiltration >= 0.6 || answers.risks.privilege >= 0.6 || answers.risks.secret_exposure >= 0.6";
        borrador.campo("risks", &Campo::RouteWhen(1), cuando).unwrap();
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
        assert_eq!(borrador.guardar().unwrap(), 1, "y entonces sí se guarda, y solo el nodo tocado");
        assert!(std::fs::read_to_string(borrador.doc.ruta()).unwrap().contains(">= 0.6"));
    }

    #[test]
    fn un_umbral_que_no_es_numero_no_se_acepta_y_no_toca_el_borrador() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        let antes = borrador.valor("risks", &Campo::Backend).unwrap();
        let error = borrador.campo("risks", &Campo::MinConfidence, "mucha").unwrap_err();
        assert!(error.contains("no es un número"), "{error}");
        assert_eq!(borrador.valor("risks", &Campo::Backend).unwrap(), antes);
        assert!(borrador.validez.ok, "y el flujo sigue válido: {:?}", borrador.validez);
    }

    #[test]
    fn anadir_una_opcion_deja_su_puerto_sin_cablear_y_quitar_se_lo_lleva() {
        let (_tmp, mut borrador) = borrador(CHOICE, "kind.yaml");
        assert!(borrador.validez.ok, "{:?}", borrador.validez);

        borrador.anadir_opcion("kind", "c").unwrap();
        assert_eq!(borrador.validez.error.as_deref(), Some("kind no cablea el puerto \"c\""));

        borrador.quitar_opcion("kind", "c").unwrap();
        assert!(borrador.validez.ok, "{:?}", borrador.validez);

        // Un `batch` no tiene opciones: lo dice en vez de inventárselas.
        let (_tmp, mut de_batch) = borrador(LOCAL, "tool-risk-local.yaml");
        assert!(de_batch.anadir_opcion("risks", "otra").is_err());
    }

    #[test]
    fn el_nodo_culpable_lo_nombra_el_parser() {
        assert_eq!(nodo_de(&FlowError::MissingPort { node: "kind".into(), port: "c".into() }), Some("kind".into()));
        assert_eq!(nodo_de(&FlowError::Cycle("a".into())), Some("a".into()));
        // Los errores del flujo entero no señalan a nadie.
        assert_eq!(nodo_de(&FlowError::UnknownStart("nadie".into())), None);
        assert_eq!(nodo_de(&FlowError::Yaml("basura".into())), None);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'; cargo test -p jevalan-edit inspector:: edicion::`
Expected: FAIL de compilación: `use of undeclared crate or module 'inspector'` / `'edicion'`.

- [ ] **Step 3: Write the inspector**

```rust
// src/crates/jevalan-edit/src/inspector.rs
//! Inspector: las filas editables del nodo seleccionado y el campo que se está escribiendo.

use jevalan_flow::{Criteria, NodeDef, NodeType};

/// Campo editable de un nodo, tal como lo recorre el inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Campo {
    Instructions,
    /// La expresión CEL de un `rule`.
    When,
    /// El umbral de un `noul`.
    Threshold,
    MinConfidence,
    Backend,
    Model,
    /// La `when` de la regla `route` número `indice`.
    RouteWhen(usize),
    /// El destino de la regla `route` número `indice`.
    RouteTo(usize),
    /// El destino del `else` de un `batch`.
    Else,
    /// La descripción de la opción `clave` de un `choice` (o de un criterio de un `noul`).
    Opcion(String),
    /// El nombre del nivel `indice` de un `score`.
    Nivel(usize),
}

/// Una fila del inspector: su campo, su etiqueta y el valor que hoy tiene.
#[derive(Debug, Clone, PartialEq)]
pub struct Fila {
    pub campo: Campo,
    pub etiqueta: String,
    pub valor: String,
}

/// Las filas que el inspector ofrece para `def`, en el orden en que se recorren.
pub fn filas(def: &NodeDef) -> Vec<Fila> {
    let fila = |campo, etiqueta: String, valor: String| Fila { campo, etiqueta, valor };
    let mut filas = vec![fila(Campo::Instructions, "instructions".into(), def.instructions.clone())];
    match def.ty {
        NodeType::Rule => filas.push(fila(Campo::When, "when".into(), def.when.clone().unwrap_or_default())),
        NodeType::Noul => {
            filas.push(fila(Campo::Threshold, "threshold".into(), numero(def.threshold)));
            filas.extend(criterios(&def.criteria));
        }
        NodeType::Choice => filas.extend(criterios(&def.criteria)),
        NodeType::Score => {
            if let Some(Criteria::Levels(niveles)) = &def.criteria {
                for (i, nivel) in niveles.iter().enumerate() {
                    filas.push(fila(Campo::Nivel(i), format!("nivel {i}"), nivel.clone()));
                }
            }
        }
        NodeType::Batch => {
            for (i, regla) in def.route.iter().enumerate() {
                filas.push(fila(Campo::RouteWhen(i), format!("route {i} when"), regla.when.clone()));
                filas.push(fila(Campo::RouteTo(i), format!("route {i} to"), regla.to.clone()));
            }
            filas.push(fila(Campo::Else, "else".into(), def.else_branch.clone().unwrap_or_default()));
        }
    }
    // Un `rule` no lleva backend, modelo ni umbral de confianza: los pone el motor.
    if !matches!(def.ty, NodeType::Rule) {
        filas.push(fila(Campo::MinConfidence, "min_confidence".into(), numero(def.min_confidence)));
        filas.push(fila(Campo::Backend, "backend".into(), def.backend.clone().unwrap_or_default()));
        filas.push(fila(Campo::Model, "model".into(), def.model.clone().unwrap_or_default()));
    }
    filas
}

/// Las filas de los criterios de un `choice` o de un `noul`.
fn criterios(criteria: &Option<Criteria>) -> Vec<Fila> {
    match criteria {
        Some(Criteria::Options(m)) => m
            .iter()
            .map(|(clave, texto)| Fila {
                campo: Campo::Opcion(clave.clone()),
                etiqueta: format!("criterio {clave}"),
                valor: texto.clone().unwrap_or_default(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Un número como texto; vacío si no lo hay.
fn numero(valor: Option<f64>) -> String {
    valor.map_or(String::new(), |v| v.to_string())
}

/// El cursor del inspector y el texto que se está escribiendo.
#[derive(Debug, Default)]
pub struct Inspector {
    /// Fila seleccionada.
    pub cursor: usize,
    /// Texto en curso del campo que se edita; `None` si no se está editando.
    pub edicion: Option<String>,
}

impl Inspector {
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Mantiene el cursor dentro de las filas que hay.
    pub fn ajustar(&mut self, filas: usize) {
        self.cursor = self.cursor.min(filas.saturating_sub(1));
    }

    pub fn bajar(&mut self, filas: usize) {
        if filas > 0 {
            self.cursor = (self.cursor + 1).min(filas - 1);
        }
    }

    pub fn subir(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// Empieza a editar el valor que se le da, que es el de la fila seleccionada.
    pub fn empezar(&mut self, valor: &str) {
        self.edicion = Some(valor.to_string());
    }

    pub fn cancelar(&mut self) {
        self.edicion = None;
    }

    /// Escribe un carácter al final del texto en curso; sin edición, no hace nada.
    pub fn escribir(&mut self, c: char) {
        if let Some(texto) = &mut self.edicion {
            texto.push(c);
        }
    }

    /// Borra el último carácter del texto en curso.
    pub fn borrar(&mut self) {
        if let Some(texto) = &mut self.edicion {
            texto.pop();
        }
    }

    /// El texto en curso, si se está editando.
    pub fn texto(&self) -> Option<&str> {
        self.edicion.as_deref()
    }
}
```

- [ ] **Step 4: Write the draft operations**

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod documento;
pub mod edicion;
pub mod grafo;
pub mod inspector;
pub mod patch;
```

```rust
// src/crates/jevalan-edit/src/edicion.rs
//! Borrador: las operaciones de edición sobre el `FlowDef` en curso y su validación con el parser real.

use crate::documento::Documento;
use crate::inspector::Campo;
use jevalan_flow::{Criteria, FlowError, NodeDef, NodeType, parse};

/// El veredicto de la validación en curso.
#[derive(Debug, Clone, PartialEq)]
pub struct Validez {
    pub ok: bool,
    /// El mensaje del `FlowError` real, tal cual.
    pub error: Option<String>,
    /// Nodo que el parser señala, si el error nombra uno.
    pub nodo: Option<String>,
}

impl Validez {
    fn valido() -> Self {
        Self { ok: true, error: None, nodo: None }
    }

    fn invalido(error: String, nodo: Option<String>) -> Self {
        Self { ok: false, error: Some(error), nodo }
    }
}

/// El borrador: el documento y el veredicto del parser sobre él.
pub struct Borrador {
    pub doc: Documento,
    /// Catálogo de backends del daemon, que llega por el bus; sin él, la validación local no sabe
    /// juzgar los backends y lo dirá.
    backends: Vec<String>,
    backend_por_defecto: String,
    pub validez: Validez,
}

impl Borrador {
    pub fn nuevo(doc: Documento) -> Self {
        Self { doc, backends: Vec::new(), backend_por_defecto: String::new(), validez: Validez::valido() }
    }

    /// El catálogo de backends que el daemon declaró por el bus.
    pub fn catalogo(&mut self, backends: Vec<String>, por_defecto: String) {
        self.backends = backends;
        self.backend_por_defecto = por_defecto;
    }

    /// El nombre del flujo, que es el tallo del fichero.
    pub fn nombre(&self) -> String {
        self.doc.nombre()
    }

    /// Revalida el borrador con el parser real (D6). El nodo culpable sale señalado.
    pub fn revisar(&mut self) {
        self.validez = self.juzgar();
    }

    /// El veredicto del parser real sobre el YAML en curso.
    fn juzgar(&self) -> Validez {
        let backends: Vec<&str> = self.backends.iter().map(String::as_str).collect();
        match parse(&self.nombre(), &self.doc.yaml(), &backends, &self.backend_por_defecto) {
            Ok(_) => Validez::valido(),
            Err(e) => Validez::invalido(e.to_string(), nodo_de(&e)),
        }
    }

    /// Edita un campo de un nodo. Un texto vacío borra el campo opcional.
    pub fn campo(&mut self, nodo: &str, campo: &Campo, valor: &str) -> Result<(), String> {
        if let Some(razon) = self.doc.solo_lectura() {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match campo {
            Campo::Instructions => d.instructions = valor.to_string(),
            Campo::When => d.when = opcion(valor),
            Campo::Threshold => d.threshold = numero(valor)?,
            Campo::MinConfidence => d.min_confidence = numero(valor)?,
            Campo::Backend => d.backend = opcion(valor),
            Campo::Model => d.model = opcion(valor),
            Campo::Else => d.else_branch = opcion(valor),
            Campo::RouteWhen(i) => {
                let regla = d.route.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene una regla route {i}"))?;
                regla.when = valor.to_string();
            }
            Campo::RouteTo(i) => {
                let regla = d.route.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene una regla route {i}"))?;
                regla.to = valor.to_string();
            }
            Campo::Opcion(clave) => match &mut d.criteria {
                Some(Criteria::Options(m)) => {
                    let entrada = m.get_mut(clave).ok_or_else(|| format!("{nodo} no declara el criterio {clave}"))?;
                    *entrada = opcion(valor);
                }
                _ => return Err(format!("{nodo} no declara criterios con opciones")),
            },
            Campo::Nivel(i) => match &mut d.criteria {
                Some(Criteria::Levels(niveles)) => {
                    if valor.trim().is_empty() {
                        return Err("un nivel sin nombre no vale".into());
                    }
                    let nivel = niveles.get_mut(*i).ok_or_else(|| format!("{nodo} no tiene un nivel {i}"))?;
                    *nivel = valor.to_string();
                }
                _ => return Err(format!("{nodo} no declara niveles")),
            },
        }
        self.revisar();
        Ok(())
    }

    /// El valor que hoy tiene un campo, para que el inspector lo muestre y lo edite.
    pub fn valor(&self, nodo: &str, campo: &Campo) -> Option<String> {
        let d = self.doc.def().nodes.get(nodo)?;
        Some(match campo {
            Campo::Instructions => d.instructions.clone(),
            Campo::When => d.when.clone().unwrap_or_default(),
            Campo::Threshold => numero_texto(d.threshold),
            Campo::MinConfidence => numero_texto(d.min_confidence),
            Campo::Backend => d.backend.clone().unwrap_or_default(),
            Campo::Model => d.model.clone().unwrap_or_default(),
            Campo::Else => d.else_branch.clone().unwrap_or_default(),
            Campo::RouteWhen(i) => d.route.get(*i)?.when.clone(),
            Campo::RouteTo(i) => d.route.get(*i)?.to.clone(),
            Campo::Opcion(clave) => match &d.criteria {
                Some(Criteria::Options(m)) => m.get(clave).cloned().flatten().unwrap_or_default(),
                _ => return None,
            },
            Campo::Nivel(i) => match &d.criteria {
                Some(Criteria::Levels(l)) => l.get(*i)?.clone(),
                _ => return None,
            },
        })
    }

    /// Añade una opción a un `choice` (o un criterio `true`/`false` a un `noul`). El puerto nace **sin
    /// cablear**: el parser lo denuncia hasta que se recablee, que es la verdad y no un apaño.
    pub fn anadir_opcion(&mut self, nodo: &str, clave: &str) -> Result<(), String> {
        let clave = clave.trim();
        if clave.is_empty() {
            return Err("la opción necesita nombre".into());
        }
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match &mut d.criteria {
            Some(Criteria::Options(m)) => {
                if m.contains_key(clave) {
                    return Err(format!("la opción {clave} ya existe en {nodo}"));
                }
                m.insert(clave.to_string(), None);
            }
            Some(Criteria::Levels(_)) => return Err(format!("{nodo} es un score: tiene niveles, no opciones")),
            None => return Err(format!("{nodo} no declara criteria; escríbelo a mano en el fichero")),
        }
        self.revisar();
        Ok(())
    }

    /// Quita una opción y su puerto: sin la opción, el puerto ya no existe para el parser.
    pub fn quitar_opcion(&mut self, nodo: &str, clave: &str) -> Result<(), String> {
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        match &mut d.criteria {
            Some(Criteria::Options(m)) => {
                if m.remove(clave).is_none() {
                    return Err(format!("{nodo} no declara el criterio {clave}"));
                }
                d.out.remove(clave);
            }
            _ => return Err(format!("{nodo} no declara criterios con opciones")),
        }
        self.revisar();
        Ok(())
    }

    /// Guarda el borrador por parches. Se niega mientras haya un error de validación (D5).
    pub fn guardar(&mut self) -> Result<usize, String> {
        if let Some(razon) = self.doc.solo_lectura() {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        if !self.validez.ok {
            let motivo = self.validez.error.clone().unwrap_or_default();
            return Err(format!("no se guarda un flujo inválido: {motivo}"));
        }
        self.doc.guardar()
    }

    /// Recarga desde el disco, descartando el borrador.
    pub fn recargar(&mut self) -> Result<(), String> {
        self.doc.recargar()?;
        self.revisar();
        Ok(())
    }
}

/// El nodo al que un `FlowError` señala, si el error nombra uno; los del flujo entero no lo hacen.
pub fn nodo_de(e: &FlowError) -> Option<String> {
    let nodo = match e {
        FlowError::UnknownTarget { node, .. }
        | FlowError::MissingPort { node, .. }
        | FlowError::UnknownPort { node, .. }
        | FlowError::BadCriteria { node, .. }
        | FlowError::BadExpression { node, .. }
        | FlowError::BadRanges { node, .. }
        | FlowError::OutOfRange { node, .. }
        | FlowError::BadReference { node, .. }
        | FlowError::UnknownBackend { node, .. } => node,
        FlowError::MissingModel(n) => n,
        FlowError::Cycle(n) | FlowError::Unreachable(n) => n,
        FlowError::Yaml(_)
        | FlowError::BadName(_)
        | FlowError::NameClash(_)
        | FlowError::UnknownStart(_) => return None,
    };
    Some(nodo.clone())
}

/// Texto vacío es «sin valor»: así se borra un campo opcional.
fn opcion(valor: &str) -> Option<String> {
    (!valor.trim().is_empty()).then(|| valor.to_string())
}

/// Un número opcional; error si lo escrito no lo es.
fn numero(valor: &str) -> Result<Option<f64>, String> {
    let valor = valor.trim();
    if valor.is_empty() {
        return Ok(None);
    }
    valor.parse::<f64>().map(Some).map_err(|e| format!("no es un número: {valor} ({e})"))
}

/// Un número como texto; vacío si no lo hay.
fn numero_texto(valor: Option<f64>) -> String {
    valor.map_or(String::new(), |v| v.to_string())
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 20 passed`.

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-edit/src/inspector.rs src/crates/jevalan-edit/src/edicion.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): inspeccionar y editar los campos de un nodo con el parser como juez"
```

### Task 7: Añadir, borrar y recablear nodos

**Files:**
- Modify: `src/crates/jevalan-edit/src/edicion.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/edicion.rs`

**Interfaces:**
- Consumes: `crate::edicion::{Borrador, Validez}`; `jevalan_flow::{NodeDef, NodeType, Criteria, RouteDef, ERROR, LOW_CONFIDENCE}`.
- Produces: `edicion::TIPOS: [NodeType; 5]`, y en `Borrador`: `anadir(NodeType) -> Result<String, String>`, `borrar(&str) -> Result<(), String>`, `referencias(&str) -> Vec<String>`, `cablear(&str, &str, &str) -> Result<(), String>`, `destinos() -> Vec<String>`; más `edicion::nodo_nuevo(NodeType) -> NodeDef`.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-edit/src/edicion.rs — añade a `mod tests`
    #[test]
    fn un_nodo_nuevo_nace_sin_cablear_y_el_parser_lo_dice() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        let nombre = borrador.anadir(NodeType::Noul).unwrap();
        assert_eq!(nombre, "nuevo-1");
        assert!(!borrador.validez.ok, "un nodo sin cablear no vale, y eso es lo que se quiere saber");
        assert_eq!(borrador.validez.nodo.as_deref(), Some("nuevo-1"));
        assert_eq!(borrador.validez.error.as_deref(), Some("nuevo-1 no cablea el puerto \"true\""));

        // Se le cablean sus puertos y ya solo le falta que alguien lo alcance.
        for puerto in ["true", "false"] {
            borrador.cablear(&nombre, puerto, "allow").unwrap();
        }
        assert_eq!(borrador.validez.error.as_deref(), Some("el nodo nuevo-1 no es alcanzable desde start"));

        // Un `batch` nace con una pregunta y una regla, vacías, para poder llenarlas desde el inspector.
        let batch = borrador.anadir(NodeType::Batch).unwrap();
        let d = &borrador.doc.def().nodes[&batch];
        assert_eq!(d.questions.keys().collect::<Vec<_>>(), ["pregunta_1"]);
        assert_eq!(d.route.len(), 1);
        assert_eq!(d.route[0].when, "true");
    }

    #[test]
    fn borrar_un_nodo_referenciado_se_rechaza_y_lista_los_puertos() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        let error = borrador.borrar("risks").unwrap_err();
        assert_eq!(error, "no se puede borrar risks: lo referencian pipe_sh.false");

        // `rm_root` es el `start`: tampoco se va sin más.
        let error = borrador.borrar("rm_root").unwrap_err();
        assert!(error.contains("start"), "{error}");

        // Una salida no es un nodo, y sus referencias se listan igual.
        let error = borrador.borrar("allow").unwrap_err();
        assert!(error.contains("risks.else"), "{error}");
    }

    #[test]
    fn cablear_exige_un_destino_que_exista_y_deja_el_borrador_valido() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        assert_eq!(borrador.destinos().len(), 9, "tres nodos y seis salidas");
        assert!(borrador.cablear("rm_root", "true", "ninguno").is_err());

        borrador.cablear("rm_root", "true", "allow").unwrap();
        assert_eq!(borrador.doc.def().nodes["rm_root"].out["true"], "allow");
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
    }

    #[test]
    fn borrar_un_nodo_sin_referencias_reescribe_solo_lo_tocado() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        // Se recablea el puerto que lo referenciaba, y entonces sí se puede borrar.
        borrador.cablear("pipe_sh", "false", "allow").unwrap();
        borrador.borrar("risks").unwrap();
        assert!(borrador.validez.ok, "{:?}", borrador.validez);
        assert_eq!(borrador.guardar().unwrap(), 2, "el puerto recableado y el nodo borrado");

        let texto = std::fs::read_to_string(borrador.doc.ruta()).unwrap();
        let leido: jevalan_flow::FlowDef = serde_yaml::from_str(&texto).unwrap();
        assert!(!leido.nodes.contains_key("risks"), "el borrado se llevó su tramo: {texto}");
        assert_eq!(leido.nodes["pipe_sh"].out["false"], "allow", "y el puerto recableado quedó escrito");
        assert!(texto.contains("# tool.risk servido en local"), "y los comentarios siguen: {texto}");
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jevalan-edit edicion::`
Expected: FAIL de compilación: `no method named 'anadir' found for struct 'Borrador'`.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-edit/src/edicion.rs — añade a los `use` y al `impl Borrador`
use jevalan_flow::RouteDef;
use std::collections::BTreeMap;

/// Los tipos que el motor ya soporta, y por tanto los que el editor puede añadir.
pub const TIPOS: [NodeType; 5] = [NodeType::Rule, NodeType::Noul, NodeType::Choice, NodeType::Score, NodeType::Batch];

    /// Añade un nodo del tipo pedido con un nombre libre (`nuevo-1`, `nuevo-2`…) y lo devuelve.
    pub fn anadir(&mut self, tipo: NodeType) -> Result<String, String> {
        if let Some(razon) = self.doc.solo_lectura() {
            return Err(format!("el YAML no se pudo leer: {razon}"));
        }
        let def = self.doc.def_mut();
        let nombre = (1..)
            .map(|n| format!("nuevo-{n}"))
            .find(|n| !def.nodes.contains_key(n) && !def.outputs.contains_key(n))
            .ok_or("no hay nombre libre para el nodo nuevo")?;
        def.nodes.insert(nombre.clone(), nodo_nuevo(tipo));
        self.revisar();
        Ok(nombre)
    }

    /// Borra un nodo. Se niega si algún puerto, regla `route`, `else` o el `start` lo referencia, y
    /// los lista: borrar a ciegas dejaría el flujo con un destino que no existe.
    pub fn borrar(&mut self, nodo: &str) -> Result<(), String> {
        if !self.doc.def().nodes.contains_key(nodo) {
            return Err(format!("nodo desconocido: {nodo}"));
        }
        let referencias = self.referencias(nodo);
        if !referencias.is_empty() {
            return Err(format!("no se puede borrar {nodo}: lo referencian {}", referencias.join(", ")));
        }
        self.doc.def_mut().nodes.remove(nodo);
        self.revisar();
        Ok(())
    }

    /// Puertos, reglas `route`, `else` y `start` que apuntan a `nodo`.
    pub fn referencias(&self, nodo: &str) -> Vec<String> {
        let def = self.doc.def();
        let mut referencias = Vec::new();
        if def.start == nodo {
            referencias.push("start".to_string());
        }
        for (nombre, d) in &def.nodes {
            for (puerto, destino) in &d.out {
                if destino == nodo {
                    referencias.push(format!("{nombre}.{puerto}"));
                }
            }
            for (i, regla) in d.route.iter().enumerate() {
                if regla.to == nodo {
                    referencias.push(format!("{nombre}.route[{i}]"));
                }
            }
            if d.else_branch.as_deref() == Some(nodo) {
                referencias.push(format!("{nombre}.else"));
            }
        }
        referencias
    }

    /// Cablea `puerto` de `nodo` al destino pedido; el destino ha de existir en el borrador.
    pub fn cablear(&mut self, nodo: &str, puerto: &str, destino: &str) -> Result<(), String> {
        if !self.destinos().iter().any(|d| d == destino) {
            return Err(format!("destino desconocido: {destino}"));
        }
        let destino = destino.to_string();
        let puerto = puerto.to_string();
        let d = self.doc.def_mut().nodes.get_mut(nodo).ok_or_else(|| format!("nodo desconocido: {nodo}"))?;
        d.out.insert(puerto, destino);
        self.revisar();
        Ok(())
    }

    /// Los destinos posibles: los nodos y las salidas del borrador, por orden de nombre.
    pub fn destinos(&self) -> Vec<String> {
        let def = self.doc.def();
        let mut destinos: Vec<String> = def.nodes.keys().cloned().collect();
        destinos.extend(def.outputs.keys().cloned());
        destinos
    }
```

```rust
// src/crates/jevalan-edit/src/edicion.rs — al final
/// Un nodo nuevo del tipo pedido, con lo mínimo para que el parser lo juzgue. Nace **sin cablear** a
/// propósito: sus puertos se ven en el grafo y el parser pide que se cableen. Un `batch` nace con una
/// pregunta y una regla, vacías, porque sin ellas no habría nada que editar en el inspector.
pub fn nodo_nuevo(tipo: NodeType) -> NodeDef {
    NodeDef {
        ty: tipo,
        instructions: String::new(),
        // Un `rule` sin `when` no vale, y el parser lo dice; se deja vacío para que se escriba.
        when: (tipo == NodeType::Rule).then(String::new),
        criteria: match tipo {
            NodeType::Choice => Some(Criteria::Options(BTreeMap::from([
                ("opcion-1".to_string(), None),
                ("opcion-2".to_string(), None),
            ]))),
            NodeType::Score => Some(Criteria::Levels(vec!["bajo".to_string(), "alto".to_string()])),
            _ => None,
        },
        threshold: None,
        backend: None,
        model: None,
        min_confidence: None,
        questions: match tipo {
            // Una pregunta no puede ser `rule` ni `batch`: es un `noul`, que es la forma más simple.
            NodeType::Batch => BTreeMap::from([("pregunta_1".to_string(), nodo_nuevo(NodeType::Noul))]),
            _ => BTreeMap::new(),
        },
        route: match tipo {
            NodeType::Batch => vec![RouteDef { when: "true".to_string(), to: String::new() }],
            _ => Vec::new(),
        },
        else_branch: None,
        out: BTreeMap::new(),
    }
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 24 passed`.

- [ ] **Step 5: Commit**

```bash
git add src/crates/jevalan-edit/src/edicion.rs
git commit -m "feat(editor): añadir, borrar y recablear nodos sin romper el flujo"
```

### Task 8: La telemetría en vivo

**Files:**
- Create: `src/crates/jevalan-edit/src/telemetria.rs`
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/telemetria.rs`

**Interfaces:**
- Consumes: `jevalan_tui::live::spawn(String, Option<String>) -> Receiver<Feed>`; `jevalan_tui::screen::{Feed, SourceStatus}`; `jevalan_tui::flow_activity::FlowActivity`; `jevalan_events::{Event, EventKind}`.
- Produces: `telemetria::Telemetria { activity: FlowActivity, estado: Estado, ultimo: Option<String>, backends: Vec<String> }` con `conectar(url: &str, token: Option<&str>, nombre: &str) -> Self`, `apagada(nombre: &str) -> Self`, `latir(Instant) -> bool`; `telemetria::Estado::{Conectando, Conectado, Caido(String), Apagado}`; `telemetria::BORRADOR: &str` y `telemetria::es_borrador(&str) -> bool`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan-edit/src/telemetria.rs — al final del fichero
#[cfg(test)]
mod tests {
    use super::*;
    use jevalan_events::new_event;
    use serde_json::json;

    fn flujo() -> Flow {
        jevalan_flow::parse("tool-risk-local", include_str!("../../../config/flows/tool-risk-local.yaml"), &["kev"], "kev")
            .unwrap()
    }

    fn evento(kind: EventKind) -> Event {
        new_event("t", 1, "test", kind)
    }

    fn cargado(flujo: &Flow) -> Event {
        evento(EventKind::FlowLoaded {
            flow: flujo.name.clone(),
            nodes: flujo.nodes.len() as u32,
            definition: serde_json::to_value(flujo).unwrap(),
        })
    }

    fn decidido(flow: &str, outcome: &str, duration_ms: u64) -> Event {
        evento(EventKind::DecisionMade { flow: flow.into(), outcome: outcome.into(), path_len: 3, duration_ms })
    }

    /// Una telemetría sin bus, ya conectada, para poder anotar eventos a mano.
    fn sorda(nombre: &str) -> Telemetria {
        let mut telemetria = Telemetria::apagada(nombre);
        telemetria.estado = Estado::Conectado;
        telemetria
    }

    #[test]
    fn el_ultimo_evento_del_flujo_publicado_va_a_la_banda() {
        let flujo = flujo();
        let mut telemetria = sorda("tool-risk-local");
        telemetria.anotar(&cargado(&flujo), Instant::now());
        telemetria.anotar(&decidido("tool-risk-local", "allow", 274), Instant::now());
        assert_eq!(telemetria.ultimo.as_deref(), Some("allow 274 ms"));
    }

    #[test]
    fn los_eventos_de_un_borrador_ni_manchan_la_banda_ni_cuentan_como_flujo() {
        let mut telemetria = sorda("tool-risk-local");
        telemetria.anotar(&decidido("tool-risk-local (borrador)", "deny", 9), Instant::now());
        assert_eq!(telemetria.ultimo, None, "la decisión de un borrador no es la del flujo publicado");
        // Y los de otro flujo tampoco: la banda habla del que se edita.
        telemetria.anotar(&decidido("agent-guard", "deny", 9), Instant::now());
        assert_eq!(telemetria.ultimo, None);
        assert!(es_borrador("tool-risk-local (borrador)") && !es_borrador("tool-risk-local"));
    }

    #[test]
    fn el_catalogo_de_backends_y_la_actividad_llegan_por_el_bus() {
        let mut telemetria = sorda("tool-risk-local");
        telemetria.anotar(&evento(EventKind::Backends { backends: vec!["kev".into(), "laya".into()] }), Instant::now());
        assert_eq!(telemetria.backends, ["kev", "laya"]);

        let ahora = Instant::now();
        let flujo = flujo();
        telemetria.anotar(&cargado(&flujo), ahora);
        telemetria.anotar(
            &evento(EventKind::NodeEnd {
                flow: "tool-risk-local".into(),
                node: "rm_root".into(),
                answer: json!(true),
                confidence: 1.0,
                port: "true".into(),
            }),
            ahora,
        );
        assert_eq!(telemetria.activity.edge_count("tool-risk-local", "rm_root", "true"), 1);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p jevalan-edit telemetria::`
Expected: FAIL de compilación: `use of undeclared crate or module 'telemetria'`.

- [ ] **Step 3: Write minimal implementation**

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod documento;
pub mod edicion;
pub mod grafo;
pub mod inspector;
pub mod patch;
pub mod telemetria;
```

```rust
// src/crates/jevalan-edit/src/telemetria.rs
//! Telemetría en vivo: el bus del daemon, para ver qué está decidiendo el flujo publicado.

use jevalan_events::{Event, EventKind};
use jevalan_flow::Flow;
use jevalan_tui::flow_activity::FlowActivity;
use jevalan_tui::live;
use jevalan_tui::screen::{Feed, SourceStatus};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

/// El sufijo con el que un borrador firma sus eventos (sección 5 de la spec).
pub const BORRADOR: &str = " (borrador)";

/// ¿El evento lo firma un borrador y no el flujo publicado?
pub fn es_borrador(flow: &str) -> bool {
    flow.ends_with(BORRADOR)
}

/// Estado de la conexión con el bus, tal como lo cuenta la banda inferior.
#[derive(Debug, Clone, PartialEq)]
pub enum Estado {
    Conectando,
    Conectado,
    Caido(String),
    /// Sin bus: se pidió `--no-events`, o no hay daemon al que escuchar.
    Apagado,
}

/// Lo que el editor sabe del daemon por el bus de eventos.
pub struct Telemetria {
    rx: Option<Receiver<Feed>>,
    /// Nombre del flujo que se edita: solo sus decisiones van a la banda.
    nombre: String,
    /// Flujos vigentes por `FLOW_LOADED`: `FlowActivity` los necesita para reconocer sus nodos.
    flows: BTreeMap<String, Arc<Flow>>,
    /// Recorridos de las aristas y paquetes en vuelo del flujo publicado.
    pub activity: FlowActivity,
    pub estado: Estado,
    /// Resumen del último evento del flujo publicado, para la banda inferior.
    pub ultimo: Option<String>,
    /// Catálogo de backends que el daemon declaró. Es el que usa la validación local cuando el daemon
    /// no responde: el evento `BACKENDS` solo trae sus nombres.
    pub backends: Vec<String>,
}

impl Telemetria {
    /// Se conecta al bus del daemon, que reintenta con paciencia, como el dashboard.
    pub fn conectar(url: &str, token: Option<&str>, nombre: &str) -> Self {
        let mut telemetria = Self::apagada(nombre);
        telemetria.rx = Some(live::spawn(url.to_string(), token.map(str::to_string)));
        telemetria.estado = Estado::Conectando;
        telemetria
    }

    /// Sin bus: el editor funciona igual, solo que sin telemetría.
    pub fn apagada(nombre: &str) -> Self {
        Self {
            rx: None,
            nombre: nombre.to_string(),
            flows: BTreeMap::new(),
            activity: FlowActivity::new(),
            estado: Estado::Apagado,
            ultimo: None,
            backends: Vec::new(),
        }
    }

    /// Consume lo que haya llegado por el bus; devuelve `true` si algo cambió.
    pub fn latir(&mut self, ahora: Instant) -> bool {
        let mut cambio = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(Feed::Event(e)) => {
                        self.anotar(&e, ahora);
                        cambio = true;
                    }
                    Ok(Feed::Status(s)) => {
                        self.estado = match s {
                            SourceStatus::Connecting => Estado::Conectando,
                            SourceStatus::Connected => Estado::Conectado,
                            SourceStatus::Disconnected(motivo) => Estado::Caido(motivo),
                        };
                        cambio = true;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.estado = Estado::Caido("el bus se cerró".into());
                        break;
                    }
                }
            }
        }
        // Los paquetes de las aristas caducan solos: hay que retirarlos para que la pantalla siga.
        if self.activity.has_packets() {
            self.activity.tick(ahora);
            cambio = true;
        }
        cambio
    }

    /// Anota un evento: el catálogo de backends, los flujos vigentes y lo último que decidió el flujo
    /// publicado. Un borrador no cuenta como decisión publicada, y `FlowActivity` lo ignora solo,
    /// porque su nombre no está entre los flujos vigentes.
    fn anotar(&mut self, e: &Event, ahora: Instant) {
        match &e.kind {
            EventKind::Backends { backends } => self.backends = backends.clone(),
            EventKind::FlowLoaded { flow, definition, .. } => {
                if let Ok(f) = serde_json::from_value::<Flow>(definition.clone()) {
                    self.flows.insert(flow.clone(), Arc::new(f));
                }
            }
            EventKind::FlowRemoved { flow } => {
                self.flows.remove(flow);
            }
            EventKind::DecisionMade { flow, outcome, duration_ms, .. }
                if flow == &self.nombre && !es_borrador(flow) =>
            {
                self.ultimo = Some(format!("{outcome} {duration_ms} ms"));
            }
            _ => {}
        }
        self.activity.on_event(&self.flows, e, ahora);
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 27 passed`.

- [ ] **Step 5: Commit**

```bash
git add src/crates/jevalan-edit/src/telemetria.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): la telemetría del bus, sin confundir el borrador con el flujo publicado"
```

### Task 9: El cliente del daemon y la caída al parser local

**Files:**
- Create: `src/crates/jevalan-edit/src/daemon.rs`
- Modify: `src/crates/jevalan-edit/src/edicion.rs` (el cliente y el aviso de validación local)
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/daemon.rs` y `src/crates/jevalan-edit/src/edicion.rs`

**Interfaces:**
- Consumes: `jevalan_flow::{parse, Flow}`; `reqwest`; `tokio::runtime::Runtime`; `crate::documento::Documento`.
- Produces: `daemon::{Cliente, Veredicto}` con `Cliente::nuevo(base: &str, token: Option<String>) -> Result<Cliente, String>`, `Cliente::validar(&self, flow: &str, yaml: &str) -> Result<Veredicto, String>`, `Veredicto { ok: bool, error: Option<String>, flow: Option<Flow> }`; en `Borrador`: el campo privado `cliente`, `con_daemon(Option<Cliente>)`, el campo público `aviso_validacion: Option<String>` y un `revisar()` que pregunta al daemon y cae al parser local.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-edit/src/daemon.rs — al final del fichero
/// Servidor de mentira y puerto muerto, para las pruebas de este módulo y de quien usa el cliente.
#[cfg(test)]
pub(crate) mod pruebas {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Servidor de mentira: responde `cuerpo` a cualquier POST y cierra la conexión.
    pub fn servidor(cuerpo: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for conexion in listener.incoming() {
                let Ok(mut s) = conexion else { continue };
                let mut buffer = [0u8; 4096];
                let _ = s.read(&mut buffer);
                let respuesta = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{cuerpo}",
                    cuerpo.len()
                );
                let _ = s.write_all(respuesta.as_bytes());
            }
        });
        url
    }

    /// Un puerto donde no escucha nadie: se abre y se suelta.
    pub fn puerto_muerto() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{addr}")
    }
}

#[cfg(test)]
mod tests {
    use super::pruebas::{puerto_muerto, servidor};
    use super::*;

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    #[test]
    fn validar_lee_el_veredicto_del_daemon() {
        let cliente =
            Cliente::nuevo(&servidor(r#"{"ok":false,"error":"risks.route: expresión CEL inválida: x"}"#), None).unwrap();
        let veredicto = cliente.validar("tool-risk-local", LOCAL).unwrap();
        assert!(!veredicto.ok);
        assert_eq!(veredicto.error.as_deref(), Some("risks.route: expresión CEL inválida: x"));
        assert!(veredicto.flow.is_none(), "un flujo inválido no vuelve");
    }

    #[test]
    fn validar_trae_el_flujo_cuando_el_daemon_lo_aprueba() {
        let flujo = jevalan_flow::parse("tool-risk-local", LOCAL, &["kev"], "kev").unwrap();
        let cuerpo = format!(r#"{{"ok":true,"flow":{}}}"#, serde_json::to_string(&flujo).unwrap());
        let cliente = Cliente::nuevo(&servidor(Box::leak(cuerpo.into_boxed_str())), None).unwrap();
        let veredicto = cliente.validar("tool-risk-local", LOCAL).unwrap();
        assert!(veredicto.ok);
        assert_eq!(veredicto.flow.map(|f| f.name), Some("tool-risk-local".to_string()));
    }

    #[test]
    fn sin_daemon_el_cliente_lo_dice_en_vez_de_colgarse() {
        let cliente = Cliente::nuevo(&puerto_muerto(), None).unwrap();
        let error = cliente.validar("tool-risk-local", LOCAL).unwrap_err();
        assert!(error.contains("el daemon no responde"), "{error}");
    }
}
```

```rust
// src/crates/jevalan-edit/src/edicion.rs — añade a `mod tests`
    use crate::daemon::pruebas::{puerto_muerto, servidor};

    #[test]
    fn con_daemon_manda_el_veredicto_del_daemon_y_el_nodo_lo_señala_el_parser() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        assert!(borrador.validez.ok);
        assert!(borrador.aviso_validacion.is_none());

        // Un daemon que dice que no, sobre un borrador que el parser local también rechaza.
        borrador.campo("risks", &Campo::RouteWhen(1), "answers.risks.destructive >=").unwrap();
        borrador.con_daemon(Some(Cliente::nuevo(&servidor(r#"{"ok":false,"error":"lo dice el daemon"}"#), None).unwrap()));
        borrador.revisar();
        assert!(!borrador.validez.ok);
        assert_eq!(borrador.validez.error.as_deref(), Some("lo dice el daemon"), "manda el daemon");
        assert_eq!(borrador.validez.nodo.as_deref(), Some("risks.route"), "y el nodo, el parser local");
    }

    #[test]
    fn sin_daemon_la_validacion_cae_al_parser_local_y_lo_avisa() {
        let (_tmp, mut borrador) = borrador(LOCAL, "tool-risk-local.yaml");
        borrador.con_daemon(Some(Cliente::nuevo(&puerto_muerto(), None).unwrap()));
        borrador.revisar();
        assert!(borrador.validez.ok, "el parser local aprueba el flujo: {:?}", borrador.validez);
        assert!(
            borrador.aviso_validacion.as_deref().unwrap().contains("validación local"),
            "{:?}",
            borrador.aviso_validacion
        );

        // Y con el daemon caído, un error del flujo se sigue viendo.
        borrador.campo("risks", &Campo::RouteWhen(1), "answers.risks.destructive >=").unwrap();
        assert!(!borrador.validez.ok);
        assert_eq!(borrador.validez.nodo.as_deref(), Some("risks.route"));
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jevalan-edit daemon:: edicion::`
Expected: FAIL de compilación: `use of undeclared crate or module 'daemon'` / `no method named 'con_daemon'`.

- [ ] **Step 3: Write the client**

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod daemon;
pub mod documento;
pub mod edicion;
pub mod grafo;
pub mod inspector;
pub mod patch;
pub mod telemetria;
```

```rust
// src/crates/jevalan-edit/src/daemon.rs
//! Cliente del daemon: validar el borrador sin publicarlo, con el parser local como caída.

use jevalan_flow::Flow;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::runtime::Runtime;

/// Tiempos del cliente: cortos, porque el editor no puede quedarse esperando a nadie.
const CONECTAR: Duration = Duration::from_millis(200);
const TOTAL: Duration = Duration::from_secs(1);

/// Veredicto de una validación contra el daemon.
#[derive(Debug, Clone, PartialEq)]
pub struct Veredicto {
    pub ok: bool,
    /// El mensaje del `FlowError` real, tal como lo redacta el daemon.
    pub error: Option<String>,
    /// El flujo ya validado, con los valores por defecto aplicados.
    pub flow: Option<Flow>,
}

/// Cliente de las rutas de borrador. Si el daemon no responde, el editor sigue: la validación cae al
/// parser local —que es la misma autoridad (D6)— y la banda inferior lo avisa.
pub struct Cliente {
    runtime: Runtime,
    http: reqwest::Client,
    base: String,
    token: Option<String>,
}

impl Cliente {
    /// `base` es `http://<addr>`, como lo lee `jevalan_daemon::discovery::read`.
    pub fn nuevo(base: &str, token: Option<String>) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("sin runtime para el daemon: {e}"))?;
        let http = reqwest::Client::builder()
            .connect_timeout(CONECTAR)
            .timeout(TOTAL)
            .build()
            .map_err(|e| format!("cliente HTTP inválido: {e}"))?;
        Ok(Self { runtime, http, base: base.trim_end_matches('/').to_string(), token })
    }

    /// `POST /v1/flows/validate`: el veredicto del daemon sobre el borrador. `Err` si no responde.
    pub fn validar(&self, flow: &str, yaml: &str) -> Result<Veredicto, String> {
        let respuesta = self.pedir("/v1/flows/validate", &json!({ "flow": flow, "yaml": yaml }))?;
        Ok(Veredicto {
            ok: respuesta["ok"].as_bool().unwrap_or(false),
            error: respuesta["error"].as_str().map(str::to_string),
            flow: serde_json::from_value(respuesta["flow"].clone()).ok(),
        })
    }

    /// Un POST con el token, si lo hay; error con el motivo si el daemon no contesta.
    fn pedir(&self, ruta: &str, cuerpo: &Value) -> Result<Value, String> {
        let (http, token, url) = (self.http.clone(), self.token.clone(), format!("{}{ruta}", self.base));
        self.runtime.block_on(async move {
            let mut peticion = http.post(&url).json(cuerpo);
            if let Some(token) = &token {
                peticion = peticion.bearer_auth(token);
            }
            let respuesta =
                peticion.send().await.map_err(|e| format!("el daemon no responde: {}", e.without_url()))?;
            let estado = respuesta.status();
            if !estado.is_success() {
                return Err(format!("el daemon contesta {estado}"));
            }
            respuesta.json::<Value>().await.map_err(|e| format!("respuesta ilegible: {e}"))
        })
    }
}
```

- [ ] **Step 4: Wire the client into the draft**

```rust
// src/crates/jevalan-edit/src/edicion.rs — añade a los `use` y al struct
use crate::daemon::Cliente;

pub struct Borrador {
    pub doc: Documento,
    backends: Vec<String>,
    backend_por_defecto: String,
    /// Cliente del daemon; sin él, la validación es la del parser local.
    cliente: Option<Cliente>,
    pub validez: Validez,
    /// Aviso de la banda cuando el daemon no responde y se validó en local.
    pub aviso_validacion: Option<String>,
}

    pub fn nuevo(doc: Documento) -> Self {
        Self {
            doc,
            backends: Vec::new(),
            backend_por_defecto: String::new(),
            cliente: None,
            validez: Validez::valido(),
            aviso_validacion: None,
        }
    }

    /// El cliente del daemon: con él, el veredicto es el suyo; sin él, el del parser local.
    pub fn con_daemon(&mut self, cliente: Option<Cliente>) {
        self.cliente = cliente;
    }

    /// Revalida el borrador: el veredicto del daemon si responde, y si no el del parser local (D6).
    pub fn revisar(&mut self) {
        // Un documento ilegible no se le manda a nadie: ya se sabe que no vale.
        if let Some(razon) = self.doc.solo_lectura() {
            self.validez = Validez::invalido(format!("el YAML no se pudo leer: {razon}"), None);
            return;
        }
        let yaml = self.doc.yaml();
        let local = self.juzgar();
        match self.cliente.as_ref().map(|c| c.validar(&self.nombre(), &yaml)) {
            // El daemon es la autoridad: su mensaje manda. El nodo culpable lo sigue señalando el
            // parser local, que es exactamente el que él usa.
            Some(Ok(veredicto)) => {
                self.aviso_validacion = None;
                self.validez = match (veredicto.ok, veredicto.error) {
                    (true, _) => Validez::valido(),
                    (false, error) => Validez::invalido(error.unwrap_or_default(), local.nodo),
                };
            }
            // El daemon no responde: se sigue con el parser local, y se avisa en la banda inferior.
            Some(Err(aviso)) => {
                self.aviso_validacion = Some(format!("{aviso}; validación local"));
                self.validez = local;
            }
            None => self.validez = local,
        }
    }
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 32 passed`.

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-edit/src/daemon.rs src/crates/jevalan-edit/src/edicion.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): validar contra el daemon y caer al parser local cuando no responde"
```

### Task 10: La pantalla, el estado y el bucle de terminal

**Files:**
- Create: `src/crates/jevalan-edit/src/vista.rs`
- Create: `src/crates/jevalan-edit/src/app.rs`
- Create: `src/crates/jevalan-edit/src/run.rs`
- Modify: `src/crates/jevalan-edit/src/lib.rs`
- Test: pruebas de `src/crates/jevalan-edit/src/vista.rs` y `src/crates/jevalan-edit/src/app.rs`

**Interfaces:**
- Consumes: `crate::edicion::Borrador`; `crate::grafo::{Grafo, Parada}`; `crate::inspector::{Campo, Fila, Inspector}`; `crate::telemetria::{Estado, Telemetria}`; `jevalan_tui::widgets::flow_graph::FlowGraph`; `jevalan_tui::theme`; `ratatui`.
- Produces: `vista::{dibujar(&mut Frame, &mut App), banda(&App) -> String, MIN_ANCHO, MIN_ALTO}`; `app::{App, Foco, Aviso, Menu, Fin}` con `App::nuevo(Borrador, Telemetria)`, `nodo() -> Option<(&str, &NodeDef)>`, `filas() -> Vec<Fila>`, `rehacer()`, `tecla(KeyEvent)`, `latir()`, `draw(&mut Frame)` y los campos públicos `borrador`, `grafo`, `inspector`, `telemetria`, `pintor`, `foco`, `aviso`, `aviso_banda`, `salir`, `redibujar`, `ahora`; y `run::run(App) -> io::Result<()>` (reexportado como `jevalan_edit::run`).

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-edit/src/app.rs — al final del fichero (las pruebas de la pantalla van aquí: usan el editor entero)
#[cfg(test)]
mod tests {
    use super::*;
    use crate::grafo::Parada;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyModifiers;
    use std::path::PathBuf;

    const LOCAL: &str = include_str!("../../../config/flows/tool-risk-local.yaml");

    /// Directorio temporal que se borra al soltarse.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let nombre = format!("jevalan-app-{}-{}", std::process::id(), crate::documento::huella("a"));
            let dir = std::env::temp_dir().join(nombre);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn put(&self, nombre: &str, texto: &str) -> PathBuf {
            let ruta = self.0.join(nombre);
            std::fs::write(&ruta, texto).unwrap();
            ruta
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Un editor con el flujo local abierto y sin bus.
    fn editor(texto: &str) -> (Tmp, App) {
        let tmp = Tmp::new();
        let ruta = tmp.put("tool-risk-local.yaml", texto);
        let mut borrador = Borrador::nuevo(Documento::abrir(&ruta).unwrap());
        borrador.catalogo(vec!["kev".into()], "kev".into());
        (tmp, App::nuevo(borrador, Telemetria::apagada("tool-risk-local")))
    }

    fn pinta(app: &mut App, ancho: u16, alto: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(ancho, alto)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        terminal.backend().to_string()
    }

    fn tecla(app: &mut App, code: KeyCode) {
        app.tecla(KeyEvent::new(code, KeyModifiers::NONE));
    }

    #[test]
    fn la_cabecera_y_la_banda_cuentan_el_borrador() {
        let (_tmp, mut app) = editor(LOCAL);
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("flujo: tool-risk-local"), "{texto}");
        assert!(texto.contains("sin cambios"), "{texto}");
        assert!(texto.contains("válido · 3 nodos · borrador sin publicar · sin telemetría"), "{texto}");
    }

    #[test]
    fn el_cursor_del_grafo_recorre_nodos_y_puertos() {
        let (_tmp, mut app) = editor(LOCAL);
        assert_eq!(app.grafo.parada(), Some(&Parada::Nodo("rm_root".into())));
        tecla(&mut app, KeyCode::Right);
        assert_eq!(app.grafo.puerto(), Some(("rm_root", "true")));
        // El inspector sigue mirando el mismo nodo, porque la parada es un puerto suyo.
        assert_eq!(app.nodo().map(|(n, _)| n), Some("rm_root"));
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("puerto rm_root.true"), "{texto}");
        assert!(texto.contains("nodo: rm_root (rule)"), "{texto}");
    }

    #[test]
    fn el_inspector_muestra_las_preguntas_y_las_reglas_de_un_batch() {
        let (_tmp, mut app) = editor(LOCAL);
        for _ in 0..64 {
            if app.grafo.parada() == Some(&Parada::Nodo("risks".into())) {
                break;
            }
            tecla(&mut app, KeyCode::Right);
        }
        let texto = pinta(&mut app, 110, 30);
        assert!(texto.contains("nodo: risks (batch)"), "{texto}");
        assert!(texto.contains("preguntas destructive · exfiltration · privilege · secret_exposure"), "{texto}");
        assert!(texto.contains("route 2 reglas · else: allow · error: ask_error"), "{texto}");
    }

    #[test]
    fn un_terminal_pequeño_avisa_y_no_pinta_nada_mas() {
        let (_tmp, mut app) = editor(LOCAL);
        let texto = pinta(&mut app, 40, 10);
        assert!(texto.contains("terminal demasiado pequeño"), "{texto}");
        assert!(!texto.contains("tool-risk-local"), "{texto}");
    }

    #[test]
    fn un_yaml_ilegible_se_abre_en_solo_lectura_y_sin_grafo_fantasma() {
        let (_tmp, mut app) = editor("start: [esto no es un flujo");
        let texto = pinta(&mut app, 100, 30);
        assert!(texto.contains("solo lectura: el YAML no parsea"), "{texto}");
        assert!(texto.contains("sin grafo que pintar"), "{texto}");
    }

    #[test]
    fn la_tab_recorre_las_tres_zonas() {
        let (_tmp, mut app) = editor(LOCAL);
        assert_eq!(app.foco, Foco::Grafo);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Inspector);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Banda);
        tecla(&mut app, KeyCode::Tab);
        assert_eq!(app.foco, Foco::Grafo);
    }

    #[test]
    fn la_q_sale_cuando_no_hay_nada_sin_guardar() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Char('q'));
        assert!(app.salir && app.aviso.is_none());
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'; cargo test -p jevalan-edit app::`
Expected: FAIL de compilación: `use of undeclared crate or module 'app'`.

- [ ] **Step 3: Write the screen**

```rust
// src/crates/jevalan-edit/src/lib.rs
pub mod app;
pub mod daemon;
pub mod documento;
pub mod edicion;
pub mod grafo;
pub mod inspector;
pub mod patch;
pub mod run;
pub mod telemetria;
pub mod vista;

pub use run::run;
```

```rust
// src/crates/jevalan-edit/src/vista.rs
//! Pantalla del editor: cabecera, grafo, inspector y banda inferior.

use crate::app::{App, Aviso, Foco};
use crate::grafo::Parada;
use crate::telemetria::Estado;
use jevalan_flow::NodeType;
use jevalan_tui::theme;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

/// Lo que el editor necesita para poder pintar; por debajo de esto, ni lo intenta, como la TUI.
pub const MIN_ANCHO: u16 = 76;
pub const MIN_ALTO: u16 = 20;

/// Pinta la pantalla entera: cabecera, grafo, inspector y banda inferior.
pub fn dibujar(f: &mut Frame, app: &mut App) {
    let area = f.area();
    if area.width < MIN_ANCHO || area.height < MIN_ALTO {
        let aviso = Paragraph::new("terminal demasiado pequeño").alignment(Alignment::Center);
        f.render_widget(aviso, area);
        return;
    }
    let [cabecera, grafo, inspector, banda] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(6),
        Constraint::Length(alto_inspector(app, area)),
        Constraint::Length(1),
    ])
    .areas(area);
    pinta_cabecera(f, app, cabecera);
    pinta_grafo(f, app, grafo);
    pinta_inspector(f, app, inspector);
    f.render_widget(Paragraph::new(banda(app)).style(estilo_banda(app)), banda);
}

/// El alto del inspector: sus líneas, más el marco; nunca más de media pantalla.
fn alto_inspector(app: &App, area: Rect) -> u16 {
    (lineas_inspector(app).len() as u16 + 2).clamp(4, area.height / 2)
}

/// La franja de arriba: el fichero a la izquierda y el estado del borrador a la derecha.
fn pinta_cabecera(f: &mut Frame, app: &App, area: Rect) {
    let izquierda = format!(" flujo: {} ", app.borrador.nombre());
    let cambios = app.borrador.doc.cambios().total();
    let derecha = if app.borrador.doc.solo_lectura().is_some() {
        "solo lectura: el YAML no parsea ".to_string()
    } else if cambios == 0 {
        "sin cambios ".to_string()
    } else {
        format!("borrador: {cambios} cambios sin guardar ")
    };
    f.render_widget(franja(&izquierda, &derecha, area.width), area);
}

/// El grafo, dentro de un marco; si no hay nada que pintar, lo dice en vez de inventarlo.
fn pinta_grafo(f: &mut Frame, app: &mut App, area: Rect) {
    let marco = Block::bordered()
        .title(Span::styled(format!(" {} ", app.borrador.nombre()), theme::dim()))
        .border_style(estilo_foco(app.foco == Foco::Grafo));
    let interior = marco.inner(area);
    f.render_widget(marco, area);
    if app.grafo.vacio() {
        f.render_widget(Paragraph::new("sin grafo que pintar").style(theme::dim()), interior);
        return;
    }
    let resaltado = app.grafo.resaltado(app.borrador.doc.def());
    app.pintor.select(resaltado);
    let flujo = app.grafo.flujo.clone();
    app.pintor.render(&flujo, &app.telemetria.activity, app.ahora, interior, f.buffer_mut());
}

/// El inspector del nodo seleccionado: sus campos editables y, en un `batch`, sus preguntas.
fn pinta_inspector(f: &mut Frame, app: &mut App, area: Rect) {
    let (rotulo, leyenda) = match app.nodo() {
        Some((nombre, d)) => (format!(" nodo: {nombre} "), format!("({}) ", d.ty.as_str())),
        None => (" selección ".to_string(), "(sin nodo) ".to_string()),
    };
    let marco = Block::bordered()
        .title(Line::from(vec![Span::styled(rotulo, theme::title()), Span::styled(leyenda, theme::dim())]))
        .border_style(estilo_foco(app.foco == Foco::Inspector));
    let interior = marco.inner(area);
    f.render_widget(marco, area);
    f.render_widget(Paragraph::new(lineas_inspector(app)), interior);
}

/// Las líneas del inspector: una por fila, con la seleccionada marcada, y las preguntas de un `batch`.
fn lineas_inspector(app: &App) -> Vec<Line<'static>> {
    let filas = app.filas();
    if filas.is_empty() {
        return vec![Line::styled("selecciona un nodo en el grafo", theme::dim())];
    }
    let ancho_etiqueta = filas.iter().map(|f| f.etiqueta.chars().count()).max().unwrap_or(0).min(20);
    let mut lineas: Vec<Line<'static>> = filas
        .iter()
        .enumerate()
        .map(|(i, fila)| {
            let seleccionada = i == app.inspector.cursor;
            let editando = seleccionada && app.inspector.texto().is_some();
            let valor =
                if editando { app.inspector.texto().unwrap_or_default().to_string() } else { fila.valor.clone() };
            let estilo = if seleccionada { theme::accent() } else { theme::text() };
            Line::from(vec![
                Span::styled(if seleccionada { "▶ " } else { "  " }, theme::accent()),
                Span::styled(format!("{:<ancho$} ", fila.etiqueta, ancho = ancho_etiqueta), theme::dim()),
                Span::styled(recorta(&valor, 80), estilo),
            ])
        })
        .collect();
    // Un `batch` enseña sus preguntas: se inspeccionan, y quien las juzga es el parser.
    if let Some((_, d)) = app.nodo() {
        if d.ty == NodeType::Batch {
            let preguntas: Vec<&str> = d.questions.keys().map(String::as_str).collect();
            let salida = |o: Option<&String>| o.map_or("—".to_string(), |t| t.clone());
            lineas.push(Line::styled(format!("preguntas {}", preguntas.join(" · ")), theme::dim()));
            lineas.push(Line::styled(
                format!(
                    "route {} reglas · else: {} · error: {}",
                    d.route.len(),
                    salida(d.else_branch.as_ref()),
                    salida(d.out.get("error"))
                ),
                theme::dim(),
            ));
        }
    }
    lineas
}

/// La banda inferior: validación, tamaño del borrador y lo último que se supo del daemon.
pub fn banda(app: &App) -> String {
    let estado = if app.borrador.doc.solo_lectura().is_some() {
        "solo lectura: el YAML no parsea".to_string()
    } else if app.borrador.validez.ok {
        "válido".to_string()
    } else {
        format!("inválido: {}", app.borrador.validez.error.clone().unwrap_or_default())
    };
    let nodos = app.borrador.doc.def().nodes.len();
    let cambios = app.borrador.doc.cambios().total();
    let publicacion = if cambios == 0 {
        "borrador sin publicar".to_string()
    } else {
        format!("borrador sin publicar: {cambios} cambios")
    };
    let bus = match (&app.telemetria.estado, &app.telemetria.ultimo) {
        (Estado::Apagado, _) => "sin telemetría".to_string(),
        (Estado::Conectado, Some(ultimo)) => format!("último evento: {ultimo}"),
        (Estado::Conectado, None) => "bus conectado".to_string(),
        (Estado::Conectando, _) => "bus: conectando".to_string(),
        (Estado::Caido(motivo), _) => format!("bus caído: {motivo}"),
    };
    let parada = match app.grafo.parada() {
        Some(Parada::Puerto { nodo, puerto }) => format!("puerto {nodo}.{puerto} · "),
        _ => String::new(),
    };
    let avisos: Vec<String> =
        [app.aviso_banda.clone(), app.borrador.aviso_validacion.clone()].into_iter().flatten().collect();
    let aviso = if avisos.is_empty() { String::new() } else { format!("{} · ", avisos.join(" · ")) };
    let confirmacion = match &app.aviso {
        Some(Aviso::Salir) => "¿salir con cambios sin guardar? (enter) · ",
        None => "",
    };
    format!("{confirmacion}{aviso}{parada}{estado} · {nodos} nodos · {publicacion} · {bus}")
}

/// El color del marco de una zona: el acento cuando tiene el foco.
fn estilo_foco(con_foco: bool) -> Style {
    if con_foco { theme::accent() } else { theme::dim() }
}

/// La banda se pinta en rojo cuando el borrador no vale.
fn estilo_banda(app: &App) -> Style {
    if app.borrador.doc.solo_lectura().is_some() || !app.borrador.validez.ok {
        theme::error()
    } else {
        theme::text()
    }
}

/// Una línea con el rótulo a la izquierda, el aviso a la derecha y el centro lleno de raya.
fn franja(izquierda: &str, derecha: &str, ancho: u16) -> Paragraph<'static> {
    let relleno = (ancho as usize).saturating_sub(izquierda.chars().count() + derecha.chars().count());
    Paragraph::new(Line::from(vec![
        Span::styled(izquierda.to_string(), theme::title()),
        Span::styled("─".repeat(relleno), theme::dim()),
        Span::styled(derecha.to_string(), theme::dim()),
    ]))
}

/// Recorta a `n` caracteres, con puntos suspensivos si no cabe.
fn recorta(texto: &str, n: usize) -> String {
    if texto.chars().count() <= n {
        texto.to_string()
    } else {
        texto.chars().take(n.saturating_sub(1)).chain(['…']).collect()
    }
}
```

- [ ] **Step 4: Write the state and the loop**

```rust
// src/crates/jevalan-edit/src/app.rs
//! Estado del editor: el foco, el documento abierto, su grafo y lo que se está confirmando.

use crate::edicion::Borrador;
use crate::grafo::Grafo;
use crate::inspector::{Fila, Inspector};
use crate::telemetria::Telemetria;
use crate::vista;
use jevalan_flow::NodeDef;
use jevalan_tui::widgets::flow_graph::FlowGraph;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use std::time::Instant;

/// Las tres zonas de la pantalla, en el orden en que las recorre `tab`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foco {
    Grafo,
    Inspector,
    Banda,
}

/// Lo que el editor está pidiendo confirmar.
#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    /// Salir con cambios sin guardar.
    Salir,
}

/// El estado entero del editor.
pub struct App {
    pub borrador: Borrador,
    pub grafo: Grafo,
    pub inspector: Inspector,
    pub telemetria: Telemetria,
    /// El pintor del grafo, que se reutiliza tal cual del dashboard.
    pub pintor: FlowGraph,
    pub foco: Foco,
    pub aviso: Option<Aviso>,
    /// Aviso efímero de la banda inferior.
    pub aviso_banda: Option<String>,
    pub salir: bool,
    pub redibujar: bool,
    pub ahora: Instant,
}

impl App {
    /// Arma el editor con el documento ya abierto y su telemetría.
    pub fn nuevo(mut borrador: Borrador, telemetria: Telemetria) -> Self {
        borrador.revisar();
        let mut grafo = Grafo::nuevo();
        grafo.rehacer(&borrador.nombre(), borrador.doc.def());
        Self {
            borrador,
            grafo,
            inspector: Inspector::nuevo(),
            telemetria,
            pintor: FlowGraph::new(),
            foco: Foco::Grafo,
            aviso: None,
            aviso_banda: None,
            salir: false,
            redibujar: true,
            ahora: Instant::now(),
        }
    }

    /// El nombre y la definición del nodo seleccionado, si la parada es un nodo.
    pub fn nodo(&self) -> Option<(&str, &NodeDef)> {
        let nombre = self.grafo.nodo()?;
        self.borrador.doc.def().nodes.get(nombre).map(|d| (nombre, d))
    }

    /// Las filas del inspector para el nodo seleccionado.
    pub fn filas(&self) -> Vec<Fila> {
        self.nodo().map_or_else(Vec::new, |(_, d)| crate::inspector::filas(d))
    }

    /// Rehace el grafo con el borrador y ajusta el cursor del inspector.
    pub fn rehacer(&mut self) {
        self.grafo.rehacer(&self.borrador.nombre(), self.borrador.doc.def());
        self.inspector.ajustar(self.filas().len());
        self.redibujar = true;
    }

    /// Una tecla. Las teclas de la casa valen desde cualquier zona, como en la TUI.
    pub fn tecla(&mut self, k: KeyEvent) {
        if !matches!(k.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }
        self.redibujar = true;
        if self.aviso.is_some() {
            return self.confirmar(k.code);
        }
        match k.code {
            KeyCode::Char('q') => return self.pedir_salir(),
            KeyCode::Tab => return self.cambiar_foco(),
            _ => {}
        }
        match self.foco {
            Foco::Grafo => self.tecla_grafo(k.code),
            Foco::Inspector => self.tecla_inspector(k.code),
            Foco::Banda => {}
        }
    }

    /// `tab` recorre las tres zonas: grafo, inspector y banda.
    fn cambiar_foco(&mut self) {
        self.foco = match self.foco {
            Foco::Grafo => Foco::Inspector,
            Foco::Inspector => Foco::Banda,
            Foco::Banda => Foco::Grafo,
        };
    }

    /// En el grafo, las flechas mueven la selección por nodos y por aristas.
    fn tecla_grafo(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => self.grafo.siguiente(),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => self.grafo.anterior(),
            _ => {}
        }
        self.inspector.ajustar(self.filas().len());
    }

    /// En el inspector, las flechas recorren sus filas.
    fn tecla_inspector(&mut self, code: KeyCode) {
        let filas = self.filas().len();
        match code {
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => self.inspector.bajar(filas),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => self.inspector.subir(),
            _ => {}
        }
    }

    /// `q`: se sale, avisando si hay cambios sin guardar (D5).
    fn pedir_salir(&mut self) {
        let hay_cambios = !self.borrador.doc.cambios().vacio() && self.borrador.doc.solo_lectura().is_none();
        if hay_cambios {
            self.aviso = Some(Aviso::Salir);
        } else {
            self.salir = true;
        }
    }

    /// Una tecla con confirmación pendiente: `enter` o `s` confirman, cualquier otra se queda.
    fn confirmar(&mut self, code: KeyCode) {
        match (self.aviso.take(), code) {
            (Some(Aviso::Salir), KeyCode::Enter | KeyCode::Char('s')) => self.salir = true,
            (aviso, _) => self.aviso = aviso,
        }
    }

    /// Recoge lo que llegue del bus y, si el catálogo de backends cambió, revalida.
    pub fn latir(&mut self) {
        self.ahora = Instant::now();
        let antes = self.telemetria.backends.clone();
        if self.telemetria.latir(self.ahora) {
            self.redibujar = true;
            if self.telemetria.backends != antes {
                self.borrador.catalogo(self.telemetria.backends.clone(), "ollama".into());
                self.borrador.revisar();
            }
        }
    }

    /// Pinta la pantalla entera.
    pub fn draw(&mut self, f: &mut Frame) {
        self.redibujar = false;
        vista::dibujar(f, self);
    }
}
```

```rust
// src/crates/jevalan-edit/src/run.rs
//! Bucle de terminal del editor. Copia el patrón de `jevalan_tui::run`, que está atado al dashboard.

use crate::app::App;
use ratatui::crossterm::event::{self, Event as TermEvent};
use std::io;
use std::time::Duration;

/// Bucle de terminal: lee el teclado, late con el bus y pinta solo cuando hace falta.
pub fn run(mut app: App) -> io::Result<()> {
    // `ratatui::init` deja puesto el hook que restaura el terminal si algo revienta; el editor no
    // captura el ratón (D4), así que no hay nada más que soltar al salir.
    let mut terminal = ratatui::init();
    let resultado = event_loop(&mut terminal, &mut app);
    ratatui::restore();
    resultado
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> io::Result<()> {
    loop {
        if app.redibujar {
            terminal.draw(|f| app.draw(f))?;
        }
        if event::poll(Duration::from_millis(16))? {
            loop {
                match event::read()? {
                    TermEvent::Key(k) => app.tecla(k),
                    // El aviso de «terminal demasiado pequeño» sale de comparar el área al pintar.
                    TermEvent::Resize(_, _) => app.redibujar = true,
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        app.latir();
        if app.salir {
            return Ok(());
        }
    }
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 39 passed`.

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-edit/src/vista.rs src/crates/jevalan-edit/src/app.rs src/crates/jevalan-edit/src/run.rs src/crates/jevalan-edit/src/lib.rs
git commit -m "feat(editor): la pantalla de tres zonas y su bucle de terminal"
```

### Task 11: Editar y guardar con el teclado

**Files:**
- Modify: `src/crates/jevalan-edit/src/app.rs` (teclas de edición, menús y confirmaciones)
- Modify: `src/crates/jevalan-edit/src/vista.rs` (el menú de una línea y el aviso de guardar aparte)
- Test: pruebas de `src/crates/jevalan-edit/src/app.rs`

**Interfaces:**
- Consumes: todo lo anterior, más `jevalan_flow::NodeType`, `crate::edicion::TIPOS`, `crate::inspector::Campo`, `crate::documento::Documento::{guardar_como, cambio_por_debajo}`.
- Produces: `Aviso` gana `Recargar`, `Borrar(String)` y `Ajena { ruta: PathBuf }`; `app::{Menu, Fin}` con `Menu { titulo, opciones, cursor, fin }`, `Menu::nuevo(String, Vec<String>, Fin)` y `Fin::{AnadirTipo, Cablear { nodo: String, puerto: String }}`; y en `App` los campos públicos `menu: Option<Menu>` y los métodos privados `tecla_edicion`, `confirmar_campo`, `pedir_guardar`, `pedir_recargar`, `pedir_anadir`, `pedir_borrar`, `pedir_cablear`, `tecla_menu`, `elegir`, `editado`.

- [ ] **Step 1: Write the failing tests**

```rust
// src/crates/jevalan-edit/src/app.rs — añade a `mod tests`
    use crate::inspector::Campo;
    use jevalan_flow::NodeType;

    #[test]
    fn la_e_edita_el_campo_y_el_enter_lo_confirma_en_el_borrador() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Tab);
        tecla(&mut app, KeyCode::Down);
        assert_eq!(app.filas()[app.inspector.cursor].campo, Campo::When);
        tecla(&mut app, KeyCode::Char('e'));
        assert!(app.inspector.texto().is_some(), "la edición está abierta");

        // El editor escribe al final: se borra la expresión y se escribe otra.
        for _ in 0..200 {
            tecla(&mut app, KeyCode::Backspace);
        }
        for c in "has(input.x)".chars() {
            tecla(&mut app, KeyCode::Char(c));
        }
        tecla(&mut app, KeyCode::Enter);
        assert!(app.inspector.texto().is_none(), "confirmar cierra la edición");
        assert_eq!(app.borrador.valor("rm_root", &Campo::When).as_deref(), Some("has(input.x)"));
        assert!(!app.borrador.doc.cambios().vacio(), "y queda un cambio sin guardar");
        assert!(app.borrador.validez.ok, "{:?}", app.borrador.validez);
    }

    #[test]
    fn el_esc_cancela_la_edicion_del_campo() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Tab);
        let antes = app.borrador.doc.def().nodes["rm_root"].instructions.clone();
        tecla(&mut app, KeyCode::Char('e'));
        for c in "otra cosa".chars() {
            tecla(&mut app, KeyCode::Char(c));
        }
        tecla(&mut app, KeyCode::Esc);
        assert!(app.inspector.texto().is_none());
        assert_eq!(app.borrador.doc.def().nodes["rm_root"].instructions, antes);
        assert!(app.borrador.doc.cambios().vacio());
    }

    #[test]
    fn un_valor_que_no_vale_deja_la_edicion_abierta_y_lo_dice() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Tab);
        // Se baja hasta `min_confidence` del nodo `rm_root`… que es un `rule` y no tiene: se usa `risks`.
        for _ in 0..64 {
            if app.grafo.parada() == Some(&Parada::Nodo("risks".into())) {
                break;
            }
            tecla(&mut app, KeyCode::Right);
        }
        tecla(&mut app, KeyCode::Tab);
        let filas = app.filas();
        let fila = filas.iter().position(|f| f.campo == Campo::MinConfidence).expect("min_confidence");
        for _ in 0..fila {
            tecla(&mut app, KeyCode::Down);
        }
        tecla(&mut app, KeyCode::Char('e'));
        for _ in 0..40 {
            tecla(&mut app, KeyCode::Backspace);
        }
        for c in "mucha".chars() {
            tecla(&mut app, KeyCode::Char(c));
        }
        tecla(&mut app, KeyCode::Enter);
        assert!(app.inspector.texto().is_some(), "un valor que no vale no cierra la edición");
        assert!(app.aviso_banda.as_deref().unwrap().contains("no es un número"), "{:?}", app.aviso_banda);
    }

    #[test]
    fn la_s_guarda_solo_lo_tocado() {
        let (_tmp, mut app) = editor(LOCAL);
        let cuando = "answers.risks.destructive >= 0.6 || answers.risks.exfiltration >= 0.55";
        app.borrador.campo("risks", &Campo::RouteWhen(1), cuando).unwrap();
        tecla(&mut app, KeyCode::Char('s'));

        assert!(app.borrador.doc.cambios().vacio(), "tras guardar no queda nada: {:?}", app.aviso_banda);
        assert!(app.aviso_banda.as_deref().unwrap().contains("1 nodos reescritos"), "{:?}", app.aviso_banda);
        let texto = std::fs::read_to_string(app.borrador.doc.ruta()).unwrap();
        assert!(texto.contains(">= 0.6"), "{texto}");
        assert!(texto.contains("# tool.risk servido en local"), "y los comentarios siguen: {texto}");
    }

    #[test]
    fn con_el_fichero_cambiado_por_debajo_se_ofrece_recargar_o_guardar_aparte() {
        let (_tmp, mut app) = editor(LOCAL);
        app.borrador.campo("risks", &Campo::RouteWhen(1), "answers.risks.destructive >= 0.6").unwrap();
        std::fs::write(app.borrador.doc.ruta(), LOCAL.replace("source: model", "source: model-local")).unwrap();

        tecla(&mut app, KeyCode::Char('s'));
        assert!(matches!(app.aviso, Some(Aviso::Ajena { .. })), "{:?}", app.aviso);
        assert!(
            !std::fs::read_to_string(app.borrador.doc.ruta()).unwrap().contains(">= 0.6"),
            "no se escribe nada mientras haya duda"
        );

        // `g`: se guarda aparte, y el original queda como estaba.
        tecla(&mut app, KeyCode::Char('g'));
        let aparte = app.borrador.doc.ruta().with_file_name("tool-risk-local.editado.yaml");
        assert!(aparte.exists(), "se ofrece <nombre>.editado.yaml");
        assert!(std::fs::read_to_string(&aparte).unwrap().contains(">= 0.6"));
        assert!(
            std::fs::read_to_string(app.borrador.doc.ruta()).unwrap().contains("model-local"),
            "el original, intacto"
        );
    }

    #[test]
    fn la_r_recarga_con_confirmacion_y_descarta_el_borrador() {
        let (_tmp, mut app) = editor(LOCAL);
        app.borrador.campo("rm_root", &Campo::Instructions, "otra").unwrap();
        tecla(&mut app, KeyCode::Char('r'));
        assert_eq!(app.aviso, Some(Aviso::Recargar));
        tecla(&mut app, KeyCode::Enter);
        assert!(app.borrador.doc.cambios().vacio(), "el borrador se fue");
        assert_ne!(app.borrador.doc.def().nodes["rm_root"].instructions, "otra");
    }

    #[test]
    fn la_q_avisa_si_hay_cambios_sin_guardar() {
        let (_tmp, mut app) = editor(LOCAL);
        app.borrador.campo("rm_root", &Campo::Instructions, "algo").unwrap();
        tecla(&mut app, KeyCode::Char('q'));
        assert!(!app.salir, "no se sale a la primera");
        assert_eq!(app.aviso, Some(Aviso::Salir));
        tecla(&mut app, KeyCode::Enter);
        assert!(app.salir);
    }

    #[test]
    fn el_menu_de_tipos_anade_el_nodo_elegido() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Char('a'));
        let menu = app.menu.clone().expect("el menú de tipos");
        assert_eq!(menu.opciones, ["rule", "noul", "choice", "score", "batch"]);
        tecla(&mut app, KeyCode::Down);
        tecla(&mut app, KeyCode::Down);
        tecla(&mut app, KeyCode::Enter);
        assert!(app.menu.is_none());
        assert_eq!(app.borrador.doc.def().nodes["nuevo-1"].ty, NodeType::Choice);
        assert!(!app.borrador.validez.ok, "nace sin cablear, y el parser lo dice");
        assert!(app.aviso_banda.as_deref().unwrap().contains("nuevo-1"), "{:?}", app.aviso_banda);
    }

    #[test]
    fn el_menu_de_destinos_recablea_el_puerto_seleccionado() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Right);
        assert_eq!(app.grafo.puerto(), Some(("rm_root", "true")));
        tecla(&mut app, KeyCode::Char('c'));
        let menu = app.menu.clone().expect("el menú de destinos");
        assert_eq!(menu.titulo, "recablear rm_root.true");
        let destino = menu.opciones.iter().position(|o| o == "allow").expect("allow es destino");
        for _ in 0..destino {
            tecla(&mut app, KeyCode::Down);
        }
        tecla(&mut app, KeyCode::Enter);
        assert_eq!(app.borrador.doc.def().nodes["rm_root"].out["true"], "allow");
        assert!(app.borrador.validez.ok, "{:?}", app.borrador.validez);
    }

    #[test]
    fn la_c_sin_puerto_seleccionado_lo_dice() {
        let (_tmp, mut app) = editor(LOCAL);
        tecla(&mut app, KeyCode::Char('c'));
        assert!(app.menu.is_none());
        assert!(app.aviso_banda.as_deref().unwrap().contains("selecciona un puerto"), "{:?}", app.aviso_banda);
    }

    #[test]
    fn el_borrado_pide_confirmacion_y_lista_los_puertos_que_lo_referencian() {
        let (_tmp, mut app) = editor(LOCAL);
        for _ in 0..64 {
            if app.grafo.parada() == Some(&Parada::Nodo("risks".into())) {
                break;
            }
            tecla(&mut app, KeyCode::Right);
        }
        tecla(&mut app, KeyCode::Char('d'));
        assert_eq!(app.aviso, Some(Aviso::Borrar("risks".into())));
        tecla(&mut app, KeyCode::Enter);
        assert_eq!(app.aviso, None);
        assert!(app.aviso_banda.as_deref().unwrap().contains("pipe_sh.false"), "{:?}", app.aviso_banda);
        assert!(app.borrador.doc.def().nodes.contains_key("risks"), "y no se ha borrado");
    }
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p jevalan-edit app::`
Expected: FAIL de compilación: `no variant named 'Recargar' found for enum 'Aviso'` / `no field 'menu' on struct 'App'`.

- [ ] **Step 3: Write the keyboard**

```rust
// src/crates/jevalan-edit/src/app.rs — añade a los `use`
use crate::edicion::TIPOS;
use std::path::PathBuf;

/// Lo que el editor está pidiendo confirmar.
#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    /// Salir con cambios sin guardar.
    Salir,
    /// Recargar desde el disco, descartando el borrador.
    Recargar,
    /// Borrar el nodo nombrado.
    Borrar(String),
    /// El fichero cambió por debajo: recargar con `r` o guardar aparte con `g`.
    Ajena { ruta: PathBuf },
}

/// Qué se hace con la opción elegida en el menú de una línea.
#[derive(Debug, Clone, PartialEq)]
pub enum Fin {
    /// Añadir un nodo del tipo elegido, por el orden de `TIPOS`.
    AnadirTipo,
    /// Recablear este puerto al destino elegido.
    Cablear { nodo: String, puerto: String },
}

/// Menú de una línea: lo que se elige con las flechas y se confirma con `enter`.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub titulo: String,
    pub opciones: Vec<String>,
    pub cursor: usize,
    pub fin: Fin,
}

impl Menu {
    pub fn nuevo(titulo: String, opciones: Vec<String>, fin: Fin) -> Self {
        Self { titulo, opciones, cursor: 0, fin }
    }
}
```

```rust
// src/crates/jevalan-edit/src/app.rs — el struct, con el campo del menú
/// El estado entero del editor.
pub struct App {
    pub borrador: Borrador,
    pub grafo: Grafo,
    pub inspector: Inspector,
    pub telemetria: Telemetria,
    /// El pintor del grafo, que se reutiliza tal cual del dashboard.
    pub pintor: FlowGraph,
    pub foco: Foco,
    /// El menú de una línea abierto (`a` tipos, `c` destinos).
    pub menu: Option<Menu>,
    pub aviso: Option<Aviso>,
    /// Aviso efímero de la banda inferior.
    pub aviso_banda: Option<String>,
    pub salir: bool,
    pub redibujar: bool,
    pub ahora: Instant,
}
```

```rust
// src/crates/jevalan-edit/src/app.rs — `nuevo` gana el campo
            foco: Foco::Grafo,
            menu: None,
            aviso: None,
```

```rust
// src/crates/jevalan-edit/src/app.rs — sustituye el cuerpo de `tecla`
    pub fn tecla(&mut self, k: KeyEvent) {
        if !matches!(k.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return;
        }
        self.redibujar = true;
        // El orden manda: primero lo que se está escribiendo, luego el menú, luego lo que se confirma.
        if self.inspector.texto().is_some() {
            return self.tecla_edicion(k.code);
        }
        if self.menu.is_some() {
            return self.tecla_menu(k.code);
        }
        if self.aviso.is_some() {
            return self.confirmar(k.code);
        }
        match k.code {
            KeyCode::Char('q') => return self.pedir_salir(),
            KeyCode::Tab => return self.cambiar_foco(),
            KeyCode::Char('s') => return self.pedir_guardar(),
            KeyCode::Char('r') => return self.solo_pedir(Aviso::Recargar),
            KeyCode::Char('a') => return self.pedir_anadir(),
            KeyCode::Char('d') => return self.pedir_borrar(),
            KeyCode::Char('c') => return self.pedir_cablear(),
            _ => {}
        }
        match self.foco {
            Foco::Grafo => self.tecla_grafo(k.code),
            Foco::Inspector => self.tecla_inspector(k.code),
            Foco::Banda => {}
        }
    }

    /// Las teclas mientras se escribe un campo: `enter` lo confirma en el borrador, `esc` lo cancela.
    fn tecla_edicion(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.confirmar_campo(),
            KeyCode::Esc => self.inspector.cancelar(),
            KeyCode::Backspace => self.inspector.borrar(),
            KeyCode::Char(c) => self.inspector.escribir(c),
            _ => {}
        }
    }

    /// Confirma el texto en curso en el borrador, nunca en el disco.
    fn confirmar_campo(&mut self) {
        let Some(texto) = self.inspector.texto().map(str::to_string) else { return };
        let Some((nodo, _)) = self.nodo() else { return };
        let nodo = nodo.to_string();
        let Some(fila) = self.filas().get(self.inspector.cursor).cloned() else { return };
        match self.borrador.campo(&nodo, &fila.campo, &texto) {
            Ok(()) => {
                self.inspector.cancelar();
                self.aviso_banda = None;
                self.rehacer();
            }
            // Un valor que no vale deja la edición abierta para poder corregirlo.
            Err(e) => self.aviso_banda = Some(e),
        }
    }

    /// En el inspector, `e` entra en el campo seleccionado.
    fn tecla_inspector(&mut self, code: KeyCode) {
        let filas = self.filas().len();
        match code {
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => self.inspector.bajar(filas),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => self.inspector.subir(),
            KeyCode::Char('e') | KeyCode::Enter => match self.filas().get(self.inspector.cursor).cloned() {
                Some(fila) => self.inspector.empezar(&fila.valor),
                None => self.aviso_banda = Some("no hay ningún campo que editar".into()),
            },
            _ => {}
        }
    }

    /// `s`: guarda si el fichero no cambió por debajo; si cambió, ofrece recargar o guardar aparte.
    fn pedir_guardar(&mut self) {
        match self.borrador.doc.cambio_por_debajo() {
            Ok(false) => match self.borrador.guardar() {
                Ok(cuantos) => {
                    self.aviso_banda = Some(format!("guardado: {cuantos} nodos reescritos"));
                    self.rehacer();
                }
                Err(e) => self.aviso_banda = Some(e),
            },
            Ok(true) => self.aviso = Some(Aviso::Ajena { ruta: self.borrador.doc.ruta().to_path_buf() }),
            Err(e) => self.aviso_banda = Some(e),
        }
    }

    /// Pide una confirmación sencilla.
    fn solo_pedir(&mut self, aviso: Aviso) {
        self.aviso = Some(aviso);
    }

    /// `a`: añade un nodo; abre el menú de tipos.
    fn pedir_anadir(&mut self) {
        let opciones: Vec<String> = TIPOS.iter().map(|t| t.as_str().to_string()).collect();
        self.menu = Some(Menu::nuevo("añadir nodo".into(), opciones, Fin::AnadirTipo));
    }

    /// `d`: borra el nodo seleccionado, con confirmación.
    fn pedir_borrar(&mut self) {
        match self.grafo.nodo() {
            Some(nodo) => self.aviso = Some(Aviso::Borrar(nodo.to_string())),
            None => self.aviso_banda = Some("selecciona un nodo para borrarlo".into()),
        }
    }

    /// `c`: recablea el puerto seleccionado; abre el menú de destinos.
    fn pedir_cablear(&mut self) {
        let Some((nodo, puerto)) = self.grafo.puerto().map(|(n, p)| (n.to_string(), p.to_string())) else {
            self.aviso_banda = Some("selecciona un puerto del grafo para recablearlo".into());
            return;
        };
        let destinos = self.borrador.destinos();
        if destinos.is_empty() {
            self.aviso_banda = Some("el borrador no tiene destinos".into());
            return;
        }
        self.menu = Some(Menu::nuevo(format!("recablear {nodo}.{puerto}"), destinos, Fin::Cablear { nodo, puerto }));
    }

    /// Las teclas del menú de una línea.
    fn tecla_menu(&mut self, code: KeyCode) {
        let Some(mut menu) = self.menu.take() else { return };
        match code {
            KeyCode::Esc => {}
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') | KeyCode::Char('l') => {
                menu.cursor = (menu.cursor + 1).min(menu.opciones.len().saturating_sub(1));
            }
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') | KeyCode::Char('h') => {
                menu.cursor = menu.cursor.saturating_sub(1);
            }
            KeyCode::Enter => {
                if let Some(elegida) = menu.opciones.get(menu.cursor).cloned() {
                    let fin = menu.fin.clone();
                    self.elegir(&fin, &elegida);
                }
                return;
            }
            _ => {}
        }
        self.menu = Some(menu);
    }

    /// Aplica la opción elegida en el menú.
    fn elegir(&mut self, fin: &Fin, elegida: &str) {
        match fin {
            Fin::AnadirTipo => {
                let Some(tipo) = TIPOS.iter().find(|t| t.as_str() == elegida).copied() else {
                    self.aviso_banda = Some(format!("tipo desconocido: {elegida}"));
                    return;
                };
                match self.borrador.anadir(tipo) {
                    Ok(nombre) => {
                        self.aviso_banda = Some(format!("añadido {nombre}: cablea sus puertos con `c`"));
                        self.rehacer();
                    }
                    Err(e) => self.aviso_banda = Some(e),
                }
            }
            Fin::Cablear { nodo, puerto } => match self.borrador.cablear(nodo, puerto, elegida) {
                Ok(()) => {
                    self.aviso_banda = Some(format!("{nodo}.{puerto} → {elegida}"));
                    self.rehacer();
                }
                Err(e) => self.aviso_banda = Some(e),
            },
        }
    }
```

```rust
// src/crates/jevalan-edit/src/app.rs — sustituye `confirmar`
    /// Una tecla con confirmación pendiente. `esc` cancela siempre; `enter` o `s` confirman las que
    /// se confirman así; el cambio por debajo se atiende con `r` o con `g`.
    fn confirmar(&mut self, code: KeyCode) {
        let Some(aviso) = self.aviso.take() else { return };
        match (aviso, code) {
            (Aviso::Salir, KeyCode::Enter | KeyCode::Char('s')) => self.salir = true,
            (Aviso::Recargar, KeyCode::Enter | KeyCode::Char('s')) => match self.borrador.recargar() {
                Ok(()) => {
                    self.aviso_banda = Some("recargado del disco; el borrador se descartó".into());
                    self.rehacer();
                }
                Err(e) => self.aviso_banda = Some(e),
            },
            (Aviso::Borrar(nodo), KeyCode::Enter | KeyCode::Char('s')) => match self.borrador.borrar(&nodo) {
                Ok(()) => {
                    self.aviso_banda = Some(format!("borrado {nodo}"));
                    self.rehacer();
                }
                Err(e) => self.aviso_banda = Some(e),
            },
            // El fichero cambió por debajo: `r` recarga, `g` guarda aparte, y nada se escribe solo.
            (Aviso::Ajena { .. }, KeyCode::Char('r')) => match self.borrador.recargar() {
                Ok(()) => {
                    self.aviso_banda = Some("recargado del disco; el borrador se descartó".into());
                    self.rehacer();
                }
                Err(e) => self.aviso_banda = Some(e),
            },
            (Aviso::Ajena { ruta }, KeyCode::Char('g')) => {
                let aparte = editado(&ruta);
                match self.borrador.doc.guardar_como(&aparte) {
                    Ok(()) => self.aviso_banda = Some(format!("guardado en {}", aparte.display())),
                    Err(e) => self.aviso_banda = Some(e),
                }
            }
            (aviso, _) => self.aviso = Some(aviso),
        }
    }
```

```rust
// src/crates/jevalan-edit/src/app.rs — al final, junto a las funciones libres
/// El fichero aparte que se ofrece cuando el original cambió por debajo: `<nombre>.editado.yaml`.
fn editado(ruta: &std::path::Path) -> PathBuf {
    let tallo = ruta.file_stem().and_then(|n| n.to_str()).unwrap_or("flujo");
    ruta.with_file_name(format!("{tallo}.editado.yaml"))
}
```

```rust
// src/crates/jevalan-edit/src/vista.rs — `banda` tiene en cuenta los avisos nuevos
    let confirmacion = match &app.aviso {
        Some(Aviso::Salir) => "¿salir con cambios sin guardar? (enter) · ".to_string(),
        Some(Aviso::Recargar) => "¿recargar del disco y descartar el borrador? (enter) · ".to_string(),
        Some(Aviso::Borrar(nodo)) => format!("¿borrar {nodo}? (enter) · "),
        Some(Aviso::Ajena { .. }) => {
            "el fichero cambió por debajo: (r) recargar, (g) guardar aparte, (esc) volver · ".to_string()
        }
        None => String::new(),
    };
```

```rust
// src/crates/jevalan-edit/src/vista.rs — dentro de `dibujar`, tras pintar el inspector
    if app.menu.is_some() {
        pinta_menu(f, app, banda);
    } else {
        f.render_widget(Paragraph::new(banda(app)).style(estilo_banda(app)), banda);
    }
```

```rust
// src/crates/jevalan-edit/src/vista.rs — una línea que sustituye a la banda mientras hay menú
/// El menú de una línea: el título y sus opciones, con la elegida marcada.
fn pinta_menu(f: &mut Frame, app: &App, area: Rect) {
    let Some(menu) = &app.menu else { return };
    let opciones: Vec<Span> = menu
        .opciones
        .iter()
        .enumerate()
        .flat_map(|(i, o)| {
            let estilo = if i == menu.cursor { theme::accent() } else { theme::dim() };
            [Span::styled(format!(" {} ", o), estilo), Span::styled("·", theme::dim())]
        })
        .collect();
    let mut spans = vec![Span::styled(format!("{}: ", menu.titulo), theme::title())];
    spans.extend(opciones);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p jevalan-edit`
Expected: PASS — `test result: ok. 51 passed`.

- [ ] **Step 5: Run the whole workspace**

Run: `cargo test --workspace`
Expected: PASS —  el editor no rompe a nadie.

- [ ] **Step 6: Commit**

```bash
git add src/crates/jevalan-edit/src/app.rs src/crates/jevalan-edit/src/vista.rs
git commit -m "feat(editor): editar campos, nodos y puertos, y guardar por parches con aviso"
```

### Task 12: El subcomando `jevalan edit`, la documentación y el guion manual

**Files:**
- Create: `src/crates/jevalan/src/edit.rs`
- Modify: `src/crates/jevalan/src/main.rs` (el `mod`, la variante de `Cmd` y su despacho)
- Modify: `src/crates/jevalan/Cargo.toml`
- Modify: `src/crates/jevalan/tests/cli.rs`
- Modify: `docs/local-development.md` (sección nueva del editor, con atajos y guion)

**Interfaces:**
- Consumes: `jevalan_edit::{run, app::App, daemon::Cliente, documento::Documento, edicion::Borrador, telemetria::Telemetria}`; `jevalan_daemon::discovery::read() -> Option<(String, Option<String>)>`.
- Produces: `jevalan edit <FICHERO> [--url <URL>] [--token <TOKEN>] [--no-events]`, y `src/crates/jevalan/src/edit.rs` con `Opts { file: PathBuf, url: Option<String>, token: Option<String>, no_events: bool }` y `run(Opts) -> ExitCode`.

- [ ] **Step 1: Write the failing test**

```rust
// src/crates/jevalan/tests/cli.rs — añade al final
#[test]
fn edit_help_lists_the_file_and_the_daemon_options() {
    let help = String::from_utf8_lossy(&jevalan(&["edit", "--help"]).stdout).into_owned();
    assert!(help.contains("FICHERO") || help.contains("FILE") || help.contains("<file>"), "{help}");
    assert!(help.contains("--url") && help.contains("--no-events"), "{help}");
}

#[test]
fn edit_without_a_file_is_refused() {
    let out = jevalan(&["edit"]);
    assert!(!out.status.success(), "sin fichero no hay nada que abrir");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-edit-target'; cargo test -p jevalan --test cli edit`
Expected: FAIL — `error: unrecognized subcommand 'edit'`, de modo que el `--help` no trae `--url` y el test falla.

- [ ] **Step 3: Write the subcommand**

```toml
# src/crates/jevalan/Cargo.toml — junto a los demás crates del workspace
jevalan-edit = { path = "../jevalan-edit" }
```

```rust
// src/crates/jevalan/src/main.rs — con los demás `mod`
mod edit;
```

```rust
// src/crates/jevalan/src/main.rs — en `enum Cmd`, tras `Serve`
    /// Editor visual de flujos: abre un `config/flows/*.yaml` y lo edita sin publicarlo.
    Edit {
        /// Fichero del flujo que se abre.
        file: PathBuf,
        /// Dirección del daemon; sin ella, la de `daemon.json`, y sin ella ninguna.
        #[arg(long)]
        url: Option<String>,
        /// Token del daemon, si exige autenticación.
        #[arg(long, env = "JEVALAN_TOKEN", hide_env_values = true)]
        token: Option<String>,
        /// No escuchar el bus de eventos (solo se pierde la telemetría).
        #[arg(long)]
        no_events: bool,
    },
```

```rust
// src/crates/jevalan/src/main.rs — en `main`, tras `Cmd::Serve`
        Cmd::Edit { file, url, token, no_events } => edit::run(edit::Opts { file, url, token, no_events }),
```

```rust
// src/crates/jevalan/src/edit.rs
//! `jevalan edit`: abre un flujo con el editor visual, sin publicarlo.

use jevalan_daemon::discovery;
use jevalan_edit::app::App;
use jevalan_edit::daemon::Cliente;
use jevalan_edit::documento::Documento;
use jevalan_edit::edicion::Borrador;
use jevalan_edit::telemetria::Telemetria;
use std::path::PathBuf;
use std::process::ExitCode;

/// Lo que la CLI le pasa al editor.
pub struct Opts {
    pub file: PathBuf,
    pub url: Option<String>,
    pub token: Option<String>,
    pub no_events: bool,
}

/// Abre el editor; devuelve el código de salida del proceso.
pub fn run(opts: Opts) -> ExitCode {
    // Sin `--url`, se busca el daemon como lo hace el hook de Claude Code: `daemon.json` del perfil.
    let (base, token) = match &opts.url {
        Some(url) => (url.clone(), opts.token.clone()),
        None => match discovery::read() {
            Some((addr, token)) => (format!("http://{addr}"), opts.token.clone().or(token)),
            None => (String::new(), opts.token.clone()),
        },
    };

    let documento = match Documento::abrir(&opts.file) {
        Ok(documento) => documento,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let nombre = documento.nombre();
    let mut borrador = Borrador::nuevo(documento);
    let mut aviso = None;
    if base.is_empty() {
        aviso = Some("sin daemon conocido: se valida con el parser local".to_string());
    } else {
        match Cliente::nuevo(&base, token.clone()) {
            Ok(cliente) => borrador.con_daemon(Some(cliente)),
            Err(e) => aviso = Some(e),
        }
    }
    let telemetria = if opts.no_events || base.is_empty() {
        Telemetria::apagada(&nombre)
    } else {
        let ws = format!("{}/events", base.replacen("http://", "ws://", 1));
        Telemetria::conectar(&ws, token.as_deref(), &nombre)
    };

    let mut app = App::nuevo(borrador, telemetria);
    app.aviso_banda = aviso;
    match jevalan_edit::run(app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test -p jevalan --test cli`
Expected: PASS — los dos tests nuevos y los que ya había.

- [ ] **Step 5: Document the editor and the manual script**

En `docs/local-development.md`, tras la sección `## Dashboard` y antes de `## Verification`, añade:

````markdown
## Editor visual de flujos

`jevalan edit config/flows/tool-risk-local.yaml` abre un flujo en un banco de trabajo que edita **el YAML tal
cual**: al guardar se reescriben solo los nodos tocados, así que los comentarios, el orden y las
calibraciones escritas a mano sobreviven. Nada se publica: el borrador no entra en el registro del
daemon, y el fichero es el que el vigilante recarga cuando se guarda. Un YAML que no parsea se abre en
solo lectura, con el error en la banda inferior.

Design: [`docs/superpowers/specs/2026-10-10-flow-editor-design.md`](superpowers/specs/2026-10-10-flow-editor-design.md).

| Flag | Meaning | Default |
|---|---|---|
| `<FICHERO>` | Flujo que se abre | (obligatorio) |
| `--url` | Daemon whose verdict validates the draft | `daemon.json`, if any |
| `--token` | Daemon token (also `JEVALAN_TOKEN`) | none |
| `--no-events` | Do not listen to the event bus: only telemetry is lost | off |

### Editor keys

| Key | Action |
|---|---|
| `tab` | Move between the three zones: graph, inspector, bottom band |
| `arrows` or `hjkl` | In the graph, move the selection through nodes and ports; in the inspector, through its fields |
| `e` (or `enter`) | Edit the selected field of the inspector |
| `enter` | Confirm the field in the draft (never on disk) |
| `esc` | Cancel the field being edited, or the open menu or confirmation |
| `a` | Add a node: one-line menu with the type (`rule`, `noul`, `choice`, `score`, `batch`) |
| `d` | Delete the selected node, with confirmation |
| `c` | Rewire the selected port: one-line menu with the destinations |
| `s` | Save by patches, with a `.bak` copy |
| `r` | Reload from disk, discarding the draft, with confirmation |
| `q` | Quit, warning if there are unsaved changes |

While the parser reports an error the save is disabled, the guilty node is named in the bottom band,
and the band goes red. If the daemon does not answer, validation falls back to the local parser —the
same `jevalan_flow::parse`— and the band says so.

### Guion manual, con la copia y no con el flujo que sirve

`config/flows/tool-risk-local.yaml` **decide en producción**: el hook de Claude Code y el plugin de DSH lo
consultan, y el vigilante del daemon recarga en caliente cuanto se guarda. Por eso el guion trabaja
sobre una copia y comprueba al final que el original no se ha tocado:

```powershell
$guion = Join-Path $env:TEMP 'jevalan-editor-guion'
New-Item -ItemType Directory -Force $guion | Out-Null
Copy-Item config/flows/tool-risk-local.yaml (Join-Path $guion 'tool-risk-local.yaml') -Force
cargo run -p jevalan -- edit (Join-Path $guion 'tool-risk-local.yaml')
```

1. Con `→` se recorre `rm_root`, sus puertos `true` y `false`, `pipe_sh`, y así hasta `risks`; con `tab`
   se pasa al inspector y con `↑`/`↓` se recorren sus campos.
2. Sobre `risks`, con `e` se edita `route 1 when` y se cambia `0.55` por `0.6` en sus cuatro
   comparaciones. La banda inferior dice `válido` y `borrador sin publicar: 1 cambios`.
3. Se estropea a propósito: se borra el final de la expresión y se confirma con `enter`. La banda dice
   `inválido: risks.route: expresión CEL inválida: …` y `s` no escribe nada.
4. Se corrige, `enter`, y `s`: la banda dice `guardado: 1 nodos reescritos` y vuelve a `sin cambios`.
   El fichero conserva su cabecera de comentarios y aparece `tool-risk-local.yaml.bak`.
5. `q` sale. Después, el banco sigue en verde y el flujo que sirve sigue siendo el de `config/flows/`:

```powershell
cargo run -p jevalan -- lab check --lab-dir lab --config config/lab/config.yaml
cargo run -p jevalan -- lab offline --lab-dir lab --config config/lab/config.yaml
git status --porcelain config/flows/     # sin salida: intacto
```
````

- [ ] **Step 6: Verify the whole repository**

Run: `cargo fmt --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace`
Expected: PASS — sin avisos de `clippy` y la suite entera en verde.

Run: `cargo run -p jevalan -- lab check --lab-dir lab --config config/lab/config.yaml`
Expected: `lab check` sin problemas (salida 0). El editor no toca `config/lab/`, pero el flujo local es el que
sirve a `tool.risk` y conviene probar que el banco sigue cuadrado.

- [ ] **Step 7: Commit**

```bash
git add src/crates/jevalan/src/edit.rs src/crates/jevalan/src/main.rs src/crates/jevalan/Cargo.toml src/crates/jevalan/tests/cli.rs docs/local-development.md
git commit -m "feat(cli): el subcomando «jevalan edit» y su guion manual"
```

---

## Autoevaluación

### 1. Cobertura de la spec

| Sección de la spec | Dónde se cumple |
|---|---|
| 2 — D1 el YAML es el documento | Tareas 3 y 4: parcheador por tramos, `guardar` con `.bak` y comprobación de relectura; prueba `los_comentarios_y_el_orden_sobreviven_al_parche` |
| 2 — D2 el borrador no se publica | Tareas 1 y 2: las dos rutas no tocan `state.flows`; pruebas `validate_never_touches_the_registry` y `draft_run_walks_the_borrador_and_leaves_the_registry_untouched` |
| 2 — D3 subcomando propio | Tarea 12: `jevalan edit` |
| 2 — D4 teclado, sin ratón | Tareas 10 y 11: `run` no captura el ratón; todas las teclas de la sección 7 |
| 2 — D5 guardado manual, con aviso | Tareas 4, 10 y 11: `pedir_guardar`, `cambio_por_debajo`, `Aviso::Ajena`, `.bak` |
| 2 — D6 el parser real es la autoridad | Tareas 6 y 9: `Borrador::revisar` llama a `parse` (y al daemon, que llama al mismo); el editor no copia ni una regla de `validate` |
| 2 — D7 la medida no entra | Tarea 2 deja la ruta con `transport`; el editor no la llama (sección 10 de la spec) |
| 3 — Abrir y navegar el grafo | Tareas 4, 5 y 10: `Documento::abrir`, `Grafo`, flechas |
| 3 — Inspeccionar un nodo (tipo, instructions, criteria, when, out, umbrales, preguntas de un `batch`) | Tarea 6 (`inspector::filas`) y tarea 10 (pintado, con la línea `preguntas …` y `route N reglas · else · error`) |
| 3 — Editar los campos de un nodo y sus puertos de salida | Tareas 6 (campos, opciones y niveles) y 7 (puertos, con `c`) |
| 3 — Añadir, borrar y recablear | Tarea 7, con la tecla `a`/`d`/`c` en la tarea 11 |
| 3 — Validar en vivo, guardado deshabilitado y nodo culpable señalado | Tareas 6 (`Validez::nodo`, `nodo_de`), 9 (daemon y caída local) y 10 (banda en rojo) |
| 3 — Guardar por parches, `.bak` y cambios ajenos | Tarea 4 y tarea 11 |
| 3 — Telemetría en vivo | Tarea 8 (`Telemetria`) y tarea 10 (`FlowGraph` con la actividad real) |
| 4 — Piezas y reutilización | Tareas 3 a 10; el grafo se reutiliza de la TUI y el bucle se copia (tarea 10) |
| 5 — `POST /v1/flows/validate` | Tarea 1 |
| 5 — `POST /v1/flows/draft/run`, eventos con `(borrador)` y sin `FLOW_LOADED` | Tarea 2 |
| 5 — El cuerpo de prueba es el `input` de `tool.risk` | Tareas 1 y 2 usan `config/flows/tool-risk-local.yaml` como texto y la entrada de `tool.risk` |
| 6 — El guardado, pasos 1 a 5 | Tarea 4 (1-4) y tarea 11 (3, en la pantalla); el paso 5 (no avisar al daemon) es no hacer nada, y así se cumple |
| 7 — La pantalla y sus teclas | Tareas 10 (las tres zonas, cabecera, banda, terminal pequeño) y 11 (todas las teclas) |
| 8 — El YAML no parsea al abrir | Tareas 4 y 10 (`solo lectura` en la banda, sin grafo fantasma) |
| 8 — Un nodo editado deja el flujo inválido | Tarea 6 (prueba que el guardado se niega y la regla culpable sale nombrada) |
| 8 — El fichero cambió por debajo | Tareas 4 y 11 (`Aviso::Ajena`, recargar o guardar como `<nombre>.editado.yaml`) |
| 8 — El daemon no responde | Tarea 9 (`aviso_validacion`) y tarea 10 (la banda lo dice) |
| 8 — Se borra un nodo al que apuntan puertos | Tarea 7 (`referencias`) y tarea 11 (la confirmación enseña la lista) |
| 8 — El terminal se encoge | Tarea 10 (`MIN_ANCHO`, `MIN_ALTO`, «terminal demasiado pequeño») |
| 9 — Unitario del parcheador | Tarea 3, prueba `los_comentarios_y_el_orden_sobreviven_al_parche` (D1) |
| 9 — Unitario de los casos límite | Tareas 3, 4, 6 y 7 |
| 9 — Integración con el daemon | Tareas 1 y 2 (`tests/draft.rs`) |
| 9 — Manual, con guion escrito | Tarea 12 (documentado y adaptado para no tocar `config/flows/`) |
| 10 — Lo que la entrega deja preparado | Tarea 2: `transport` y `cassette` nacen ya en la ruta |

Ninguna sección queda sin tarea.

### 2. Marcadores

No hay ningún `TBD`, `TODO`, «más adelante», «añádase manejo de errores» ni «similar a la tarea N»:
cada paso de código trae su bloque, y donde una prueba se parece a otra está escrita entera. Los
comentarios del código que dicen «el parser lo dirá» o «nace sin cablear» no son marcadores: describen
una decisión. Dos repeticiones son deliberadas y conviene saberlo: el ayudante `Tmp` (un directorio
temporal que se borra al soltarse) aparece en los módulos de prueba de `documento.rs`, `edicion.rs` y
`app.rs`, para que las pruebas de cada módulo se lean solas; y `grafo::puertos` repite la lista de
puertos comunes (`error` siempre, `low-confidence` salvo en `rule` y `batch`), que es una comodidad de
la interfaz —quien juzga sigue siendo `validate`— y no una segunda copia de sus reglas.

### 3. Consistencia de tipos y nombres

Comprobado nombre por nombre contra las tareas que los definen:

- `patch::{Tramo, Parche, tramos, bloque, aplicar}` se usan con esas firmas en `documento.rs` (tareas 3 y 4).
- `Documento::{abrir, nombre, ruta, def, def_mut, original, yaml, solo_lectura, cambios, cambio_por_debajo, guardar, guardar_como, recargar}` y `Cambios::{total, vacio}`: usados en `edicion`, `app` y `vista` tal cual.
- `grafo::{dibujo, puertos, Parada, Grafo}` con `Grafo::{nuevo, rehacer, vacio, parada, nodo, puerto, siguiente, anterior, resaltado}` y el campo `flujo: Arc<Flow>`: usados por `app` y `vista` (tareas 5, 10, 11).
- `inspector::{Campo, Fila, filas, Inspector}`: `Campo` lo usan `edicion` (tarea 6) y `app` (tarea 11); `filas` lo usa `App::filas`.
- `edicion::{Borrador, Validez, TIPOS, nodo_nuevo, nodo_de}`: `Borrador` con `nuevo`, `catalogo`, `con_daemon`, `revisar`, `nombre`, `campo`, `valor`, `anadir_opcion`, `quitar_opcion`, `anadir`, `borrar`, `referencias`, `cablear`, `destinos`, `guardar`, `recargar`; todo ello se usa en las tareas 7 a 12.
- `daemon::{Cliente, Veredicto}` y `Veredicto { ok, error, flow }`: tareas 9 y 12.
- `telemetria::{Telemetria, Estado, BORRADOR, es_borrador}` con los campos `activity`, `estado`, `ultimo`, `backends`: tareas 8 y 10.
- `app::{App, Foco, Aviso, Menu, Fin}`: `Aviso` nace con `Salir` en la tarea 10 y gana `Recargar`, `Borrar` y `Ajena` en la 11; el emparejamiento de la banda se amplía en esa misma tarea, para que no se le escape ningún aviso al usuario.
- `vista::{dibujar, banda, MIN_ANCHO, MIN_ALTO}` y `run::run` reexportado como `jevalan_edit::run`: tareas 10 y 12.
- `flow_graph::{caja, arista}` y `FlowGraph::select` (tarea 5) los usa `grafo` (tarea 5) y `vista` (tarea 10). `jevalan_flow::answer_ports` (tarea 5) lo usa `grafo::puertos`.
- Las dos rutas del daemon usan los nombres de la spec y del código existente: `POST /v1/flows/validate`, `POST /v1/flows/draft/run`, `{flow, yaml}`, `{flow, yaml, input, transport, cassette?}`, `{ok, flow?, error?}`.

### 4. Review Focus

Las cinco líneas de arriba están atadas a una prueba concreta de la tarea que posee el código:

1. CRLF: `el_texto_parcheado_conserva_crlf` (tarea 3) y `guardar_conserva_los_finales_de_linea` (tarea 4), esta última comparando el `.bak` con el texto CRLF original.
2. Nodo en línea: `un_nodo_en_linea_no_se_parchea_a_ciegas` (tarea 3), que exige que el texto quede intacto y el nombre salga en `perdidos`.
3. Fichero cambiado por debajo con cambios propios: `con_el_fichero_cambiado_por_debajo_se_ofrece_recargar_o_guardar_aparte` (tarea 11), que comprueba que el original no se escribe y que el `.editado.yaml` sí.
4. Nodo nuevo sin cablear: `un_nodo_inalcanzable_tiene_columna_propia` (tarea 5, en `flow_layout`), `el_cursor_alcanza_el_puerto_sin_cablear` (tarea 5, en `grafo`) y `un_nodo_nuevo_nace_sin_cablear_y_el_parser_lo_dice` (tarea 7).
5. YAML ilegible o vacío: `un_yaml_imposible_se_abre_en_solo_lectura_y_no_se_guarda` (tarea 4) y `un_yaml_ilegible_se_abre_en_solo_lectura_y_sin_grafo_fantasma` (tarea 10).
