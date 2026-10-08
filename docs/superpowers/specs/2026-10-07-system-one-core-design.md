# Core System One, flujos de decisión y TUI conectada — Diseño

Fecha: 2026-10-07
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-10-07-rust-tui-dashboard-design.md` (dashboard con generador falso, ya implementado en la rama `rust-tui`), `2026-05-10-jevalon-design.md` (Hito 1 en Go, solo referencia)

## 1. Contexto y propósito

Hasta ahora jevalon ejecutaba un pipeline fijo de hooks (`is-malicious`, `jev-skill-router`, `jev-belay`) que adivinaba con regex y palabras clave sobre texto libre y escalaba a «motores» con un contrato propio. Ese diseño acopla jevalon a una sola funcionalidad (guardrail) y no aprovecha lo que los motores realmente son.

**System One** (TypeSafe; modelo `jev`) es una API de decisiones rápidas y tipadas: se envía un `state` y hasta 64 `questions` con nombre, de tres tipos —`choice`, `noul` y `score`—, y devuelve respuestas tipadas con `probabilities` y `confidence` calibradas. Ollama implementa el mismo contrato en local (`POST /v1/systemone`, modelos como `nimble`).

Este sub‑proyecto convierte jevalon en:

1. **Core:** un proxy transparente de System One (`/{backend}/v1/systemone`) con telemetría en vivo y custodia de credenciales.
2. **Capa de flujos:** `/v1/decide/{flow}` ejecuta árboles de decisión declarados en YAML, cuyos nodos son preguntas System One (`choice`, `score`, `noul`) cableadas por sus respuestas, al estilo Node‑RED.
3. **TUI conectada:** el dashboard ya existente se alimenta del daemon real y muestra flujos, backends y el recorrido de cada decisión.

El patrón es el habitual del ecosistema Jev («Jev juzga, el código actúa»): las respuestas tipadas se combinan con reglas locales (umbrales, ramas) para producir un resultado. Referencias: <https://docs.typesafe.ai/concepts/system-one>, <https://docs.ollama.com/api/systemone>, <https://logicrw.github.io/awesome-jev-projects/en/>.

**Fuera de alcance:** GUI web, SDK TS, código Go (se conserva como referencia, no se toca).

## 2. Arquitectura

### 2.1 Crates

| Crate | Responsabilidad | Estado |
|---|---|---|
| `jevalon-events` | Contrato de eventos v2 (sección 5) | existe, se reescribe |
| `jevalon-flow` | Modelo de flujo, parseo YAML, validación, ejecución paso a paso. **Puro**: sin HTTP ni tokio; recibe un `trait Ask` | nuevo |
| `jevalon-daemon` | Servidor HTTP (axum/tokio), proxy, `/v1/decide`, bus, WebSocket `/events`, recarga de `flows/` | nuevo |
| `jevalon-tui` | Dashboard, pantalla de flujo, pantalla de traza | existe, se adapta |
| `jevalon` | Binario: `serve`, `tui`, `tui --fake` | existe, se amplía |

```
cliente ─HTTP─▶ jevalon-daemon ─┬─ /{backend}/v1/systemone ──reenvía──▶ backend
                                └─ /v1/decide/{flow} ─▶ jevalon-flow ─Ask─▶ backend
                      │
                   bus (broadcast) ──WS /events──▶ jevalon-tui
```

### 2.2 Decisiones

- `jevalon-flow` no conoce la red. `Ask` recibe `(backend, model, state, question)` y devuelve la respuesta tipada o un error; el daemon lo implementa con `reqwest`, los tests con un fake.
- La TUI sigue recibiendo eventos por `mpsc::Receiver<Event>`; la fuente es el generador falso o un hilo que lee el WebSocket del daemon (`tungstenite`, síncrono).
- `jevalon tui` usa el daemon que ya esté levantado; si no responde, lo arranca **dentro del mismo proceso** y lo apaga al salir (sección 4.5).
- Dependencias nuevas permitidas: `tokio`, `axum` (con `ws`), `reqwest` (rustls), `serde_yaml`, `tungstenite`, `notify` (vigilar `flows/`); solo para tests: `tokio-tungstenite`, `futures-util`. Se suman a las del plan anterior (`serde`, `serde_json`, `ratatui`, `rataflow`, `tachyonfx`, `clap`, `insta`).

## 3. Flujos

### 3.1 Fichero

`flows/<nombre>.yaml`; el nombre del fichero (sin extensión) es el `{flow}` de la URL. Nombres válidos: `[a-z0-9][a-z0-9-]*`.

```yaml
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

- Cada nodo hereda `backend`, `model` y `min_confidence` de `defaults` si no los declara.
- `criteria` se traslada sin cambios a la pregunta System One (`choice`: mapa clave → descripción o `null`; `score`: lista de niveles; `noul`: opcional, solo claves `"true"`/`"false"`).
- Una salida tiene `outcome` (string libre, obligatorio) y `data` (JSON opcional, se devuelve tal cual).
- Los nombres de nodo y de salida comparten espacio de nombres; no puede haber colisiones.

### 3.2 Puertos

| Tipo | Puertos de respuesta | Regla |
|---|---|---|
| `noul` | `true`, `false` | `true` si `noul >= threshold` (por defecto 0.5) |
| `choice` | una por clave de `criteria` | la clave de `choice` devuelta |
| `score` | rangos `a..b` | intervalos `[a, b)`; el último incluye su extremo superior; deben cubrir `[0, len(criteria)-1]` sin huecos ni solapes |

Puertos comunes, opcionales:

- `low-confidence`: se toma si `confidence < min_confidence`, **antes** que el puerto de respuesta. Sin cablear, la confianza baja se ignora.
- `error`: se toma si el backend falla (timeout, HTTP ≠ 2xx, respuesta no parseable o sin la pregunta). Sin cablear, el flujo termina con `502` y el `path` parcial.

### 3.3 Validación

Al cargar, un flujo es **inválido** si:

1. `start` o algún destino de `out` no existe como nodo o salida;
2. hay ciclos (debe ser un DAG);
3. algún nodo no cablea **todos** sus puertos de respuesta;
4. los rangos de un `score` no cubren la escala o se solapan;
5. `choice` no tiene entre 2 y 255 opciones, o `score` entre 2 y 26 niveles;
6. `threshold` o `min_confidence` fuera de `[0, 1]`;
7. algún `backend` no está en la config;
8. hay puertos en `out` que no corresponden al tipo del nodo;
9. hay nodos inalcanzables desde `start` (aviso fatal: se rechaza, para que nadie crea que un nodo se ejecuta cuando no);
10. el flujo se llama `passthrough` (nombre reservado para el puerto fijo de la TUI);
11. una opción de `choice` se llama `error` o `low-confidence` (chocaría con los puertos comunes).

Un flujo inválido no se carga; se emite `FLOW_INVALID` con el motivo y los demás siguen sirviendo. `jevalon-flow` expone la validación como función pura para usarla también en tests y, más adelante, en el editor.

### 3.4 Ejecución

- Desde `start`, por cada nodo: una request System One con el `state` de la petición y **una** pregunta (nombre = nombre del nodo); se elige puerto; se avanza.
- Al llegar a una salida se responde. Al ser un DAG validado, los pasos están acotados por el número de nodos.
- Las ejecuciones en curso usan la versión del flujo con la que empezaron (el flujo es `Arc` inmutable).

### 3.5 API

```
POST /v1/decide/{flow}
{ "state": <string | objeto | array>, "client": "crush", "client_trace_id"?: "…" }

200 { "flow": "agent-guard", "outcome": "allow", "data"?: {…}, "trace_id": "…", "client_trace_id"?: "…",
      "path": [ { "node": "destructive", "backend": "ollama", "model": "nimble",
                  "answer": 0.12, "confidence": 0.71, "port": "false", "duration_ms": 38 }, … ] }
400 cuerpo inválido · 404 flujo inexistente · 502 fallo de backend sin `error` cableado (incluye `path` parcial)
```

`answer` es JSON: número para `noul`/`score`, string para `choice`.

El `trace_id` lo genera **siempre** jevalon (único por petición). Si el cliente envía `client_trace_id` (string de hasta 128 caracteres; si no, `400`), se devuelve tal cual en la respuesta y no viaja en los eventos.

### 3.6 Recarga en caliente

Se vigila `flows_dir`. Al crear/modificar un fichero: se valida; si es válido sustituye al anterior y se emite `FLOW_LOADED`; si no, se mantiene la versión previa (si la había) y se emite `FLOW_INVALID`. Al borrarlo, el flujo deja de servirse (`404`) y se emite `FLOW_REMOVED`.

## 4. Daemon

### 4.1 Config

`config.yaml`; precedencia: flags > `JEVALON_*` > fichero > defaults. `.env` se carga al arrancar sin pisar variables ya definidas.

```yaml
server:  { addr: "127.0.0.1:8080", token_env: JEVALON_TOKEN }
backends:
  typesafe: { url: "https://api.typesafe.ai", api_key_env: TYPESAFE_API_KEY, timeout_ms: 2000 }
  ollama:   { url: "http://localhost:11434", timeout_ms: 5000 }
default_backend: ollama
flows_dir: ./flows
```

Validación al arrancar: falla rápido si `default_backend` no existe, si una `url` no es http(s), o si `api_key_env` apunta a una variable vacía.

### 4.2 Rutas

| Ruta | Comportamiento |
|---|---|
| `POST /{backend}/v1/systemone` | Reenvía el body **byte a byte** a `backends.<backend>.url + /v1/systemone`; añade `Authorization: Bearer <key>` si hay `api_key_env`; devuelve status y body del backend sin tocar. Solo lee `model` del body para telemetría |
| `POST /v1/systemone` | Igual, contra `default_backend` |

El cliente puede identificarse con la cabecera `X-Jevalon-Client` (en passthrough; en `decide` va en el body); sin ella, `client = "unknown"`. Nombres de backend válidos: `[a-z0-9-]+`, distintos de `v1`.
| `POST /v1/decide/{flow}` | Sección 3.5 |
| `GET /v1/flows` | Definición completa de cada flujo cargado (nodos, tipos, puertos, backend, modelo, salidas) y lista de inválidos con motivo |
| `GET /events` | WebSocket; un mensaje JSON por evento |
| `GET /healthz` | `ok`, sin auth |

TypeSafe: base `https://api.typesafe.ai`, `POST /v1/systemone`, cabecera `Authorization: Bearer $TYPESAFE_API_KEY` (verificado en su quickstart). Ollama: `POST http://localhost:11434/v1/systemone`, sin auth.

### 4.3 Seguridad

- Escucha en `127.0.0.1` por defecto; otra interfaz requiere configurarla explícitamente.
- Con `JEVALON_TOKEN` definido, toda ruta salvo `/healthz` exige `Authorization: Bearer <token>`; el WebSocket acepta además `?token=`.
- Las claves de backend no aparecen en logs ni eventos. La cabecera `Authorization` del cliente **nunca** se reenvía al backend.
- `{backend}` desconocido → `404`; jamás se interpreta como URL. Solo hay salidas a las `url` configuradas.
- Límite de body: 64 KiB (`413`). Imágenes fuera de este hito.
- Los eventos no incluyen `state` ni `instructions` (sección 5).

### 4.4 Bus

`tokio::sync::broadcast` con capacidad fija. Un suscriptor que se queda atrás recibe `LAGGED { dropped }` y continúa; nunca frena a los demás.

### 4.5 CLI

- `jevalon serve [--config <path>]`
- `jevalon tui [--url ws://127.0.0.1:8080/events] [--token …] [--config <path>]` — si `GET /healthz` del host de `--url` responde `ok`, se conecta a ese daemon; si no hay nada escuchando, arranca el daemon embebido (con `--config` o los valores por defecto) en esa dirección y se conecta a él; si el puerto lo ocupa otra cosa, termina con un error claro. El daemon embebido no escribe en stdout (la TUI ocupa la pantalla) y muere con la TUI. Reconecta con backoff y lo indica en la barra de estado.
- `jevalon tui --demo [--rate <req/s>]` — como el anterior, pero si arranca el daemon embebido lo hace contra **dos backends System One simulados** dentro del proceso (`typesafe` y `ollama`, en puertos libres, con latencia y un pequeño porcentaje de fallos) y lanza un **simulador de tráfico** (`decide` sobre los flujos cargados y algún passthrough, con clientes rotando). Si el daemon ya estaba levantado, solo añade el simulador contra él.
- `jevalon tui --fake [--fake-rate] [--fake-seed] [--fx]` — sin daemon, como hoy.

## 5. Contrato de eventos v2

Sobre sin cambios salvo la versión: `{ v: 2, id, ts, trace_id, seq, source, kind }`. Los eventos de una petición comparten `trace_id`; `seq` crece dentro de la traza.

| `kind` | Campos |
|---|---|
| `REQUEST_RECEIVED` | `client`, `endpoint` (`decide` \| `systemone`), `flow`?, `backend`? |
| `NODE_START` | `flow`, `node`, `type`, `backend`, `model` |
| `BACKEND_REQUEST` | `backend`, `model`, `questions` |
| `BACKEND_RESPONSE` | `backend`, `ok`, `status`, `duration_ms`, `input_tokens`? |
| `NODE_END` | `flow`, `node`, `answer`, `confidence`, `port` |
| `DECISION_MADE` | `flow`, `outcome`, `path_len`, `duration_ms` |
| `PASSTHROUGH_DONE` | `backend`, `model`, `status`, `duration_ms` |
| `FLOW_LOADED` | `flow`, `nodes`, `definition` (el flujo validado en JSON) |
| `FLOW_INVALID` | `flow`, `reason` |
| `FLOW_REMOVED` | `flow` |
| `BACKENDS` | `backends` (lista de nombres configurados) |
| `ERROR` | `stage`, `message` |
| `LAGGED` | `dropped` |

- No se emiten `state` ni `instructions`.
- En passthrough no se parsean las preguntas: solo `REQUEST_RECEIVED`, `BACKEND_REQUEST` (con `questions` contado si el JSON lo permite, 0 si no), `BACKEND_RESPONSE` y `PASSTHROUGH_DONE`.
- Desaparecen `HOOK_START`, `HOOK_END`, `ROUTED`, `CONFIDENCE_SCORE`, `ENGINE_REQUEST`, `ENGINE_RESPONSE`.
- `schema/` se regenera desde el crate. Los fixtures v1 (`schema/fixtures/*.json`) se conservan mientras `sdk-ts` los use; los v2 viven en `schema/fixtures/v2/`.
- Al abrirse una conexión a `/events`, el daemon envía primero un `FLOW_LOADED` por cada flujo cargado, con `trace_id = flow:<nombre>:<versión>` y `seq = 1`; así la TUI conoce los flujos sin otra petición.
- Al abrirse una conexión a `/events`, antes de los `FLOW_LOADED`, el daemon envía un `BACKENDS` con los nombres de los backends configurados (`trace_id = backends:<arranque>`, `seq = 1`); la TUI pinta un chip por cada uno aunque ningún flujo lo use. Como los flujos, se trata como estado y se aplica siempre.
- La TUI trata `FLOW_LOADED`/`FLOW_REMOVED` como estado, no como historial: al conectar (`SourceStatus::Connected`) vacía su lista de flujos y los puertos de flujo, y aplica cada `FLOW_LOADED`/`FLOW_REMOVED` aunque su `(trace_id, seq)` ya se haya visto (es idempotente). Así, tras reiniciar el daemon o cambiar flujos con la TUI desconectada, la lista coincide con la del daemon y no se duplica nada.

## 6. TUI

### 6.1 Dashboard

La topología conserva el aspecto actual (switch con LED y chips DIP) con otro significado:

- **Izquierda:** clientes (sin cambios).
- **Switch:** un puerto por flujo cargado + puerto fijo `passthrough`. El LED del puerto toma el color del último `outcome` (o del último status en passthrough).
- **Chips:** un chip por backend de la config; `✖ down` tras errores consecutivos de `BACKEND_RESPONSE`.
- **Paquetes:** cliente → puerto → backend y vuelta, con el color del `outcome`.
- Colores de `outcome` en `theme.rs`: `allow` verde, `deny` rojo, `ask-user` amarillo, `abstain` amarillo tenue, cualquier otro accent; errores en rojo claro.

Métricas: req/s, reparto de `outcome`s, latencia por backend, errores. Feed: `hora · cliente · flujo · outcome · confianza del último nodo`.

### 6.2 Pantalla de flujo

`enter` sobre un puerto de flujo. Grafo con rataflow, una columna por nivel de profundidad desde `start`:

- Nodos: caja con `tipo · nombre` y `backend · modelo`; muestra la última respuesta y su confianza.
- Salidas: caja pequeña con el `outcome`, coloreada por el tema.
- Aristas etiquetadas con su puerto y un contador de recorridos; los paquetes viajan por las aristas realmente tomadas (`NODE_END.port`).
- Fuente de la estructura: el campo `definition` de `FLOW_LOADED` (reenviado al conectar) y `FLOW_REMOVED`. La TUI no hace peticiones HTTP.

### 6.3 Pantalla de traza

Una fila por nodo del `path`: nombre, respuesta, confianza, puerto, duración; al final el `outcome` y `data`.

### 6.4 Generador falso

`--fake` incluye dos flujos de ejemplo embebidos (`agent-guard`, `model-route`) y dos backends ficticios (`typesafe`, `ollama`). Genera trazas recorriéndolos con respuestas deterministas por semilla, con errores y timeouts ocasionales, y emite exactamente los mismos eventos v2 que el daemon. Los flujos de ejemplo se publican también en `flows/` del repositorio.

## 7. Errores

| Situación | Resultado |
|---|---|
| Body no JSON o sin `state` en `decide` | `400` |
| Flujo inexistente | `404` |
| Backend falla con `error` cableado | sigue por `error`; `NODE_END.port = "error"` |
| Backend falla sin `error` cableado | `502` con `path` parcial; `ERROR{stage:"backend"}` |
| Respuesta System One sin la pregunta o con tipo distinto | tratado como fallo de backend |
| `{backend}` desconocido en passthrough | `404` |
| Backend caído en passthrough | `502` con `{"error": "..."}` al estilo System One |
| YAML inválido en recarga | se mantiene la versión previa; `FLOW_INVALID` |
| WebSocket del TUI caído | reconexión con backoff; aviso en barra de estado |

## 8. Tests

- **`jevalon-flow`:** un test por regla de validación (3.3); ejecución con `Ask` falso cubriendo cada tipo de puerto, `low-confidence` con y sin cablear, `error` con y sin cablear, extremos de rangos de `score`, herencia de `defaults`.
- **`jevalon-daemon`** (integración contra un backend falso local): passthrough byte a byte, inyección de clave, no reenvío del `Authorization` del cliente, `{backend}` desconocido, token obligatorio, límite de 64 KiB, `decide` de principio a fin con la secuencia de eventos por WebSocket, recarga en caliente válida e inválida, `LAGGED`.
- **`jevalon-tui`:** snapshots `insta` del dashboard y de la pantalla de flujo; reducer de topología con eventos v2; generador falso determinista por semilla.
- Cada tarea termina con `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test` en verde.

## 9. Fases siguientes (documentadas, no implementadas)

1. **Batching por capas:** nodos independientes del mismo nivel que comparten backend y modelo se agrupan en una sola request System One (hasta 64 preguntas, mismo `state`). El modelo mental (árbol con ramas) no cambia; es una optimización del ejecutor.
2. **Editor visual de flujos** en la TUI con rataflow, leyendo y escribiendo los mismos YAML y usando la validación de `jevalon-flow`.
3. **Fallback automático entre backends** fuera de los flujos (passthrough).
4. **Imágenes** en `state` (límite 32 MiB).
5. Retirar el código Go; retomar la GUI web.
