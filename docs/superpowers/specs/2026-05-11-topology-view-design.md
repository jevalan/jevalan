# Vista de topología animada — Diseño

Fecha: 2026-05-11
Estado: aprobado en conversación, pendiente de revisión de spec
Specs previas: `2026-05-10-jevalan-design.md` (Hito 1), `2026-05-11-tui-architecture-design.md`
Investigación: `docs/research/charmbracelet-graph-visualization.md`

## 1. Propósito

Añadir a la TUI una pantalla que muestre la **topología** de jevalan —clientes,
el hub, y los chips `jev`/`laya`— con **paquetes animados** viajando por las
conexiones: cliente → chip al consultar, chip → cliente al responder. El
movimiento debe ser **fiel a la telemetría**, no decorativo.

## 2. Investigación previa (resumen)

No existe widget de grafo nodo/arista animado para terminal, ni en Charmbracelet
ni en terceros. Charmbracelet no tiene chart/grafo/canvas. Lo más cercano:

- **`NimbleMarkets/ntcharts` v0.5.1** → paquete `canvas`: rejilla de celdas
  direccionable (`New`, `SetCell`, `SetRune`, `SetString`, `View`),
  **compatible con Bubble Tea v1** (exige ≥1.2.2; usamos 1.3.10).
- `ntcharts/v2` exige Bubble Tea v2 → descartado.
- `termdash`/`termui` tienen canvas braille pero su propio bucle de eventos →
  no encajan.

Decisión: **reutilizar `ntcharts/canvas`** como lienzo y construir encima solo la
capa de dominio (nodos, aristas, paquetes).

## 3. Principio rector

Igual que en la arquitectura por pantallas: **core = datos y lógica; TUI = pintar**.

- El **modelo de topología y su reducer viven en core** (`internal/topology`),
  sin `tea` ni `lipgloss`.
- La **TUI solo dibuja** lo que core calcula. El progreso de un paquete se
  **deriva** de tiempos, no se almacena; el modelo no conoce fps ni frames.

## 4. Eventos de motor (core: `internal/events`, `internal/hooks`)

Nuevos tipos de evento:

| Tipo | Cuándo | Payload |
|---|---|---|
| `ENGINE_REQUEST` | antes de llamar a jev/laya | `engine`, `hook` |
| `ENGINE_RESPONSE` | al volver de jev/laya | `engine`, `hook`, `ok`, `duration_ms` |

```go
type EngineRequestPayload struct {
	Engine string `json:"engine"` // "jev" | "laya"
	Hook   string `json:"hook"`
}
type EngineResponsePayload struct {
	Engine     string `json:"engine"`
	Hook       string `json:"hook"`
	OK         bool   `json:"ok"`
	DurationMS int64  `json:"duration_ms"`
}
```

- Se emiten en el **único** punto de llamada al motor: `hooks.escalate`.
- `escalate` gana el parámetro `em *events.Emitter` y `engineID string`.
- Cada hook declara `EngineID string`, fijado en `daemon.BuildPipeline` (config
  actual: `Malicious`→jev, `Router`/`Belay`→laya).
- Flujo de una escalada:
  `HOOK_START → ENGINE_REQUEST → (HTTP) → ENGINE_RESPONSE → CONFIDENCE_SCORE → HOOK_END`.
- Un `ENGINE_REQUEST` sin `ENGINE_RESPONSE` es información real (timeout/caída) y
  la topología lo muestra como paquete fallido.
- `store.Snapshot` gana `EngineCalls int`, que el panel **Resumen** del dashboard
  muestra como una línea `motor` (así el campo no queda muerto).

## 5. Modelo de dominio (core: `internal/topology`)

```
internal/topology/
├─ topology.go     # modelo puro (sin tea/lipgloss)
├─ reducer.go      # eventos → modelo (puro)
└─ topology_test.go
```

```go
type NodeKind int
const ( KindClient NodeKind = iota; KindHub; KindEngine )

type Node struct {
	ID    string   // "clients", "hub", "jev", "laya"
	Label string   // "clientes", "jevalan", "jev", "laya"
	Kind  NodeKind
}

type Edge struct{ From, To string }

type Packet struct {
	TraceID string
	From    string
	To      string
	Started time.Time
	TTL     time.Duration // tiempo de cruce (p.ej. 600ms)
	OK      bool
	Failed  bool
}

type Graph struct {
	Nodes   []Node
	Edges   []Edge
	Packets []Packet
}
```

- **Progreso derivado**: `Progress(p, now) = clamp((now-Started)/TTL, 0, 1)`; no se
  almacena.
- **Reducer puro**:
  ```go
  func Reduce(g Graph, e events.Event, now time.Time) Graph
  ```
  - `ENGINE_REQUEST` → paquetes `clients→hub` y `hub→engine`.
  - `ENGINE_RESPONSE` → paquetes `engine→hub` y `hub→clients`.
  - Correlación ida/vuelta por la clave `(TraceID, Hook)`: si el
    `ENGINE_RESPONSE` trae `ok=false`, se marca `Failed` el paquete de ida con esa
    clave (y aun así se dibuja la vuelta, en rojo).
  - Caduca paquetes con `now-Started > TTL`. **TTL por defecto: 600 ms.**
- **Layout en core**, con posiciones 0..1 (no celdas):
  ```go
  func Layout(g Graph, w, h int) []Placed // Placed{Node; X, Y int}
  ```
  Topología por defecto: `clients` (izq) → `hub` (centro) → `jev`/`laya` (der,
  apilados).
- **Sin API nueva en `store`**: la topología lee `store.Events()`.

## 6. Widget de dibujo (TUI: `internal/tui/widget`)

```go
func DrawTopology(th theme.Theme, g topology.Graph, w, h int) string
```

- Superficie: `ntcharts/canvas` (`canvas.New`, `SetCell`/`SetRune`/`SetString`,
  `View`).
- **Chip** = caja con borde (`theme.Box`) + etiqueta + estado.
- **Arista** = línea de celdas (Bresenham simple) entre centros; `│ ─ ╱ ╲`.
- **Paquete** = rune `●` interpolado sobre la arista, coloreado por `theme`
  según `OK`/`Failed`.
- El widget **no guarda frames**: recibe el `Graph` y pinta el estado actual.

## 7. Pantalla (TUI: `internal/tui/screens/topology`)

- Implementa `screen.Screen`; nueva carpeta + registro en `cmd/jevalan/tui.go`:
  ```go
  Screens: []screen.Screen{ dashboard.New(), topology.New() }
  ```
- `Update`:
  - `tea.WindowSizeMsg` → guarda tamaño.
  - `app.StoreChangedMsg` → procesa **solo eventos nuevos** (`Seq` mayor que el
    último visto) con `topology.Reduce`; **no** reprocesa el buffer.
  - `tea.Tick` → si hay paquetes vivos, reemite tick (~30 fps); si
    `len(Packets)==0`, **deja de tickear**.
  - `KeyMsg c` → limpia paquetes.
- `View(w, h)` → `widget.Panel("Topología", widget.DrawTopology(...))`.
- `Keys()` declara `c`; el resto es global (`tab`, `?`, `q`…).

**Rendimiento:** área acotada al panel; tick solo con paquetes vivos (cero frames
en reposo); reducer O(eventos nuevos).

**Estados no-broken:**
- Sin tráfico → chips dibujados + "esperando consultas…".
- Motor caído → chip en rojo (`Err`) y paquete de ida `Failed` sin vuelta.
- Daemon `down` (del `app`) → hub en rojo.

## 8. Dependencias

Añadir `github.com/NimbleMarkets/ntcharts` (v0.5.1). Verificación obligatoria:
`go mod tidy` **no** debe degradar `bubbletea` (1.3.10), `bubbles` (1.0.0) ni
`lipgloss` (1.1.0). Si degradara, se ancla con `go get` explícito.

## 9. Testing

- **`events`**: `ENGINE_*` válidos; payload serializa.
- **`hooks`**: al escalar se emite exactamente un `ENGINE_REQUEST` y un
  `ENGINE_RESPONSE` (con `ok=false` si el motor falla), con el `engine` correcto
  por hook; capturados con un bus de prueba.
- **`topology`** (puro): `Reduce` (ida, vuelta, fallo), caducidad por `TTL`,
  progreso derivado a mitad de `TTL` ≈ 0.5, `Layout` dentro de `w×h`.
- **`widget/topology`**: contiene las etiquetas y no desborda el ancho;
  render-a-string para inspección.
- **`screens/topology`**: conducida con `storeChangedMsg`/`WindowSizeMsg`/`KeyMsg`;
  el tick se reemite solo con paquetes vivos.

## 10. Desglose (cada paso deja la suite verde)

1. `events`: tipos `ENGINE_REQUEST`/`ENGINE_RESPONSE` + payloads + validación.
2. `hooks`: `EngineID` por hook; `escalate` emite los dos eventos;
   `daemon.BuildPipeline` fija los IDs.
3. `topology`: modelo + `Reduce` + `Layout` (puro).
4. `ntcharts` v0.5.1 + verificación de no-degradación de deps.
5. `widget/topology`: `DrawTopology` sobre canvas.
6. `screens/topology`: pantalla + tick condicional + registro en `cmd`.

## 11. Fuera de alcance (YAGNI)

- `harmonica`/curvas de muelle (mejora posterior; el widget puede aceptar una
  curva sin cambiar la arquitectura).
- Selección de nodos con ratón, zoom, editor de topología.
- Persistencia de métricas por motor.

## 12. Criterios de éxito

- El movimiento de paquetes refleja telemetría real (ida al consultar, vuelta al
  responder; fallo visible).
- Añadir la pantalla no toca ninguna pantalla existente (solo se registra).
- En reposo (sin paquetes vivos) no hay ticks.
- Modelo y reducer se testean sin `tea`; `internal/topology` no importa
  `tea`/`lipgloss`.
- La suite (Go + TS) sigue verde.
