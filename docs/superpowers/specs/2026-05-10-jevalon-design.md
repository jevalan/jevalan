# jevalan — Diseño (Hito 1)

Fecha: 2026-05-10
Estado: aprobado en conversación, pendiente de revisión de spec

## 1. Propósito

jevalan es un **proxy/gateway daemon local** que se interpone entre clientes
(Crush, CLIs, extensión de VS Code, GUI) y un **motor de decisión** compuesto por
los modelos **jev** y **laya**, expuestos como servicios HTTP.

No es un chat-LLM genérico. Su razón de ser es **decidir y telemetrar**, no
completar texto: ejecuta un pipeline de hooks determinista (con escalada al motor
de decisión cuando la confianza es baja) y emite el flujo completo de decisiones
en tiempo real a todos los suscriptores.

**Resultado esperado (hito 1):** un CLI de prueba dispara una petición y la
interfaz principal (TUI) muestra el flujo completo de eventos y decisiones, con
la GUI web como vista secundaria.

## 2. Principios de arquitectura

- **Cliente/servidor.** El daemon es la autoridad de estado. Los clientes (TUI,
  GUI, CLI, extensión VS Code) son **suscriptores puros**: nunca mutan estado del
  daemon salvo por endpoints explícitos.
- **Orientado a eventos.** El **EventBus** es la espina dorsal. Todo cambio de
  estado se publica como evento. HTTP y WebSocket son *adaptadores* del mismo bus,
  no fuentes de verdad.
- **Transport-agnostic.** El server HTTP/WS es una capa fina sobre el bus y el
  pipeline; los hooks no conocen ni HTTP ni WS.

## 3. Stack y enfoque

- **Enfoque A: binario único con subcomandos.**
  - Core en **Go** (binario ligero, servidor + WS + TUI Charmbracelet).
  - **SDK en TS** para extensiones/scripts.
  - Subcomandos: `serve` (daemon headless), `tui` (interfaz principal), `run`
    (cliente de prueba), `version`.
  - `jevalan tui` puede **autoarrancar** el daemon en modo embebido (mismo
    proceso, `net/http` en goroutine) si no detecta uno en ejecución.
- **Racional:** despliegue trivial (un binario), sin runtime, apto para un daemon
  local. La estructura interna de paquetes deja la puerta abierta a extraer un
  core (`pkg/`, Enfoque C) más adelante sin reescribir — pero **no** se implementa
  en el hito 1 (YAGNI).

## 4. Estructura de módulos

```
jevalan/
├─ cmd/
│  └─ jevalan/
│     └─ main.go            # enruta subcomandos: serve | tui | run | version
├─ internal/
│  ├─ server/               # HTTP + WS: /v1/chat/completions, /v1/decide, /events, /healthz
│  │  ├─ router.go
│  │  ├─ handlers.go
│  │  └─ ws.go              # hub de suscriptores WS (fan-out)
│  ├─ pipeline/             # orquestador de hooks + contratos
│  │  ├─ pipeline.go        # ejecuta middlewares en orden, agrega resultado
│  │  ├─ middleware.go      # interface Middleware + Chain
│  │  └─ context.go         # DecisionContext (entrada/salida por paso)
│  ├─ hooks/                # implementaciones concretas
│  │  ├─ malicious.go       # is-malicious (pre-run/safety)
│  │  ├─ router.go          # jev-skill-router (routing)
│  │  └─ belay.go           # jev-belay (validation/stop)
│  ├─ engine/               # clientes de los modelos de decisión (jev/laya)
│  │  ├─ client.go          # interfaz DecisionEngine
│  │  └─ httpclient.go      # impl HTTP para jev/laya
│  ├─ events/               # EventBus interno
│  │  ├─ bus.go             # publish/subscribe tipado
│  │  └─ event.go           # tipos de evento
│  ├─ tui/                  # interfaz principal (bubbletea)
│  ├─ web/                  # GUI secundaria: assets estáticos embebidos (go:embed)
│  │  └─ dist/
│  └─ config/               # carga de config (archivo + env + flags)
├─ pkg/                     # (vacío en hito 1) reservado para extracción a jevalan-core
├─ web/                     # proyecto de la GUI web (Vite) que compila a internal/web/dist
├─ sdk-ts/                  # SDK/cliente TS para extensiones y scripts
├─ schema/
│  └─ fixtures/             # fixtures JSON compartidos Go/TS (contrato de eventos)
├─ docs/
└─ go.mod
```

## 5. Modelo de eventos

**Envelope de evento (todo canal WS), versionado:**

```jsonc
{
  "v": 1,                       // versión del esquema
  "id": "ulid",                 // id único del evento
  "ts": "RFC3339",              // timestamp
  "trace_id": "ulid",           // correlación de una petición end-to-end
  "seq": 42,                    // orden monotónico por trace
  "type": "HOOK_START",         // tipo de evento
  "source": "pipeline",         // quién lo emite
  "payload": { }                // específico por tipo
}
```

**Tipos de evento del hito 1** (todos con `trace_id` compartido):

| Tipo | Cuándo | Payload mínimo |
|---|---|---|
| `REQUEST_RECEIVED` | entra una petición | `endpoint`, `client` |
| `HOOK_START` | arranca un hook | `hook`, `input_digest` |
| `ROUTED` | el skill-router elige destino | `target`, `reason` |
| `CONFIDENCE_SCORE` | hook puntúa | `score`, `hook` |
| `HOOK_END` | termina un hook | `hook`, `verdict`, `duration_ms` |
| `DECISION_MADE` | veredicto final | `verdict`, `confidence`, `stops_at` |
| `ERROR` | fallo en el pipeline | `stage`, `message` |
| `LAGGED` | subscriptor WS atrasado | `dropped` |

**Contratos de tipos estrictos:**
- **Go:** interfaces en `internal/pipeline` (`Middleware`, `DecisionContext`) y
  tipos de evento en `internal/events` como `struct` con tags `json`; `EventType`
  como tipo enumerado con validación.
- **TS:** `sdk-ts/src/events.ts` espeja el envelope y los payloads como
  *discriminated unions*. En el hito 1 se escriben a mano y se validan contra los
  mismos fixtures JSON que Go (`schema/fixtures/`).

**Reglas:**
- El bus es **in-process, tipado y sin pérdida local**.
- El WS hace *fan-out* con buffer acotado por suscriptor y **drop-oldest** + aviso
  `LAGGED` si un cliente lento se atrasa; **nunca** bloquea el pipeline.
- Cada `trace_id` es una secuencia ordenada por `seq` → la GUI/TUI pueden
  reconstruir y hacer *replay* sin estado extra.
- Los hooks **no** conocen WS ni HTTP: solo publican al bus y devuelven su
  resultado al pipeline.

## 6. Endpoints

| Método | Ruta | Descripción |
|---|---|---|
| POST | `/v1/chat/completions` | **Shim de compatibilidad** OpenAI para que Crush/CLIs apunten aquí. No reenvía a un chat-LLM: su upstream es el motor de decisión. |
| POST | `/v1/decide` | Endpoint nativo del hub de decisiones. |
| GET | `/events` (WS) | Telemetría en vivo (fan-out del bus). |
| GET | `/healthz` | Estado del daemon y de los engines jev/laya. |

## 7. Flujo de datos (end-to-end)

```
Cliente ──HTTP──▶ server.handlers
                     │  asigna trace_id, emite REQUEST_RECEIVED
                     ▼
              pipeline.Run(ctx)
                     │
                     ├─ Middleware 1: is-malicious      ┐
                     │    HOOK_START → CONFIDENCE_SCORE │  cada middleware:
                     │    → HOOK_END                    │  publica al bus
                     ├─ Middleware 2: jev-skill-router  │  y decide
                     │    HOOK_START → ROUTED           │  continue / short-circuit
                     │    → CONFIDENCE_SCORE → HOOK_END │
                     └─ Middleware 3: jev-belay         ┘
                          HOOK_START → CONFIDENCE_SCORE
                          → veredicto final → HOOK_END
                     │
                     ▼  agrega veredicto; emite DECISION_MADE
              server.handlers ──HTTP response──▶ Cliente
```

**Reglas de ejecución:**
- Cada middleware recibe un `DecisionContext` (copias), devuelve `Verdict` +
  `score` + `Action{Continue|Stop|Route}`.
- **Short-circuit:** `is-malicious` con veredicto `deny` detiene el pipeline
  (`stops_at`), sin llamar a los siguientes.
- **Escalada al motor de decisión:** si un middleware no alcanza su umbral de
  confianza con reglas locales, llama a `engine.Client` (jev/laya vía HTTP) y
  fusiona el score. El bus registra el hook igual.
- **Idempotencia de telemetría:** la respuesta HTTP no depende de que el WS haya
  entregado los eventos; el bus es asíncrono respecto al request.

**Subcomandos:**
- `jevalan serve` — solo el daemon.
- `jevalan tui` — conecta (o autoarranca) el daemon y se suscribe a `/events`.
- `jevalan run "<prompt>"` — cliente de prueba; dispara la petición y *stream* los
  eventos de ese `trace_id` en stdout (texto plano, sin TUI).
- `jevalan version` — versión y build info.

**Multi-cliente:** N clientes WS comparten el mismo bus con `trace_id` por
petición; el `seq` permite ordenar aunque lleguen desordenados. TUI y GUI pueden
filtrar por `trace_id`, `hook` o `type`.

## 8. Manejo de errores

- Fallo de un hook → se emite `ERROR{stage, message}`, el middleware devuelve
  `abstain`; el pipeline **continúa** salvo en la clase *safety* (`is-malicious`),
  que *fail-closed* (deny).
- Fallo del motor de decisión (jev/laya caído/timeout) → se registra y se usa el
  score de reglas locales si existe; si no, `abstain` + `ERROR`. Nunca cuelga:
  timeouts por hook (`config.hooks.timeout_ms`).
- Subscriptor WS lento → `drop-oldest` + `LAGGED`; jamás bloquea el pipeline.
- Errores HTTP en `/v1/chat/completions` siguen el shape OpenAI
  (`{"error":{"message","type","code"}}`); `/v1/decide` usa un error shape nativo.

## 9. Configuración y seguridad

**`config.yaml` + env `JEVALAN_*`:**

```yaml
server:
  addr: ":8080"
engine:
  jev:  { url: "http://localhost:9001", timeout_ms: 800 }
  laya: { url: "http://localhost:9002", timeout_ms: 800 }
hooks:
  order: [is-malicious, jev-skill-router, jev-belay]
  confidence_threshold: 0.7
  timeout_ms: 500
log:
  level: info
```

- Precedencia: flags CLI > env > archivo > defaults.
- `jevalan serve --config path` y validación al arranque (falla rápido si falta
  `engine.*.url`).

**Seguridad:**
- Escucha en `127.0.0.1` por defecto; exponer en otra interfaz requiere opt-in
  explícito.
- Opcional: token bearer en `/v1/*` (`JEVALAN_TOKEN`); el WS acepta `?token=` o
  header.
- Sin llamadas salientes salvo a los `engine.*.url` configurados. Nada de secretos
  en logs (los `input_digest` son hashes, no contenido crudo).

## 10. Testing

- **Unit (Go):** cada hook y `pipeline.Run` con tablas de casos (entrada →
  veredicto/score/acción), sin red ni bus real (fakes).
- **Contratos (Go + TS):** validan que los tipos TS deserializan exactamente lo
  que emite el bus Go, usando el mismo fixture JSON en `schema/fixtures/`.
- **Integración:** `server` en puerto efímero, disparar `/v1/decide`, y con un
  cliente WS de prueba afirmar la secuencia de eventos por `trace_id` (orden por
  `seq`, tipos esperados).
- **E2E smoke:** `jevalan run` contra un `serve` con hooks stub → salida
  determinista, código de salida 0.
- **`go test -race`** en CI para el bus y el hub WS.
- **TUI:** probar `ModelUpdate` de bubbletea con mensajes simulados (sin terminal
  real).

**Comandos:**
```
go test ./... -race
go run ./cmd/jevalan serve &
go run ./cmd/jevalan run "hola"
cd sdk-ts && npm test
```

## 11. Desglose del hito 1 (orden de construcción)

1. `go.mod`, `config`, `events` (bus + tipos + envelope) — con tests.
2. `pipeline` + `hooks` stub (`is-malicious`, `jev-skill-router`, `jev-belay`) con
   reglas/umbral — tests de tabla.
3. `engine.Client` HTTP (jev/laya) con timeout y escalada — tests con `httptest`.
4. `server` (`/v1/*`, `/events`, `/healthz`, WS hub) + integración con el bus —
   test de secuencia.
5. `cmd/jevalan` con `serve` y `run` — smoke E2E.
6. `tui` (bubbletea): suscripción WS + panel de eventos/decisiones + autoarranque
   del daemon.
7. `web` (GUI secundaria) compilada a `internal/web/dist` y embebida con
   `go:embed`.
8. `sdk-ts`: cliente WS + tipos de evento; test de contrato contra fixtures.

## 12. Fuera del hito 1 (YAGNI)

- Lógica real de jev/laya (los clientes HTTP apuntan a servicios que aún no
  existen → tests con fakes).
- Extracción a `jevalan-core` / `pkg`.
- Persistencia de historial en disco.
- Auth multiusuario, TLS.
