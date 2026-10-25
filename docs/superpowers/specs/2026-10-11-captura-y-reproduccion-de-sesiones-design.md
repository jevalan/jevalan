# Captura y reproducción de sesiones — Diseño

Fecha: 2026-10-11
Estado: diseño acordado en conversación, pendiente de revisión de spec
Specs previas: `2026-10-08-decision-hub-design.md`, `2026-10-08-jev-lab-design.md`, `2026-10-07-rust-tui-dashboard-design.md`
Referencia: [`docs/architecture.md`](../../architecture.md) — principios y piezas del hub

## 1. Contexto y propósito

jevalan ya emite, por cada petición, una traza completa de eventos al bus
(`HUB_REQUEST`, `NODE_START`/`NODE_END`, `BACKEND_REQUEST`/`BACKEND_RESPONSE`,
`DECISION_MADE`, `HUB_RESPONSE`…), y la TUI la pinta en vivo. Pero ese rastro:

- es **efímero**: el bus sólo difunde por `WS /events`
  ([`ws.rs`](../../../src/crates/jevalan-daemon/src/ws.rs)) y la TUI lo guarda en
  memoria acotada ([`store.rs`](../../../src/crates/jevalan-tui/src/store.rs):
  `MAX_TRACES = 500`, `MAX_DECISIONS = 200`);
- **nunca lleva la entrada ni la decisión**, por diseño
  ([`docs/architecture.md`](../../architecture.md) §1: «nunca la entrada ni la
  decisión»);
- no se puede consultar **a posteriori**: no hay histórico, ni agrupación por
  sesión, ni forma de volver a una sesión concreta.

Además, el laboratorio ya sabe grabar y repetir llamadas a backends
(`Transport::{Live, Replay, Record}`,
[`transport.rs`](../../../src/crates/jevalan-daemon/src/hub/transport.rs)), pero está
atado a *fixtures* escritos a mano, no a lo que pasó de verdad.

Propósito, en tres entregas más una diferida:

1. **Capturar** por sesión lo que hoy no se guarda: la entrada de la
   herramienta, el payload de la decisión y el par llamada/respuesta de cada
   backend.
2. **Ver** una sesión pasada: qué llamadas hizo, qué backend tocó, qué decidió y
   por qué.
3. **Reproducir** una sesión de forma determinista offline y **importarla** al
   banco del laboratorio como fixtures.
4. *(diferida)* **Exportar** lo mismo por OTLP para verlo en cualquier visor
   estándar (Grafana/Tempo, Langfuse, Jaeger).

## 2. Decisiones ya tomadas

| # | Decisión | Por qué |
|---|---|---|
| D1 | Una **sesión** se identifica por el `client` que ya viaja en los eventos (`crush/crush:243a`, `claude-code/<proy>:<sid>`, `dsh/desktop:8515`) | El daemon ya recibe esa identidad en la cabecera `X-Jevalan-Client` ([`route.rs`](../../../src/crates/jevalan-daemon/src/hub/route.rs)); no hay que inventar un `session_id` nuevo |
| D2 | La entrada, la decisión y el par llamada/respuesta a backend **no** entran al bus; van por una vía directa al `Recorder` | Meterlas en `/events` rompería, para la TUI en vivo, el principio «nunca la entrada ni la decisión» |
| D3 | La captura es **`full`, sin redactar**, local-only, y **opt-in** | Fidelidad para reproducir; el usuario asume que los secretos quedan en disco. Apagada por defecto (`capture: off`) |
| D4 | El registro es un **JSONL append-only** en el directorio de datos del usuario | Es lo más simple y reutiliza el patrón de `shadow.jsonl` ([`src/crates/jevalan/src/hook.rs`](../../../src/crates/jevalan/src/hook.rs)); la sesión se agrupa al leer |
| D5 | El **JSONL local es la fuente de verdad**; OTLP es un sink espejo (fase 4) | Reproducir e importar no deben depender de la red |
| D6 | La reproducción **re-ejecuta** `hub::execute` con `Transport::Replay`, no re-dibuja eventos | Es la reproducción determinista que ya existe en el laboratorio; sólo cambia la fuente (sesión en vez de fixture) |
| D7 | El `Recorder` es **best-effort**: nunca rompe una petición | Un fallo al registrar no puede tumbar al servicio que decide en caliente |
| D8 | El export OTLP se **diseña ahora** y se cablea después | Se quiere ver en Grafana/Langfuse, pero primero captura/visor/replay |

## 3. Alcance

### Dentro (fases 1–3)

- Grabar por sesión: eventos del bus + entrada + decisión + llamadas a backend.
- Ver una sesión: subcomando `jevalan sessions` y pantalla TUI de histórico.
- Reproducir una sesión offline y comparar con lo grabado.
- Importar una sesión al banco del laboratorio.

### Fuera (con su fase o su spec)

- **Export OTLP**: fase 4 (§10).
- **Redacción de secretos**: se eligió no redactar (D3). Queda como opción
  futura `capture: redacted`, reutilizando `secret_patterns()` de
  [`hook.rs`](../../../src/crates/jevalan/src/hook.rs).
- **Resultado de la herramienta**: jevalan decide *antes* de ejecutarla, así que
  el efecto (stdout, fichero escrito) no existe todavía y no se captura.
- **Sesiones entre máquinas**: una sesión es de esta máquina y este daemon.

## 4. Qué es una sesión y de dónde salen los datos

Tres entidades:

- **Traza**: una petición → una decisión. Ya existe: `trace_id` + `seq`
  ([`bus.rs`](../../../src/crates/jevalan-daemon/src/bus.rs)).
- **Sesión**: el conjunto de trazas con el mismo `client`.
- **Registro**: el JSONL append-only donde caen ambas.

El bus público alimenta la TUI en vivo. Para no romper D2, el `Recorder` tiene
**dos vías de entrada**:

| Dato | Origen | Vía |
|---|---|---|
| Eventos estándar (`HUB_REQUEST`, `NODE_*`, `BACKEND_*`, `DECISION_MADE`, `HUB_RESPONSE`…) | bus | suscripción al bus |
| **Entrada** de la herramienta (`req.input`) | [`hub/execute.rs:51`](../../../src/crates/jevalan-daemon/src/hub/execute.rs) (`execute_as`) | llamada directa |
| **Decisión** (`Status::Ok(decision)` en `resolve`) | [`hub/execute.rs:126`](../../../src/crates/jevalan-daemon/src/hub/execute.rs) | llamada directa |
| **Llamada y respuesta a backend** (`body` + respuesta) | [`hub/transport.rs:140`](../../../src/crates/jevalan-daemon/src/hub/transport.rs) (`Io::backend_keys`) | llamada directa |

Todo queda unido por `trace_id`. El `client` lo escriben directamente las
líneas `INPUT` y `DECISION` (lo tiene `execute_as`); las líneas `BACKEND_CALL`
lo heredan del mapa en memoria `trace_id → client` que el `Recorder` siembra al
ver la entrada o el `HUB_REQUEST`.

## 5. Arquitectura

```
   petición (hook de Crush, Claude Code, DSH, script…)
        │  POST /v1/hub · /v1/decide · /v1/systemone
        ▼
   ┌──────────────────────────── jevalan-daemon ────────────────────────────┐
   │  execute_as ──┬─ bus ─────────────────► WS /events ──► TUI en vivo       │
   │               │                        (limpio: sin entrada ni decisión)│
   │               └─ Recorder ────────────► sessions/log-AAAAMMDD.jsonl      │
   │  (entrada, decisión y llamadas a backend entran al Recorder por la 2ª    │
   │   vía; nunca por el bus)                                                 │
   └─────────────────────────────────────────────────────────────────────────┘
        │
        ▼
   sessions/log-AAAAMMDD.jsonl ──► jevalan sessions list|show      (CLI)
                              ──► pantalla TUI «sessions»
                              ──► jevalan sessions replay          (offline)
                              ──► jevalan sessions import → config/lab/   (fixtures)
                              ──► [fase 4] export OTLP → visor
```

Piezas nuevas y tocadas:

| Pieza | Qué |
|---|---|
| `src/crates/jevalan-daemon/src/session/` (nuevo) | `Recorder` (escritura) y `Log` (lectura/parseo) |
| `src/crates/jevalan-daemon/src/hub/execute.rs` | llamar `RecordInput` en `execute_as`, `RecordDecision` en `resolve` |
| `src/crates/jevalan-daemon/src/hub/transport.rs` | `Io::backend_keys` llama `RecordBackendCall` |
| `src/crates/jevalan-daemon/src/config.rs` | bloque `sessions` (des/`deny_unknown_fields`) |
| `src/crates/jevalan/src/main.rs` | subcomando `sessions` |
| `src/crates/jevalan-tui/src/screens/sessions.rs` (nuevo) | pantalla de histórico |

El `Recorder` se cuelga de `AppState` como `Option<Arc<Recorder>>`: apagado no
cuesta nada y ningún punto de llamada cambia de firma.

## 6. El registro

JSONL, una línea por hecho:

```json
{"ts":"…","trace_id":"…","client":"crush/crush:243a","type":"EVENT","payload":{…}}
{"ts":"…","trace_id":"…","client":"crush/crush:243a","type":"INPUT","capability":"tool.risk",
 "input":{"tool_name":"bash","tool_input":{"command":"ls"},"cwd":"…","session_id":"…"}}
{"ts":"…","trace_id":"…","type":"DECISION","capability":"tool.risk","verdict":"ask",
 "reason":"algún riesgo ≥ 0.55","source":"model","probabilities":{…}}
{"ts":"…","trace_id":"…","type":"BACKEND_CALL","backend":"kev","node":"risks",
 "request":{…},"response":{"status":200,"body":{…}}}
```

- Directorio: el de datos del usuario, `%LOCALAPPDATA%\jevalan\sessions\`
  (`discovery::data_dir()`,
  [`discovery.rs:8`](../../../src/crates/jevalan-daemon/src/discovery.rs)), junto a
  `shadow.jsonl`.
- Ficheros: `log-AAAAMMDD.jsonl`, rotación diaria.
- Retención: configurable (`retention_days`, por defecto p. ej. 14); se poda al
  arrancar y al rotar. **Nunca** se borra el fichero activo.
- `request`/`response` de backend se guardan tal cual (Bytes), para poder
  reconstruir el replay.

Config nueva en `config/lab/config*.yaml` ([`config.rs`](../../../src/crates/jevalan-daemon/src/config.rs)):

```yaml
sessions:
  enabled: false        # opt-in (D3)
  capture: full         # full | off   (redacted: futuro)
  dir: null             # por defecto, <data>/sessions
  retention_days: 14
```

## 7. El visor

### 7.1 CLI — `jevalan sessions`

- `list [--since <fecha>] [--client <patrón>]` → tabla: cliente, proyecto,
  inicio/fin, nº de trazas, decisiones por veredicto, errores.
- `show <cliente|trace_id>` → línea de tiempo por traza: la llamada (entrada),
  la ruta del flujo (nodos), los backends tocados con latencia, y la decisión
  con veredicto/motivo/probabilidades.
- `--json` en ambos para encadenar con `jq`.
- Salida de texto llana, en el estilo de `shadow report`
  ([`src/crates/jevalan/src/shadow.rs`](../../../src/crates/jevalan/src/shadow.rs)).

### 7.2 TUI — pantalla `sessions`

- Pantalla nueva en el dashboard (hermanas de las actuales):
  lista de sesiones leídas del log, ordenadas por actividad reciente; al
  seleccionar, línea de tiempo reutilizando los widgets de
  [`screens/trace.rs`](../../../src/crates/jevalan-tui/src/screens/trace.rs).
- Sólo lectura; el log se lee al abrir y se refresca a demanda (no hay tail en
  vivo en la v1).

## 8. Reproducción offline

Por cada traza grabada:

1. Reconstruir el `HubRequest` desde la línea `INPUT`.
2. Montar `Transport::Replay` con `Recordings` a partir de las líneas
   `BACKEND_CALL` (clave por nodo, o `"<nodo>.<pregunta>"` para nodos `batch`,
   igual que hoy: [`transport.rs:13`](../../../src/crates/jevalan-daemon/src/hub/transport.rs)).
3. Correr `hub::execute(...)` —el **mismo** camino que `POST /v1/hub`, en
   proceso— y comparar la decisión con el `DECISION` grabado.

Resultado: pass/fail por traza y un veredicto de sesión. Sin red. Una grabación
ausente cae en el comportamiento actual `missing_recording:<key>`
([`transport.rs:111`](../../../src/crates/jevalan-daemon/src/hub/transport.rs)).

`jevalan sessions replay <cliente> [--json]` imprime el informe.

## 9. Import al laboratorio

`jevalan sessions import <cliente> --lab-dir <dir>` escribe, por traza:

- un **fixture** con la `input` y las aserciones derivadas del `DECISION`
  grabado (veredicto esperado), y
- su **cassette** a partir de las líneas `BACKEND_CALL`.

Después, `jevalan lab` los corre igual que cualquier fixture. El import se
valida con `Lab::check`
([`jevalan-lab/src/lib.rs:162`](../../../src/crates/jevalan-lab/src/lib.rs)) para no
producir fixtures que no cargan. Esto es la vía C del diseño: convertir una
sesión real en regresión del banco.

## 10. Export OTLP (fase 4, diseñado aquí)

El `Recorder` admite un sink extra que traduce cada traza a vocabulario
**OpenTelemetry** para verla en cualquier visor estándar.

**Protocolo.** OTLP. Langfuse **sólo** acepta OTLP/HTTP (protobuf o JSON), no
gRPC; Tempo/Jaeger aceptan ambos. OTLP/HTTP cubre a todos. En Rust:
`opentelemetry` + `opentelemetry-otlp` (`http-proto`/`http-json`) +
`opentelemetry_sdk`, activados por config, **apagados por defecto**.

**Convenciones.** OTel **GenAI** (`gen_ai.*`; estado *development* al escribir
esta spec, pero es lo que entienden Langfuse/Grafana):

- LLM: span `chat {model}`, kind `CLIENT`; `gen_ai.operation.name`,
  `gen_ai.provider.name`, `gen_ai.request.model`, `gen_ai.usage.input_tokens`/
  `output_tokens`, `gen_ai.response.finish_reasons`, `gen_ai.conversation.id`.
- Herramienta: span `execute_tool {tool}`; `gen_ai.tool.name`,
  `gen_ai.tool.call.arguments`, `gen_ai.tool.call.result`.
- Flujo/agente: `invoke_workflow {nombre}` / `invoke_agent {nombre}`.

**Mapeo jevalan → OTel:**

| jevalan | OTel |
|---|---|
| traza (`trace_id` hex) | `trace_id` de 128 bits (derivado determinista por hash, para que el replay reconstruya el mismo) |
| sesión (`client`) | `langfuse.session.id` + `gen_ai.conversation.id` + attr `jevalan.client` |
| capacidad (`tool.risk`) | span raíz `invoke_workflow tool.risk` (tipo `guardrail` en Langfuse) |
| nodo `noul`/`choice`/`score`/`batch` | span hijo `chat {model}` con `gen_ai.*` |
| llamada a backend | span hijo `chat {model}`, kind `CLIENT`, `gen_ai.provider.name`, `gen_ai.usage.*` |
| la herramienta (`bash`, `edit`…) | span `execute_tool {tool}` con `gen_ai.tool.*` |
| la decisión | span `guardrail`/`evaluator` con input/output |

**Endpoints de referencia.** Langfuse: `https://cloud.langfuse.com/api/public/otel`,
`Authorization: Basic base64(pk:sk)`, cabecera `x-langfuse-ingestion-version: 4`.
Grafana: vía Tempo (mismo OTLP). Opción recomendada: un **OTel Collector** local
como único destino, que hace fan-out a los visores — así jevalan no conoce
ninguno y el tráfico sigue siendo local por defecto.

Config diferida:

```yaml
telemetry:
  otlp:
    endpoint: ""        # vacío = apagado
    protocol: http/protobuf   # o http/json
    headers: {}
```

> Choque con la regla vigente: la config local declara «nada sale de la máquina»
> ([`config/lab/config.local.yaml`](../../../config/lab/config.local.yaml), y
> [`docs/local-models.md`](../../local-models.md)). Exportar a Langfuse cloud la
> rompería: por eso el sink es opt-in y su destino por defecto es local.

## 11. Errores y casos límite

- **El Recorder nunca falla la petición** (D7): si no puede escribir, se registra
  el error y se sigue.
- **Rotación/poda**: no borran el fichero activo; la poda es por fecha e ignora
  el de hoy.
- **Líneas rotas**: el lector salta líneas mal formadas (como hace hoy
  `shadow report`).
- **Recorder apagado**: `None` en `AppState`; los puntos de llamada son no-ops.
- **Replay sin grabación**: `missing_recording:<key>` (ya implementado).
- **Concurrencia**: un solo escritor posee el descriptor del fichero; la rotación
  lo cambia en un punto único.
- **`deny_unknown_fields`**: el bloque `sessions` hay que declararlo en la
  config del daemon o la carga falla (a propósito).

## 12. Pruebas

- **Recorder**: escribe `INPUT`/`DECISION`/`BACKEND_CALL` y los eventos; apagado
  no escribe; la rotación cambia de fichero; la poda respeta la retención y no
  borra el activo.
- **El bus sigue limpio**: un suscriptor de `/events` **jamás** recibe entrada ni
  decisión (prueba explícita de D2).
- **Lector**: agrupa por `client`, ordena por `ts`, tolera líneas rotas.
- **Replay**: una sesión grabada re-ejecuta a la misma decisión; quitar una
  grabación produce `missing_recording`.
- **Import**: los fixtures/sesiones generados pasan `Lab::check`.
- **CLI**: pruebas de salida plana (y `--json`).
- **TUI**: snapshot de la pantalla `sessions` (el repo ya usa snapshots).
- **E2E**: un cliente falso postea a `/v1/hub` con el recorder activo → aparece
  la sesión → `sessions show` la pinta.

## 13. Fases

1. **Captura + auditoría.** `Recorder`, formato, config, `sessions list|show`.
2. **Reproducción + import.** `sessions replay`, `sessions import`.
3. **Pantalla TUI** de histórico.
4. *(diferida)* **Export OTLP**.

## 14. Alternativas descartadas y riesgos

- **Persistir el bus tal cual** (una línea global sin entradas): no permite
  auditar la llamada ni reproducir. Descartada por insuficiente.
- **Un fichero por sesión** en vez de un log diario: añade ciclo de vida
  (cierre por inactividad, huérfanos) sin ganar nada salvo compartir ficheros
  sueltos. Descartada.
- **Meter entrada/decisión en el bus**: rompe el principio de la TUI en vivo.
  Descartada (D2).
- **Riesgo — secretos en disco** (D3): mitigado por ser opt-in, local-only y con
  retención/poda; la opción `redacted` queda abierta.
- **Riesgo — coste de disco**: la poda por días lo acota; el tamaño de una sesión
  es del orden del de los payloads de backend.
