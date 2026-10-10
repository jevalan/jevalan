# Vista de topología animada — Plan de Implementación

> **Estado real (2026-10-10):** este plan quedó **congelado y superado** por la reescritura en Rust por la reescritura en Rust; se conserva por historia.
> Sus 41 casillas siguen sin marcar y no describen el presente: la vista de topología vive hoy en `crates/jevalon-tui/src/topology/`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Añadir a la TUI una pantalla de topología con chips (cliente, hub, jev, laya) y paquetes animados por las conexiones, dirigidos por telemetría real de llamadas al motor.

**Architecture:** Eventos `ENGINE_REQUEST`/`ENGINE_RESPONSE` en core (emitidos en `hooks.escalate`). Modelo y reducer puros en `internal/topology` (sin `tea`). Widget de dibujo sobre `ntcharts/canvas`. Pantalla nueva registrada en `app` (no toca las existentes).

**Tech Stack:** Go 1.26, bubbletea v1, lipgloss, `NimbleMarkets/ntcharts` v0.5.1 (canvas), `coder/websocket`.

**Spec:** `docs/superpowers/specs/2026-05-11-topology-view-design.md`

## Global Constraints

- **Frontera:** `internal/topology` (y demás core) **no** importa `tea` ni `lipgloss`. La TUI no duplica lógica de core.
- `TTL` por defecto de un paquete: **600 ms**. Progreso **derivado** de `Started`/`TTL`, nunca almacenado.
- Tick de animación ~30 fps y **solo mientras hay paquetes vivos** (en reposo, cero frames).
- Correlación ida/vuelta por `(TraceID, Hook)`; `ok=false` marca fallida la ida.
- `ntcharts` v0.5.1 debe **no** degradar `bubbletea` 1.3.10 / `bubbles` 1.0.0 / `lipgloss` 1.1.0.
- Cada paso deja `go test ./...` verde.
- `store.Snapshot.EngineCalls` lo consume el panel Resumen del dashboard (no dejar campo muerto).

## Review Focus

- **Fidelidad del movimiento:** cada paquete nace de un evento real; sin telemetría, sin animación.
- **Import cycle:** la pantalla necesita los msgs de `app` (`StoreChangedMsg`/`TickMsg`) pero `app` importa `screen`; resolver sin ciclos.
- **Frontera core/TUI:** `internal/topology` sin `tea`/`lipgloss`.
- **Coste en reposo:** sin paquetes vivos no debe haber ticks ni repintados.
- **Degradación de deps:** `ntcharts` no puede bajar la versión de bubbletea/lipgloss/bubbles.

---

## Task 1: Eventos de motor en `internal/events`

**Files:**
- Modify: `internal/events/event.go`
- Modify: `internal/events/bus_test.go`

**Interfaces:**
- Produces: `events.EngineRequest`, `events.EngineResponse` (EventType); `events.EngineRequestPayload{Engine, Hook string}`; `events.EngineResponsePayload{Engine, Hook string; OK bool; DurationMS int64}`.

- [ ] **Step 1: Añadir tests que fallan**

Añadir a `internal/events/bus_test.go`:

```go
func TestEngineEventTypesValid(t *testing.T) {
	if !EngineRequest.Valid() || !EngineResponse.Valid() {
		t.Fatal("ENGINE_REQUEST/ENGINE_RESPONSE should be valid")
	}
}

func TestEnginePayloadsSerialize(t *testing.T) {
	bus := NewBus()
	ch, cancel := bus.Subscribe(4)
	defer cancel()
	em := NewEmitter(bus, "t1", "pipeline")
	em.Emit(EngineRequest, EngineRequestPayload{Engine: "laya", Hook: "jev-belay"})

	e := <-ch
	var p EngineRequestPayload
	if err := json.Unmarshal(e.Payload, &p); err != nil {
		t.Fatal(err)
	}
	if p.Engine != "laya" || p.Hook != "jev-belay" {
		t.Fatalf("payload = %+v", p)
	}
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/events/ -run TestEngine`
Expected: FAIL — `undefined: EngineRequest`.

- [ ] **Step 3: Implementar en `internal/events/event.go`**

Añadir a las constantes:

```go
	EngineRequest  EventType = "ENGINE_REQUEST"
	EngineResponse EventType = "ENGINE_RESPONSE"
```

Añadir a `Valid()`:

```go
	case EngineRequest, EngineResponse:
		return true
```

Añadir los payloads:

```go
type EngineRequestPayload struct {
	Engine string `json:"engine"`
	Hook   string `json:"hook"`
}

type EngineResponsePayload struct {
	Engine     string `json:"engine"`
	Hook       string `json:"hook"`
	OK         bool   `json:"ok"`
	DurationMS int64  `json:"duration_ms"`
}
```

- [ ] **Step 4: Ejecutar para verlo pasar**

Run: `go test ./internal/events/ -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add internal/events
git commit -m "Add engine-call events to the telemetry contract"
```

---

## Task 2: Emitir los eventos desde `hooks` y fijar los IDs en `daemon`

**Files:**
- Modify: `internal/hooks/malicious.go` (escalate + struct + llamada)
- Modify: `internal/hooks/router.go`, `internal/hooks/belay.go`
- Modify: `internal/hooks/hooks_test.go`
- Modify: `internal/daemon/daemon.go` (BuildPipeline fija `EngineID`)
- Modify: `internal/store/store.go` (+`EngineCalls`) y `internal/store/store_test.go`
- Modify: `internal/tui/screens/dashboard/dashboard.go` (+línea `motor`) y su test

**Interfaces:**
- Consumes: `events.EngineRequest/EngineResponse`, payloads.
- Produces: hooks con campo `EngineID string`; `escalate(ctx, res, c, engineID string, threshold float64, timeout time.Duration, em *events.Emitter) pipeline.Result`; `store.Snapshot.EngineCalls int`.

- [ ] **Step 1: Añadir el test de emisión que falla**

Añadir a `internal/hooks/hooks_test.go`:

```go
func TestEscalateEmitsEngineEvents(t *testing.T) {
	bus := events.NewBus()
	ch, cancel := bus.Subscribe(16)
	defer cancel()
	em := events.NewEmitter(bus, "t", "pipeline")

	h := &Malicious{Engine: stubEngine{d: engine.Decision{Score: 0.95, Label: "allow"}}, EngineID: "jev", Threshold: 0.7}
	h.Handle(&pipeline.DecisionContext{Input: "benign"}, em)

	req := <-ch
	resp := <-ch
	if req.Type != events.EngineRequest || resp.Type != events.EngineResponse {
		t.Fatalf("got %s then %s", req.Type, resp.Type)
	}
	var rp events.EngineResponsePayload
	if err := json.Unmarshal(resp.Payload, &rp); err != nil {
		t.Fatal(err)
	}
	if rp.Engine != "jev" || !rp.OK {
		t.Fatalf("response = %+v", rp)
	}
}

func TestEscalateEmitsFailedResponseOnEngineError(t *testing.T) {
	bus := events.NewBus()
	ch, cancel := bus.Subscribe(16)
	defer cancel()
	em := events.NewEmitter(bus, "t", "pipeline")

	h := &Malicious{Engine: stubEngine{err: context.DeadlineExceeded}, EngineID: "jev", Threshold: 0.7}
	h.Handle(&pipeline.DecisionContext{Input: "benign"}, em)

	<-ch
	resp := <-ch
	var rp events.EngineResponsePayload
	if err := json.Unmarshal(resp.Payload, &rp); err != nil {
		t.Fatal(err)
	}
	if rp.OK {
		t.Fatal("expected ok=false on engine error")
	}
}
```

Añadir el import `"encoding/json"` a `hooks_test.go`.

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/hooks/ -run TestEscalateEmits`
Expected: FAIL — `unknown field EngineID` / sin eventos.

- [ ] **Step 3: Modificar `internal/hooks/malicious.go`**

Cambiar el struct y la llamada, y `escalate`:

```go
type Malicious struct {
	Engine    engine.Client
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}

func (h *Malicious) Handle(ctx *pipeline.DecisionContext, em *events.Emitter) pipeline.Result {
	for _, re := range maliciousPatterns {
		if re.MatchString(ctx.Input) {
			return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Deny, Score: 0.98, Action: pipeline.Stop, StopsAt: h.Name(), Reason: "matched malicious pattern"}
		}
	}
	res := pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.2, Action: pipeline.Continue}
	return escalate(ctx, res, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
}

// escalate calls the decision engine when local confidence is below threshold.
// It emits ENGINE_REQUEST/ENGINE_RESPONSE so the topology view can animate the call.
func escalate(ctx *pipeline.DecisionContext, res pipeline.Result, c engine.Client, engineID string, threshold float64, timeout time.Duration, em *events.Emitter) pipeline.Result {
	if c == nil || res.Score >= threshold {
		return res
	}
	if timeout <= 0 {
		timeout = 500 * time.Millisecond
	}
	if em != nil {
		em.Emit(events.EngineRequest, events.EngineRequestPayload{Engine: engineID, Hook: res.Hook})
	}
	start := time.Now()
	cctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()
	d, err := c.Decide(cctx, engine.Request{TraceID: ctx.TraceID, Hook: res.Hook, Input: ctx.Input})
	if em != nil {
		em.Emit(events.EngineResponse, events.EngineResponsePayload{
			Engine:     engineID,
			Hook:       res.Hook,
			OK:         err == nil,
			DurationMS: time.Since(start).Milliseconds(),
		})
	}
	if err != nil {
		res.Verdict = pipeline.Abstain
		return res
	}
	res.Score = d.Score
	switch d.Label {
	case "deny":
		res.Verdict = pipeline.Deny
		res.Action = pipeline.Stop
		res.StopsAt = res.Hook
	case "allow":
		res.Verdict = pipeline.Allow
	}
	res.Reason = d.Reason
	return res
}
```

- [ ] **Step 4: Modificar `router.go` y `belay.go`**

En ambos, añadir `EngineID string` al struct y pasar el emitter + id:

`router.go`:

```go
type Router struct {
	Engine    engine.Client
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}
```

y en la rama sin match:

```go
	res := pipeline.Result{Hook: h.Name(), Verdict: pipeline.Abstain, Score: 0.1, Action: pipeline.Continue}
	return escalate(ctx, res, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
```

`belay.go`:

```go
type Belay struct {
	MaxInput  int
	Engine    engine.Client
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}
```

y el retorno final:

```go
	return escalate(ctx, pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.85, Action: pipeline.Continue}, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
```

`Belay.Handle` debe pasar a usar `em *events.Emitter` (hoy `_`).

- [ ] **Step 5: Ejecutar hooks**

Run: `go test ./internal/hooks/ -v`
Expected: PASS.

- [ ] **Step 6: Fijar los IDs en `internal/daemon/daemon.go`**

En `BuildPipeline`, dentro del `switch`:

```go
		case "is-malicious":
			mws = append(mws, &hooks.Malicious{Engine: jev, EngineID: "jev", Threshold: th, Timeout: to})
		case "jev-skill-router":
			mws = append(mws, &hooks.Router{Engine: laya, EngineID: "laya", Threshold: th, Timeout: to})
		case "jev-belay":
			mws = append(mws, &hooks.Belay{MaxInput: 4000, Engine: laya, EngineID: "laya", Threshold: th, Timeout: to})
		}
```

- [ ] **Step 7: Añadir `EngineCalls` al store (con test)**

Test en `internal/store/store_test.go`:

```go
func TestSnapshotCountsEngineCalls(t *testing.T) {
	s := New(50)
	em := events.NewEmitter(s, "t", "pipeline")
	em.Emit(events.EngineRequest, events.EngineRequestPayload{Engine: "laya", Hook: "h"})
	em.Emit(events.EngineResponse, events.EngineResponsePayload{Engine: "laya", Hook: "h", OK: true})
	if got := s.Snapshot().EngineCalls; got != 1 {
		t.Fatalf("EngineCalls = %d, want 1", got)
	}
}
```

Implementación en `store.go`: añadir `EngineCalls int` a `Snapshot` y, en el `switch` de `Snapshot()`:

```go
		case events.EngineRequest:
			snap.EngineCalls++
```

- [ ] **Step 8: Mostrar `motor` en el panel Resumen del dashboard**

En `internal/tui/screens/dashboard/dashboard.go`, dentro de `summaryBody`, añadir a la lista:

```go
		line("motor", snap.EngineCalls),
```

Y en `dashboard_test.go`, dentro de `TestDashboardRendersStoreSnapshot`, añadir `"motor"` a la lista `want`.

- [ ] **Step 9: Suite**

Run: `go vet ./... && go test ./...`
Expected: PASS.

- [ ] **Step 10: Commit**

```bash
git add internal/hooks internal/daemon internal/store internal/tui/screens/dashboard
git commit -m "Report engine calls so the topology can reflect real traffic"
```

---

## Task 3: Modelo y reducer puros en `internal/topology`

**Files:**
- Create: `internal/topology/topology.go`
- Create: `internal/topology/reducer.go`
- Create: `internal/topology/topology_test.go`

**Interfaces:**
- Consumes: `events.Event`, `events.EngineRequestPayload/EngineResponsePayload`.
- Produces: `topology.Node`, `NodeKind` (`KindClient/KindHub/KindEngine`), `Edge`, `Packet`, `Graph`; `topology.DefaultGraph() Graph`; `topology.DefaultTTL`; `topology.Reduce(g, e, now) Graph`; `topology.Progress(p, now) float64`; `topology.Placed`, `topology.Layout(g, w, h) []Placed`; `topology.Position(g, id) (Placed, bool)`.

- [ ] **Step 1: Escribir los tests que fallan**

`internal/topology/topology_test.go`:

```go
package topology

import (
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/events"
)

func engineReq(traceID, engine, hook string) events.Event {
	return events.NewEvent(traceID, "pipeline", 1, events.EngineRequest, events.EngineRequestPayload{Engine: engine, Hook: hook})
}

func engineResp(traceID, engine, hook string, ok bool) events.Event {
	return events.NewEvent(traceID, "pipeline", 2, events.EngineResponse, events.EngineResponsePayload{Engine: engine, Hook: hook, OK: ok})
}

func TestReduceSpawnsOutboundOnRequest(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "jev-belay"), now)
	if len(g.Packets) != 2 {
		t.Fatalf("packets = %d, want 2", len(g.Packets))
	}
	if g.Packets[0].To != "hub" || g.Packets[1].To != "laya" {
		t.Fatalf("packets = %+v", g.Packets)
	}
}

func TestReduceSpawnsReturnOnResponse(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, engineResp("t1", "laya", "h", true), now)
	// 2 outbound + 2 return
	if len(g.Packets) != 4 {
		t.Fatalf("packets = %d, want 4", len(g.Packets))
	}
}

func TestReduceMarksOutboundFailed(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, engineResp("t1", "laya", "h", false), now)
	failed := 0
	for _, p := range g.Packets {
		if p.Failed {
			failed++
		}
	}
	if failed == 0 {
		t.Fatal("expected the outbound packet to be marked failed")
	}
}

func TestReduceExpiresPackets(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, events.NewEvent("t2", "pipeline", 3, events.RequestReceived, nil), now.Add(2*DefaultTTL))
	if len(g.Packets) != 0 {
		t.Fatalf("expected all packets expired, got %d", len(g.Packets))
	}
}

func TestProgressIsDerivedFromTime(t *testing.T) {
	now := time.Now()
	p := Packet{From: "a", To: "b", Started: now, TTL: time.Second}
	if got := Progress(p, now.Add(500*time.Millisecond)); got < 0.49 || got > 0.51 {
		t.Fatalf("progress = %v, want ~0.5", got)
	}
	if got := Progress(p, now.Add(2*time.Second)); got != 1 {
		t.Fatalf("progress = %v, want 1", got)
	}
}

func TestLayoutStaysInsideBounds(t *testing.T) {
	placed := Layout(DefaultGraph(), 80, 24)
	if len(placed) != 4 {
		t.Fatalf("placed = %d", len(placed))
	}
	for _, p := range placed {
		if p.X < 0 || p.X >= 80 || p.Y < 0 || p.Y >= 24 {
			t.Fatalf("node %s out of bounds: %+v", p.Node.ID, p)
		}
	}
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/topology/ -v`
Expected: FAIL — `undefined: Reduce`.

- [ ] **Step 3: Implementar `internal/topology/topology.go`**

```go
package topology

import "time"

const DefaultTTL = 600 * time.Millisecond

type NodeKind int

const (
	KindClient NodeKind = iota
	KindHub
	KindEngine
)

type Node struct {
	ID    string
	Label string
	Kind  NodeKind
}

type Edge struct {
	From string
	To   string
}

type Packet struct {
	TraceID string
	Hook    string
	From    string
	To      string
	Started time.Time
	TTL     time.Duration
	OK      bool
	Failed  bool
}

type Graph struct {
	Nodes   []Node
	Edges   []Edge
	Packets []Packet
}

func DefaultGraph() Graph {
	return Graph{
		Nodes: []Node{
			{ID: "clients", Label: "clientes", Kind: KindClient},
			{ID: "hub", Label: "jevalon", Kind: KindHub},
			{ID: "jev", Label: "jev", Kind: KindEngine},
			{ID: "laya", Label: "laya", Kind: KindEngine},
		},
		Edges: []Edge{
			{From: "clients", To: "hub"},
			{From: "hub", To: "jev"},
			{From: "hub", To: "laya"},
		},
	}
}

// Progress reports how far a packet is along its edge, derived from time.
func Progress(p Packet, now time.Time) float64 {
	if p.TTL <= 0 {
		return 1
	}
	f := float64(now.Sub(p.Started)) / float64(p.TTL)
	if f < 0 {
		return 0
	}
	if f > 1 {
		return 1
	}
	return f
}

type Placed struct {
	Node Node
	X    int
	Y    int
}

func rel(id string) (float64, float64) {
	switch id {
	case "clients":
		return 0.12, 0.5
	case "hub":
		return 0.5, 0.5
	case "jev":
		return 0.88, 0.30
	case "laya":
		return 0.88, 0.70
	}
	return 0.5, 0.5
}

func Layout(g Graph, w, h int) []Placed {
	out := make([]Placed, 0, len(g.Nodes))
	for _, n := range g.Nodes {
		rx, ry := rel(n.ID)
		x := int(rx * float64(w))
		y := int(ry * float64(h))
		if x >= w {
			x = w - 1
		}
		if y >= h {
			y = h - 1
		}
		out = append(out, Placed{Node: n, X: x, Y: y})
	}
	return out
}

func Position(placed []Placed, id string) (Placed, bool) {
	for _, p := range placed {
		if p.Node.ID == id {
			return p, true
		}
	}
	return Placed{}, false
}
```

- [ ] **Step 4: Implementar `internal/topology/reducer.go`**

```go
package topology

import (
	"encoding/json"
	"time"

	"github.com/jevalon/jevalon/internal/events"
)

func Reduce(g Graph, e events.Event, now time.Time) Graph {
	g = expire(g, now)

	switch e.Type {
	case events.EngineRequest:
		var p events.EngineRequestPayload
		if json.Unmarshal(e.Payload, &p) != nil || p.Engine == "" {
			return g
		}
		g.Packets = append(g.Packets,
			Packet{TraceID: e.TraceID, Hook: p.Hook, From: "clients", To: "hub", Started: now, TTL: DefaultTTL, OK: true},
			Packet{TraceID: e.TraceID, Hook: p.Hook, From: "hub", To: p.Engine, Started: now, TTL: DefaultTTL, OK: true},
		)
	case events.EngineResponse:
		var p events.EngineResponsePayload
		if json.Unmarshal(e.Payload, &p) != nil || p.Engine == "" {
			return g
		}
		if !p.OK {
			for i := range g.Packets {
				if g.Packets[i].TraceID == e.TraceID && g.Packets[i].Hook == p.Hook && g.Packets[i].To == p.Engine {
					g.Packets[i].Failed = true
				}
			}
		}
		g.Packets = append(g.Packets,
			Packet{TraceID: e.TraceID, Hook: p.Hook, From: p.Engine, To: "hub", Started: now, TTL: DefaultTTL, OK: p.OK, Failed: !p.OK},
			Packet{TraceID: e.TraceID, Hook: p.Hook, From: "hub", To: "clients", Started: now, TTL: DefaultTTL, OK: p.OK, Failed: !p.OK},
		)
	}
	return g
}

func expire(g Graph, now time.Time) Graph {
	kept := g.Packets[:0]
	for _, p := range g.Packets {
		if now.Sub(p.Started) <= p.TTL {
			kept = append(kept, p)
		}
	}
	g.Packets = kept
	return g
}
```

- [ ] **Step 5: Ejecutar para verlo pasar**

Run: `go test ./internal/topology/ -v`
Expected: PASS (6 tests).

- [ ] **Step 6: Commit**

```bash
git add internal/topology
git commit -m "Add the pure topology model and event reducer"
```

---

## Task 4: Añadir `ntcharts` y verificar que no degrada dependencias

**Files:**
- Modify: `go.mod`, `go.sum`

**Interfaces:**
- Produces: paquete disponible `github.com/NimbleMarkets/ntcharts/canvas`.

- [ ] **Step 1: Anotar las versiones actuales**

```bash
go list -m github.com/charmbracelet/bubbletea github.com/charmbracelet/bubbles github.com/charmbracelet/lipgloss
```

Expected (a preservar): `bubbletea v1.3.10`, `bubbles v1.0.0`, `lipgloss v1.1.0`.

- [ ] **Step 2: Añadir la dependencia**

```bash
go get github.com/NimbleMarkets/ntcharts@v0.5.1
go mod tidy
```

- [ ] **Step 3: Verificar que no se degradó nada**

```bash
go list -m github.com/charmbracelet/bubbletea github.com/charmbracelet/bubbles github.com/charmbracelet/lipgloss
```

Expected: **las mismas** versiones del Step 1. Si alguna bajó, anclarla:

```bash
go get github.com/charmbracelet/bubbletea@v1.3.10 github.com/charmbracelet/bubbles@v1.0.0 github.com/charmbracelet/lipgloss@v1.1.0
go mod tidy
```

- [ ] **Step 4: Compilar**

Run: `go build ./...`
Expected: OK.

- [ ] **Step 5: Commit**

```bash
git add go.mod go.sum
git commit -m "Add the ntcharts cell canvas for custom terminal drawing"
```

---

## Task 5: Widget `DrawTopology` (TUI)

**Files:**
- Create: `internal/tui/widget/topology.go`
- Create: `internal/tui/widget/topology_test.go`

**Interfaces:**
- Consumes: `topology.Graph`, `topology.Layout/Progress/Position`, `theme.Theme`, `ntcharts/canvas`.
- Produces: `widget.DrawTopology(th theme.Theme, g topology.Graph, w, h int) string`.

- [ ] **Step 1: Escribir el test que falla**

`internal/tui/widget/topology_test.go`:

```go
package widget

import (
	"strings"
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func TestDrawTopologyShowsChips(t *testing.T) {
	g := topology.DefaultGraph()
	out := DrawTopology(theme.Default(), g, 80, 20)
	for _, want := range []string{"clientes", "jevalon", "jev", "laya"} {
		if !strings.Contains(out, want) {
			t.Fatalf("missing chip %q in:\n%s", want, out)
		}
	}
}

func TestDrawTopologyDrawsPackets(t *testing.T) {
	g := topology.Reduce(topology.DefaultGraph(), events.NewEvent("t1", "p", 1, events.EngineRequest,
		events.EngineRequestPayload{Engine: "laya", Hook: "h"}), time.Now())
	out := DrawTopology(theme.Default(), g, 80, 20)
	if !strings.Contains(out, "●") {
		t.Fatalf("expected a packet rune in:\n%s", out)
	}
}

func TestDrawTopologyHandlesTinyArea(t *testing.T) {
	out := DrawTopology(theme.Default(), topology.DefaultGraph(), 5, 2)
	if out == "" {
		t.Fatal("tiny area should still render something")
	}
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/tui/widget/ -run TestDrawTopology`
Expected: FAIL — `undefined: DrawTopology`.

- [ ] **Step 3: Implementar `internal/tui/widget/topology.go`**

```go
package widget

import (
	"image"
	"time"

	"github.com/NimbleMarkets/ntcharts/canvas"
	"github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

// DrawTopology renders the graph chips, edges and packets into a cell canvas
// of w×h. It is presentation only: all positions and progress come from
// internal/topology.
func DrawTopology(th theme.Theme, g topology.Graph, w, h int) string {
	if w < 20 || h < 8 {
		return th.Footer.Render("(espacio insuficiente para la topología)")
	}
	c := canvas.New(w, h)

	placed := topology.Layout(g, w, h)

	for _, e := range g.Edges {
		from, ok1 := topology.Position(placed, e.From)
		to, ok2 := topology.Position(placed, e.To)
		if !ok1 || !ok2 {
			continue
		}
		drawEdge(&c, from.X, from.Y, to.X, to.Y)
	}

	for _, p := range placed {
		label := "[" + p.Node.Label + "]"
		style := th.Value
		if p.Node.Kind == topology.KindHub {
			style = th.OK
		}
		start := p.X - len(label)/2
		if start < 0 {
			start = 0
		}
		if start+len(label) > w {
			start = w - len(label)
		}
		c.SetString(image.Pt(start, p.Y), style.Render(label))
	}

	now := time.Now()
	for _, pk := range g.Packets {
		from, ok1 := topology.Position(placed, pk.From)
		to, ok2 := topology.Position(placed, pk.To)
		if !ok1 || !ok2 {
			continue
		}
		t := topology.Progress(pk, now)
		x := from.X + int(t*float64(to.X-from.X))
		y := from.Y + int(t*float64(to.Y-from.Y))
		if x < 0 || x >= w || y < 0 || y >= h {
			continue
		}
		style := th.OK
		if pk.Failed {
			style = th.Err
		}
		c.SetString(image.Pt(x, y), style.Render("●"))
	}

	return c.View()
}

// drawEdge draws a crude line between two cells (horizontal/vertical/diagonal).
func drawEdge(c *canvas.Model, x0, y0, x1, y1 int) {
	dx := x1 - x0
	dy := y1 - y0
	steps := dx
	if dy > steps {
		steps = dy
	}
	if steps < 0 {
		steps = -steps
	}
	if steps == 0 {
		return
	}
	for i := 1; i < steps; i++ {
		x := x0 + dx*i/steps
		y := y0 + dy*i/steps
		r := '─'
		if dy != 0 && dx == 0 {
			r = '│'
		}
		c.SetRune(image.Pt(x, y), r)
	}
}
```

> Nota: ajustar la firma de `drawEdge`/`SetString`/`SetRune` a lo que exponga `ntcharts/canvas` v0.5.1 (`canvas.Point` es `image.Point`; `SetString(Pt, string) bool`). Si `canvas.Model` no es direccionable como `*canvas.Model` desde `New`, usar el valor devuelto y pasar `*canvas.Model` donde haga falta.

- [ ] **Step 4: Ejecutar para verlo pasar**

Run: `go test ./internal/tui/widget/ -v`
Expected: PASS.

- [ ] **Step 5: Render de inspección**

Añadir temporalmente al test:

```go
func TestRenderTopologySample(t *testing.T) {
	g := topology.Reduce(topology.DefaultGraph(), events.NewEvent("t1", "p", 1, events.EngineRequest,
		events.EngineRequestPayload{Engine: "laya", Hook: "h"}), time.Now())
	t.Log("\n" + DrawTopology(theme.Default(), g, 80, 18))
}
```

Run: `go test ./internal/tui/widget/ -v -run TestRenderTopologySample`
Expected: se ve el grafo con chips `[clientes] [jevalon] [jev] [laya]`, líneas y `●`.

- [ ] **Step 6: Commit**

```bash
git add internal/tui/widget
git commit -m "Add the topology canvas widget"
```

---

## Task 6: Pantalla `screens/topology` y registro

**Files:**
- Create: `internal/tui/screens/topology/topology.go`
- Create: `internal/tui/screens/topology/topology_test.go`
- Modify: `internal/tui/screen/screen.go` (msgs compartidos)
- Modify: `internal/tui/app/app.go` (alias de los msgs)
- Modify: `cmd/jevalon/tui.go` (registrar la pantalla)

**Interfaces:**
- Consumes: `screen.Context`, `screen.Screen`, `app` msgs, `topology`, `widget`.
- Produces: `topology.New() *Screen` (implementa `screen.Screen`); msgs `screen.StoreChangedMsg`, `screen.TickMsg`, `screen.DaemonStatusMsg`.

- [ ] **Step 1: Mover los msgs a `screen` para evitar el ciclo de import**

En `internal/tui/screen/screen.go` añadir:

```go
type StoreChangedMsg struct{}
type TickMsg struct{}
type DaemonStatusMsg struct {
	Addr string
	Up   bool
}
```

En `internal/tui/app/app.go`, sustituir las definiciones por alias:

```go
type StoreChangedMsg = screen.StoreChangedMsg
type DaemonStatusMsg = screen.DaemonStatusMsg
type TickMsg = screen.TickMsg
```

(Sustituye los `type StoreChangedMsg struct{}` / `DaemonStatusMsg` / `TickMsg` previos; `ScreenChangedMsg` se queda en `app`.)

- [ ] **Step 2: Ejecutar la suite (debe seguir verde)**

Run: `go test ./...`
Expected: PASS — los alias mantienen `app.StoreChangedMsg` etc.

- [ ] **Step 3: Escribir el test de la pantalla que falla**

`internal/tui/screens/topology/topology_test.go`:

```go
package topology

import (
	"strings"
	"testing"

	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func newScreen(t *testing.T) (*Screen, *store.Store) {
	t.Helper()
	st := store.New(100)
	s := New()
	s.Init(app.NewContext(st, nil, theme.Default(), nil))
	return s, st
}

func TestScreenRendersTopology(t *testing.T) {
	s, _ := newScreen(t)
	if !strings.Contains(s.View(80, 20), "laya") {
		t.Fatal("topology not rendered")
	}
}

func TestScreenSpawnsPacketsFromStoreEvents(t *testing.T) {
	s, st := newScreen(t)
	em := events.NewEmitter(st, "t1", "pipeline")
	em.Emit(events.EngineRequest, events.EngineRequestPayload{Engine: "laya", Hook: "h"})

	next, cmd := s.Update(screen.StoreChangedMsg{})
	s = next.(*Screen)
	if len(s.Graph().Packets) == 0 {
		t.Fatal("no packets spawned from the store event")
	}
	if cmd == nil {
		t.Fatal("expected a tick command while packets are alive")
	}
}

func TestScreenStopsTickingWhenIdle(t *testing.T) {
	s, _ := newScreen(t)
	next, cmd := s.Update(screen.StoreChangedMsg{})
	s = next.(*Screen)
	if cmd != nil {
		t.Fatal("no packets alive means no tick")
	}
}

func TestScreenClearKeyDropsPackets(t *testing.T) {
	s, st := newScreen(t)
	em := events.NewEmitter(st, "t1", "pipeline")
	em.Emit(events.EngineRequest, events.EngineRequestPayload{Engine: "laya", Hook: "h"})
	next, _ := s.Update(screen.StoreChangedMsg{})
	s = next.(*Screen)

	next, _ = s.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("c")})
	s = next.(*Screen)
	if len(s.Graph().Packets) != 0 {
		t.Fatalf("packets not cleared: %d", len(s.Graph().Packets))
	}
}
```

- [ ] **Step 4: Ejecutar para verlo fallar**

Run: `go test ./internal/tui/screens/topology/ -v`
Expected: FAIL — `undefined: New`.

- [ ] **Step 5: Implementar `internal/tui/screens/topology/topology.go`**

```go
package topology

import (
	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/widget"
)

const frame = 33 * time.Millisecond // ~30 fps

type Screen struct {
	ctx      screen.Context
	graph    topology.Graph
	lastSeq  uint64
	clearKey key.Binding
	width    int
	height   int
}

func New() *Screen {
	return &Screen{
		graph:    topology.DefaultGraph(),
		clearKey: key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar paquetes")),
	}
}

func (s *Screen) ID() string    { return "topology" }
func (s *Screen) Title() string { return "Topología" }

func (s *Screen) Init(ctx screen.Context) tea.Cmd {
	s.ctx = ctx
	return nil
}

func (s *Screen) Keys() []key.Binding { return []key.Binding{s.clearKey} }

func (s *Screen) Graph() topology.Graph { return s.graph }

func (s *Screen) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		s.width, s.height = msg.Width, msg.Height
	case screen.StoreChangedMsg:
		s.ingest()
		return s, s.tick()
	case screen.TickMsg:
		return s, s.tick()
	case tea.KeyMsg:
		if key.Matches(msg, s.clearKey) {
			s.graph.Packets = nil
		}
	}
	return s, nil
}

// ingest reduces only the events newer than the last seen sequence.
func (s *Screen) ingest() {
	if s.ctx == nil || s.ctx.Store() == nil {
		return
	}
	now := time.Now()
	for _, e := range s.ctx.Store().Events() {
		if e.Seq <= s.lastSeq {
			continue
		}
		s.graph = topology.Reduce(s.graph, e, now)
		s.lastSeq = e.Seq
	}
}

func (s *Screen) tick() tea.Cmd {
	// Expire packets that have finished so an idle screen stops redrawing.
	now := time.Now()
	live := s.graph.Packets[:0]
	for _, p := range s.graph.Packets {
		if now.Sub(p.Started) <= p.TTL {
			live = append(live, p)
		}
	}
	s.graph.Packets = live
	if len(s.graph.Packets) == 0 {
		return nil
	}
	return tea.Tick(frame, func(time.Time) tea.Msg { return screen.TickMsg{} })
}

func (s *Screen) View(width, height int) string {
	return widget.Panel(s.th(), "Topología", widget.DrawTopology(s.th(), s.graph, width-4, height-3), width-2, height-2)
}

func (s *Screen) th() theme.Theme {
	if s.ctx != nil {
		return s.ctx.Theme()
	}
	return theme.Default()
}
```

Ajustes obligatorios al escribir el archivo: importar `"time"` y `"github.com/jevalon/jevalon/internal/tui/theme"`; el import del paquete `topology` core y el del propio paquete comparten nombre → aliasar el core: `topology "github.com/jevalon/jevalon/internal/topology"` (mismo nombre, mismo identificador; el paquete de la pantalla se llama `topology` igual, así que **aliasar el core** como `coretopology`).

> Ajuste por colisión de nombres: el paquete de la pantalla se llama `topology`; para usar el core, importarlo como `core "github.com/jevalon/jevalon/internal/topology"` y referenciar `core.DefaultGraph`, `core.Graph`, `core.Reduce`, `core.Packet`, `core.Progress`.

- [ ] **Step 6: Ejecutar para verlo pasar**

Run: `go test ./internal/tui/screens/topology/ -v`
Expected: PASS (4 tests).

- [ ] **Step 7: Registrar la pantalla**

En `cmd/jevalon/tui.go`:

```go
	"github.com/jevalon/jevalon/internal/tui/screens/topology"
	...
		Screens:    []screen.Screen{dashboard.New(), topology.New()},
```

- [ ] **Step 8: Suite y smoke**

Run: `go vet ./... && go test ./...`
Expected: PASS.

Run (sin TTY):
```bash
JEVALON_ADDR=127.0.0.1:18084 go run ./cmd/jevalon tui
```
Expected: sale con `jevalon tui needs an interactive terminal` (correcto sin TTY).

- [ ] **Step 9: Commit**

```bash
git add internal/tui cmd/jevalon
git commit -m "Add the animated topology screen to the terminal app"
```

---

## Self-Review

**1. Cobertura de la spec**

| Sección de la spec | Tarea |
|---|---|
| §4 eventos de motor | Task 1, Task 2 |
| §5 modelo/reducer/layout core | Task 3 |
| §6 widget de dibujo | Task 5 |
| §7 pantalla + tick condicional | Task 6 |
| §8 dependencias | Task 4 |
| §9 testing | cada task (TDD) |
| §10 desglose | orden 1→6 |
| §11 fuera de alcance | respetado (sin harmonica, sin ratón) |
| §12 criterios de éxito | fidelidad (T2/T3/T6), no tocar pantallas (T6 solo registra), reposo sin ticks (T6), core sin tea (T3) |

**2. Placeholder scan:** sin TBD; cada step de código trae el código.

**3. Type consistency:** `events.EngineRequest/EngineResponse` (T1) usados en T2/T3/T6; `EngineID` en hooks (T2) y fijado en daemon (T2); `topology.Graph/Packet/Reduce/Progress/Layout/Position` (T3) usados en T5/T6; `widget.DrawTopology` (T5) usado en T6; msgs `screen.StoreChangedMsg/TickMsg` (T6) aliasados en `app`.

**4. Review Focus:** fidelidad (T3 reducer + T6 ingest), import cycle (T6 Step 1 alias), frontera (T3 sin tea; comprobar imports), coste en reposo (T6 `tick()` devuelve nil sin paquetes), degradación de deps (T4 Step 3).

---

## Execution Handoff

Plan guardado en `docs/superpowers/plans/2026-05-11-topology-view.md`.

- **Subagent-driven** — subagente por tarea + revisor fresco.
- **Native** — lo implemento yo en esta sesión; revisor fresco al final.

**Recomendación: Native** (interfaces nuevas compartidas: eventos, hooks, topology, widget, pantalla). ¿Capta el plan lo que quieres y qué enfoque usamos?
