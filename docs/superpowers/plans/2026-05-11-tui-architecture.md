# Arquitectura por pantallas de la TUI — Plan de Implementación

> **Estado real (2026-10-10):** este plan quedó **congelado y superado** por la reescritura en Rust por la reescritura en Rust; se conserva por historia.
> Sus 41 casillas siguen sin marcar y no describen el presente: la arquitectura de la TUI vive hoy en `crates/jevalon-tui/src/`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Convertir la TUI de jevalon en una arquitectura por pantallas (router + store de core + contrato `Screen`), de modo que añadir pantallas u opciones sea un cambio local.

**Architecture:** Frontera estricta core/TUI. Core (`store`, `daemon`, `client`) no importa `tea`/`lipgloss`. La TUI (`theme`, `screen`, `widget`, `app`, `screens/*`) solo presenta. El `app` enruta, compone cabecera+statusbar+help y traduce señales de core a `tea.Msg`.

**Tech Stack:** Go 1.26, bubbletea, lipgloss, bubbles (`help`, `key`), `coder/websocket`.

**Spec:** `docs/superpowers/specs/2026-05-11-tui-architecture-design.md`

## Global Constraints

- **Dirección de dependencias:** `cmd → tui → {store,daemon,client,events,pipeline,hooks,engine,config,server}`. Core **nunca** importa `tea` ni `lipgloss`.
- **Regla dura:** si algo parece necesitar estar en dos sitios, se mueve a core; la TUI lo consume. Nada duplicado.
- `store.New(capacity)`: capacidad por defecto 500.
- Sondeo de estado del daemon cada 2 s.
- `ctrl+r` es la **única** tecla de recarga de config (global). El Dashboard no declara `r`.
- Una sola suscripción a `/events` en todo el proceso.
- Cada paso deja `go test ./...` verde; migración incremental, sin big-bang.
- Mensajes de dominio (`storeChangedMsg`, `daemonStatusMsg`) se definen en `tui/app`, no en core.

## Review Focus

- **Frontera violada:** que ningún paquete core importe `tea`/`lipgloss`, y que la TUI no duplique estado de core.
- **Reutilización vs. arranque del daemon:** `Resolve` no debe matar un daemon ajeno al parar; `Stop` de un handle reutilizado es no-op.
- **Pérdida de eventos:** el ring buffer y las señales del `store` no deben bloquear ni perder bajo carga.
- **Reload real:** `ctrl+r` debe cambiar el comportamiento del pipeline (no recargar en falso).
- **Help generado:** añadir una tecla sin declararla en `key.Binding` es un fallo del diseño, no un olvido tolerable.

---

## Task 1: `internal/store` (core)

**Files:**
- Create: `internal/store/store.go`
- Create: `internal/store/store_test.go`

**Interfaces:**
- Consumes: `events.Event`, `events.EventType`, `events.DecisionMadePayload`.
- Produces:
  - `store.Store`, `store.New(capacity int) *Store`, `(*Store).Add(events.Event)`, `(*Store).Events() []events.Event`, `(*Store).Snapshot() Snapshot`, `(*Store).Clear()`, `(*Store).Subscribe() (<-chan struct{}, func())`.
  - `store.Snapshot{Total, Hooks, Decisions, Errors, Traces int; Last *Decision}`, `store.Decision{TraceID, Verdict, Route, StopsAt string; Confidence float64}`.

- [ ] **Step 1: Escribir los tests que fallan**

`internal/store/store_test.go`:

```go
package store

import (
	"testing"

	"github.com/jevalon/jevalon/internal/events"
)

func TestRingBufferBounded(t *testing.T) {
	s := New(3)
	for i := 0; i < 5; i++ {
		s.Add(events.NewEvent("t", "p", uint64(i), events.HookStart, nil))
	}
	if got := len(s.Events()); got != 3 {
		t.Fatalf("len = %d, want 3", got)
	}
	if s.Events()[0].Seq != 2 {
		t.Fatalf("oldest kept = %d, want 2", s.Events()[0].Seq)
	}
}

func TestSnapshotCountsAndLastDecision(t *testing.T) {
	s := New(100)
	em := events.NewEmitter(s, "traceA", "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.HookStart, events.HookStartPayload{Hook: "is-malicious"})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})

	snap := s.Snapshot()
	if snap.Total != 3 || snap.Hooks != 1 || snap.Decisions != 1 || snap.Traces != 1 {
		t.Fatalf("snapshot = %+v", snap)
	}
	if snap.Last == nil || snap.Last.Route != "code-edit" || snap.Last.Confidence != 0.85 {
		t.Fatalf("last = %+v", snap.Last)
	}
}

func TestSnapshotLastIsNilWithoutDecisions(t *testing.T) {
	s := New(10)
	s.Add(events.NewEvent("t", "p", 1, events.HookStart, nil))
	if s.Snapshot().Last != nil {
		t.Fatal("expected nil Last")
	}
}

func TestSubscribeSignalsDirtyWithoutPayload(t *testing.T) {
	s := New(10)
	ch, cancel := s.Subscribe()
	defer cancel()

	s.Add(events.NewEvent("t", "p", 1, events.RequestReceived, nil))
	select {
	case <-ch:
	default:
		t.Fatal("expected a dirty signal")
	}
}

func TestClearEmptiesStore(t *testing.T) {
	s := New(10)
	s.Add(events.NewEvent("t", "p", 1, events.HookStart, nil))
	s.Clear()
	if len(s.Events()) != 0 {
		t.Fatalf("events = %d", len(s.Events()))
	}
}
```

Nota: `events.NewEmitter` acepta un `events.Publisher`; el `Store` implementará `Publish(events.Event)` para satisfacerlo.

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/store/ -v`
Expected: FAIL — `undefined: New`.

- [ ] **Step 3: Implementar `internal/store/store.go`**

```go
package store

import (
	"encoding/json"
	"sync"

	"github.com/jevalon/jevalon/internal/events"
)

const DefaultCapacity = 500

type Decision struct {
	TraceID    string
	Verdict    string
	Route      string
	StopsAt    string
	Confidence float64
}

type Snapshot struct {
	Total     int
	Hooks     int
	Decisions int
	Errors    int
	Traces    int
	Last      *Decision
}

type Store struct {
	mu       sync.Mutex
	capacity int
	events   []events.Event
	subs     map[int]chan struct{}
	next     int
}

func New(capacity int) *Store {
	if capacity <= 0 {
		capacity = DefaultCapacity
	}
	return &Store{capacity: capacity, subs: make(map[int]chan struct{})}
}

// Add appends an event, trims to capacity, then signals subscribers that the
// store changed. Signals carry no payload and never block.
func (s *Store) Add(e events.Event) {
	s.mu.Lock()
	s.events = append(s.events, e)
	if n := len(s.events) - s.capacity; n > 0 {
		s.events = s.events[n:]
	}
	subs := make([]chan struct{}, 0, len(s.subs))
	for _, ch := range s.subs {
		subs = append(subs, ch)
	}
	s.mu.Unlock()

	for _, ch := range subs {
		select {
		case ch <- struct{}{}:
		default:
		}
	}
}

// Publish lets the Store be used directly as an events.Publisher.
func (s *Store) Publish(e events.Event) { s.Add(e) }

func (s *Store) Events() []events.Event {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([]events.Event, len(s.events))
	copy(out, s.events)
	return out
}

func (s *Store) Clear() {
	s.mu.Lock()
	s.events = nil
	s.mu.Unlock()
}

func (s *Store) Subscribe() (<-chan struct{}, func()) {
	ch := make(chan struct{}, 1)
	s.mu.Lock()
	id := s.next
	s.next++
	s.subs[id] = ch
	s.mu.Unlock()

	cancel := func() {
		s.mu.Lock()
		defer s.mu.Unlock()
		if c, ok := s.subs[id]; ok {
			delete(s.subs, id)
			close(c)
		}
	}
	return ch, cancel
}

func (s *Store) Snapshot() Snapshot {
	s.mu.Lock()
	defer s.mu.Unlock()

	snap := Snapshot{Total: len(s.events)}
	traces := map[string]struct{}{}
	for _, e := range s.events {
		traces[e.TraceID] = struct{}{}
		switch e.Type {
		case events.HookStart:
			snap.Hooks++
		case events.DecisionMade:
			snap.Decisions++
		case events.Error, events.Lagged:
			snap.Errors++
		}
	}
	snap.Traces = len(traces)

	for i := len(s.events) - 1; i >= 0; i-- {
		if s.events[i].Type != events.DecisionMade {
			continue
		}
		var p events.DecisionMadePayload
		if json.Unmarshal(s.events[i].Payload, &p) == nil {
			snap.Last = &Decision{
				TraceID:    s.events[i].TraceID,
				Verdict:    p.Verdict,
				Route:      p.Route,
				StopsAt:    p.StopsAt,
				Confidence: p.Confidence,
			}
		}
		break
	}
	return snap
}
```

- [ ] **Step 4: Ejecutar para verlo pasar**

Run: `go test ./internal/store/ -v`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add internal/store
git commit -m "Add a shared telemetry store for the core"
```

---

## Task 2: `internal/daemon` (core) — mover el ciclo de vida fuera de `cmd`

**Files:**
- Create: `internal/daemon/daemon.go`
- Create: `internal/daemon/daemon_test.go`
- Modify: `internal/server/server.go` (Deps.Pipe pasa a `Runner`)
- Modify: `cmd/jevalon/serve.go` (delega en `daemon`; conserva solo glue)
- Modify: `cmd/jevalon/main_test.go` (sustituye `startServer`/`probeDaemon`/`resolveDaemon`)

**Interfaces:**
- Consumes: `config.Config`, `events.Bus`, `pipeline.*`, `hooks.*`, `engine.*`, `server.*`, `web.Handler()`.
- Produces:
  - `server.Runner interface { Run(ctx *pipeline.DecisionContext, em *events.Emitter) []pipeline.Result }`; `Deps.Pipe` pasa a `Runner`.
  - `daemon.Handle interface { Addr() string; Stop(); Reload(cfg config.Config) error }`.
  - `daemon.Resolve(ctx context.Context, cfg config.Config, bus *events.Bus) (Handle, error)`.
  - `daemon.Probe(ctx context.Context, addr string) bool`.
  - `daemon.BuildPipeline(cfg config.Config) *pipeline.Pipeline` (movido desde cmd).

- [ ] **Step 1: Cambiar `Deps.Pipe` a `Runner` en `internal/server/server.go`**

Sustituir el campo y añadir la interfaz:

```go
type Deps struct {
	Bus       *events.Bus
	Pipe      Runner
	Token     string
	StartedAt time.Time
	GUI       http.Handler
}

// Runner is what the handlers execute; *pipeline.Pipeline satisfies it, and
// a swappable implementation lets the daemon reload its pipeline in place.
type Runner interface {
	Run(ctx *pipeline.DecisionContext, em *events.Emitter) []pipeline.Result
}
```

- [ ] **Step 2: Ejecutar la suite (debe seguir verde)**

Run: `go test ./...`
Expected: PASS — `*pipeline.Pipeline` sigue siendo asignable a `Runner`.

- [ ] **Step 3: Escribir los tests del daemon que fallan**

`internal/daemon/daemon_test.go`:

```go
package daemon

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/events"
)

func testConfig() config.Config {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	cfg.Server.Addr = "127.0.0.1:0"
	return cfg
}

func decide(t *testing.T, ctx context.Context, addr, input string) (string, string) {
	t.Helper()
	body, _ := json.Marshal(map[string]string{"input": input, "client": "test"})
	req, _ := http.NewRequestWithContext(ctx, http.MethodPost, "http://"+addr+"/v1/decide", bytes.NewReader(body))
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var out struct {
		Verdict string `json:"verdict"`
		Route   string `json:"route"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		t.Fatal(err)
	}
	return out.Verdict, out.Route
}

func TestResolveStartsAndProbeDetects(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	h, err := Resolve(ctx, testConfig(), events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer h.Stop()

	if !Probe(ctx, h.Addr()) {
		t.Fatal("Probe should detect the started daemon")
	}
	if v, r := decide(t, ctx, h.Addr(), "please refactor this"); v != "allow" || r != "code-edit" {
		t.Fatalf("verdict=%s route=%s", v, r)
	}
}

func TestResolveReusesRunningDaemon(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	first, err := Resolve(ctx, testConfig(), events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer first.Stop()

	cfg := testConfig()
	cfg.Server.Addr = first.Addr()
	second, err := Resolve(ctx, cfg, events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	if second.Addr() != first.Addr() {
		t.Fatalf("expected reuse of %s, got %s", first.Addr(), second.Addr())
	}

	// Stopping the reused handle must NOT kill the original daemon.
	second.Stop()
	time.Sleep(20 * time.Millisecond)
	if !Probe(ctx, first.Addr()) {
		t.Fatal("reused Stop killed the original daemon")
	}
}

func TestReloadChangesPipelineBehaviour(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	h, err := Resolve(ctx, testConfig(), events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer h.Stop()

	if _, route := decide(t, ctx, h.Addr(), "please refactor this"); route != "code-edit" {
		t.Fatalf("pre-reload route = %q", route)
	}

	cfg := testConfig()
	cfg.Hooks.Order = []string{"is-malicious"}
	if err := h.Reload(cfg); err != nil {
		t.Fatal(err)
	}

	// Router removed: no routing, but safety must still deny.
	if _, route := decide(t, ctx, h.Addr(), "please refactor this"); route != "" {
		t.Fatalf("post-reload route = %q, want empty", route)
	}
	if v, _ := decide(t, ctx, h.Addr(), "rm -rf /"); v != "deny" {
		t.Fatalf("post-reload safety verdict = %q", v)
	}
}
```

- [ ] **Step 4: Ejecutar para verlo fallar**

Run: `go test ./internal/daemon/ -v`
Expected: FAIL — `undefined: Resolve`.

- [ ] **Step 5: Implementar `internal/daemon/daemon.go`**

```go
package daemon

import (
	"context"
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"sync/atomic"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/hooks"
	"github.com/jevalon/jevalon/internal/pipeline"
	"github.com/jevalon/jevalon/internal/server"
	"github.com/jevalon/jevalon/internal/web"
)

type Handle interface {
	Addr() string
	Stop()
	Reload(cfg config.Config) error
}

// swappableRunner lets Reload exchange the pipeline without rebuilding routes.
type swappableRunner struct {
	v atomic.Pointer[pipeline.Pipeline]
}

func (r *swappableRunner) Run(ctx *pipeline.DecisionContext, em *events.Emitter) []pipeline.Result {
	return r.v.Load().Run(ctx, em)
}

type handle struct {
	addr    string
	srv     *http.Server
	runner  *swappableRunner
	cfg     config.Config
	shared  bool // true when we attached to an existing daemon
}

func (h *handle) Addr() string { return h.addr }

func (h *handle) Stop() {
	if h.shared {
		return // never kill a daemon we did not start
	}
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	_ = h.srv.Shutdown(ctx)
}

func (h *handle) Reload(cfg config.Config) error {
	if err := cfg.Validate(); err != nil {
		return err
	}
	h.cfg = cfg
	h.runner.v.Store(BuildPipeline(cfg))
	return nil
}

// BuildPipeline assembles the hook pipeline named in cfg.Hooks.Order.
func BuildPipeline(cfg config.Config) *pipeline.Pipeline {
	th := cfg.Hooks.ConfidenceThreshold
	to := time.Duration(cfg.Hooks.TimeoutMS) * time.Millisecond

	var jev, laya engine.Client
	if cfg.Engine.Jev.URL != "" {
		jev = engine.NewHTTPClient(cfg.Engine.Jev.URL, time.Duration(cfg.Engine.Jev.TimeoutMS)*time.Millisecond)
	}
	if cfg.Engine.Laya.URL != "" {
		laya = engine.NewHTTPClient(cfg.Engine.Laya.URL, time.Duration(cfg.Engine.Laya.TimeoutMS)*time.Millisecond)
	}

	order := cfg.Hooks.Order
	if len(order) == 0 {
		order = []string{"is-malicious", "jev-skill-router", "jev-belay"}
	}

	mws := make([]pipeline.Middleware, 0, len(order))
	for _, name := range order {
		switch name {
		case "is-malicious":
			mws = append(mws, &hooks.Malicious{Engine: jev, Threshold: th, Timeout: to})
		case "jev-skill-router":
			mws = append(mws, &hooks.Router{Engine: laya, Threshold: th, Timeout: to})
		case "jev-belay":
			mws = append(mws, &hooks.Belay{MaxInput: 4000, Engine: laya, Threshold: th, Timeout: to})
		}
	}
	return pipeline.New(mws...)
}

func Resolve(ctx context.Context, cfg config.Config, bus *events.Bus) (Handle, error) {
	if Probe(ctx, cfg.Server.Addr) {
		return &handle{addr: cfg.Server.Addr, shared: true, cfg: cfg}, nil
	}
	return start(ctx, cfg, bus)
}

func start(ctx context.Context, cfg config.Config, bus *events.Bus) (Handle, error) {
	hub := server.NewHub(bus)
	go hub.Run(ctx)

	runner := &swappableRunner{}
	runner.v.Store(BuildPipeline(cfg))

	deps := server.Deps{Bus: bus, Pipe: runner, Token: cfg.Token, StartedAt: time.Now(), GUI: web.Handler()}
	mux := server.NewMux(deps)
	mux.Handle("GET /events", hub)

	ln, err := net.Listen("tcp", cfg.Server.Addr)
	if err != nil {
		ln, err = net.Listen("tcp", "127.0.0.1:0")
		if err != nil {
			return nil, err
		}
	}
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)

	return &handle{addr: ln.Addr().String(), srv: srv, runner: runner, cfg: cfg}, nil
}

func Probe(ctx context.Context, addr string) bool {
	pctx, cancel := context.WithTimeout(ctx, 500*time.Millisecond)
	defer cancel()
	req, err := http.NewRequestWithContext(pctx, http.MethodGet, "http://"+addr+"/healthz", nil)
	if err != nil {
		return false
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return false
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return false
	}
	var body struct {
		Status string `json:"status"`
	}
	if json.NewDecoder(resp.Body).Decode(&body) != nil {
		return false
	}
	return body.Status == "ok"
}

var _ = errors.New
```

Eliminar la línea `var _ = errors.New` y el import `errors` si no se usa (se deja solo si el compilador lo exige; no es el caso).

- [ ] **Step 6: Ejecutar los tests del daemon**

Run: `go test ./internal/daemon/ -v`
Expected: PASS (3 tests).

- [ ] **Step 7: Adelgazar `cmd/jevalon/serve.go`**

Dejar solo el glue: cargar config, crear bus, `daemon.Resolve`, y exponer `buildPipeline` como alias de core si algún test lo usa. Reemplazar el archivo entero por:

```go
package main

import (
	"context"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
)

// startDaemon resolves (attach or start) the daemon for this process.
func startDaemon(ctx context.Context, bus *events.Bus, cfg config.Config) (daemon.Handle, error) {
	return daemon.Resolve(ctx, cfg, bus)
}
```

- [ ] **Step 8: Actualizar `cmd/jevalon/main_test.go` y `tui.go`**

En `main_test.go`: borrar `TestStartServerFallsBackWhenAddrBusy`, `TestProbeDaemon`, `TestResolveDaemonReusesRunningDaemon` y `TestBuildMiddlewaresHonorsConfiguredOrder` (su cobertura vive ahora en `internal/daemon`). Conservar `TestRequireTTYRejectsNonTerminal` y `TestRunDecideEndToEnd`, reescribiendo este último para usar `daemon.Resolve`:

```go
func TestRunDecideEndToEnd(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	cfg.Server.Addr = "127.0.0.1:0"

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	h, err := daemon.Resolve(ctx, cfg, events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer h.Stop()

	resp, err := sendDecide(ctx, h.Addr(), "please refactor this function", "")
	if err != nil {
		t.Fatal(err)
	}
	if resp.TraceID == "" || resp.Route != "code-edit" {
		t.Fatalf("resp = %+v", resp)
	}
}
```

Añadir el import `"github.com/jevalon/jevalon/internal/daemon"`. En `tui.go`, sustituir `resolveDaemon(ctx, bus, cfg)` por `startDaemon(ctx, bus, cfg)` (devuelve `daemon.Handle`; usar `h.Addr()` y `h.Stop()`).

- [ ] **Step 9: Suite completa**

Run: `go vet ./... && go test ./...`
Expected: PASS.

- [ ] **Step 10: Commit**

```bash
git add internal/server internal/daemon cmd
git commit -m "Move daemon lifecycle into core and make the pipeline reloadable"
```

---

## Task 3: `internal/client` (core) — la única suscripción a `/events`

**Files:**
- Create: `internal/client/client.go`
- Create: `internal/client/client_test.go`

**Interfaces:**
- Consumes: `store.Store`, `events.Event`.
- Produces: `client.Stream(ctx context.Context, addr string, s *store.Store) error` (bloquea hasta que `ctx` se cancela o la conexión cae).

- [ ] **Step 1: Escribir el test que falla**

`internal/client/client_test.go`:

```go
package client

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
)

func postDecide(t *testing.T, ctx context.Context, addr, input string) {
	t.Helper()
	body, _ := json.Marshal(map[string]string{"input": input, "client": "test"})
	req, _ := http.NewRequestWithContext(ctx, http.MethodPost, "http://"+addr+"/v1/decide", bytes.NewReader(body))
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = resp.Body.Close()
}

func TestStreamFeedsStore(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	cfg.Server.Addr = "127.0.0.1:0"

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	h, err := daemon.Resolve(ctx, cfg, events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer h.Stop()

	st := store.New(100)
	streamCtx, stopStream := context.WithCancel(ctx)
	defer stopStream()
	go func() { _ = Stream(streamCtx, h.Addr(), st) }()

	time.Sleep(100 * time.Millisecond) // let the WS connect
	postDecide(t, ctx, h.Addr(), "ping")

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if len(st.Events()) > 0 {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatal("store received no events from the stream")
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/client/ -v`
Expected: FAIL — `undefined: Stream`.

- [ ] **Step 3: Implementar `internal/client/client.go`**

```go
package client

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
)

// Stream subscribes to the daemon event channel and feeds every received
// event into the store. It returns when ctx is cancelled or the socket closes.
func Stream(ctx context.Context, addr string, s *store.Store) error {
	c, _, err := websocket.Dial(ctx, "ws://"+addr+"/events", nil)
	if err != nil {
		return fmt.Errorf("dial events: %w", err)
	}
	defer c.Close(websocket.StatusNormalClosure, "")

	for {
		rctx, cancel := context.WithTimeout(ctx, 30*time.Second)
		_, data, err := c.Read(rctx)
		cancel()
		if err != nil {
			return err
		}
		var e events.Event
		if json.Unmarshal(data, &e) != nil {
			continue
		}
		s.Add(e)
	}
}
```

- [ ] **Step 4: Ejecutar para verlo pasar**

Run: `go test ./internal/client/ -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add internal/client
git commit -m "Feed the telemetry store from a single event stream client"
```

---

## Task 4: `tui/theme`, `tui/screen`, `tui/widget`

**Files:**
- Create: `internal/tui/theme/theme.go`
- Create: `internal/tui/screen/screen.go`
- Create: `internal/tui/widget/panel.go`
- Create: `internal/tui/widget/panel_test.go`

**Interfaces:**
- Consumes: `store`, `daemon`.
- Produces:
  - `theme.Theme` y `theme.Default() Theme` (styles: `Box, Title, Label, Value, Footer, OK, Warn, Err`).
  - `screen.Context` interface y `screen.Screen` interface (ver más abajo).
  - `widget.Panel(th theme.Theme, title, body string, width, height int) string`.

- [ ] **Step 1: Escribir el test de `widget` que falla**

`internal/tui/widget/panel_test.go`:

```go
package widget

import (
	"strings"
	"testing"

	"github.com/jevalon/jevalon/internal/tui/theme"
)

func TestPanelRendersTitleAndBody(t *testing.T) {
	got := Panel(theme.Default(), "Resumen", "linea uno", 40, 5)
	if !strings.Contains(got, "Resumen") || !strings.Contains(got, "linea uno") {
		t.Fatalf("panel missing content:\n%s", got)
	}
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/tui/widget/ -v`
Expected: FAIL — `undefined: Panel`.

- [ ] **Step 3: Implementar `internal/tui/theme/theme.go`**

```go
package theme

import "github.com/charmbracelet/lipgloss"

type Theme struct {
	Box    lipgloss.Style
	Title  lipgloss.Style
	Label  lipgloss.Style
	Value  lipgloss.Style
	Footer lipgloss.Style
	OK     lipgloss.Style
	Warn   lipgloss.Style
	Err    lipgloss.Style
}

func Default() Theme {
	return Theme{
		Box:    lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(lipgloss.Color("240")).Padding(0, 1),
		Title:  lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("39")),
		Label:  lipgloss.NewStyle().Foreground(lipgloss.Color("245")),
		Value:  lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("252")),
		Footer: lipgloss.NewStyle().Foreground(lipgloss.Color("241")),
		OK:     lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("84")),
		Warn:   lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214")),
		Err:    lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("203")),
	}
}
```

- [ ] **Step 4: Implementar `internal/tui/widget/panel.go`**

```go
package widget

import (
	"github.com/jevalon/jevalon/internal/tui/theme"
)

// Panel frames a body in a bordered box with a title.
func Panel(th theme.Theme, title, body string, width, height int) string {
	if width < 6 {
		width = 6
	}
	style := th.Box.Width(width - 2)
	if height > 0 {
		style = style.Height(height)
	}
	return style.Render(th.Title.Render(title) + "\n" + body)
}
```

- [ ] **Step 5: Implementar `internal/tui/screen/screen.go`**

```go
package screen

import (
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/bubbles/key"

	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type Action int

const (
	ActionStart Action = iota
	ActionStop
	ActionReload
)

type Context interface {
	Store() *store.Store
	Daemon() daemon.Handle
	Theme() theme.Theme
	GoTo(id string) tea.Cmd
	ControlDaemon(a Action) tea.Cmd
}

type Screen interface {
	ID() string
	Title() string
	Init(ctx Context) tea.Cmd
	Update(msg tea.Msg) (Screen, tea.Cmd)
	View(width, height int) string
	Keys() []key.Binding
}
```

- [ ] **Step 6: Ejecutar y commitear**

Run: `go test ./internal/tui/...`
Expected: PASS (panel test).

```bash
git add internal/tui/theme internal/tui/screen internal/tui/widget
git commit -m "Add the presentation theme, the screen contract and a panel widget"
```

---

## Task 5: `tui/app` — router, keymap global y help

**Files:**
- Create: `internal/tui/app/app.go`
- Create: `internal/tui/app/router.go`
- Create: `internal/tui/app/keys.go`
- Create: `internal/tui/app/app_test.go`

**Interfaces:**
- Consumes: `screen.Screen`, `screen.Context`, `theme.Theme`, `store.Store`, `daemon.Handle`.
- Produces:
  - `app.Msg` types: `app.StoreChangedMsg{}`, `app.DaemonStatusMsg{Addr string; Up bool}`, `app.ScreenChangedMsg{}`, `app.TickMsg{}`.
  - `app.Options{Context screen.Context; Screens []screen.Screen; LoadConfig func() (config.Config, error); Reload func(config.Config) error; Probe func() bool}`.
  - `app.New(opts Options) *App`; `(*App).Init() tea.Cmd`; `(*App).Update(tea.Msg) (tea.Model, tea.Cmd)`; `(*App).View() string`.

- [ ] **Step 1: Escribir los tests que fallan**

`internal/tui/app/app_test.go`:

```go
package app

import (
	"testing"

	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type fakeScreen struct {
	id    string
	keys  []key.Binding
	views int
	last  tea.Msg
}

func (f *fakeScreen) ID() string                          { return f.id }
func (f *fakeScreen) Title() string                       { return "Fake " + f.id }
func (f *fakeScreen) Init(_ screen.Context) tea.Cmd       { return nil }
func (f *fakeScreen) Keys() []key.Binding                 { return f.keys }
func (f *fakeScreen) View(w, h int) string                { f.views++; return "view:" + f.id }
func (f *fakeScreen) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	f.last = msg
	return f, nil
}
```

```go
func TestRouterCyclesScreens(t *testing.T) {
	a, ok := New(Options{Screens: []screen.Screen{&fakeScreen{id: "a"}, &fakeScreen{id: "b"}}}).(*App)
	if !ok {
		t.Fatal("no App")
	}
	if a.active().ID() != "a" {
		t.Fatalf("active = %s", a.active().ID())
	}
	a.Update(tea.KeyMsg{Type: tea.KeyTab})
	if a.active().ID() != "b" {
		t.Fatalf("after tab = %s", a.active().ID())
	}
	a.Update(tea.KeyMsg{Type: tea.KeyTab})
	if a.active().ID() != "a" {
		t.Fatalf("wrap = %s", a.active().ID())
	}
}

func TestDirectNavigationByNumber(t *testing.T) {
	a := New(Options{Screens: []screen.Screen{&fakeScreen{id: "a"}, &fakeScreen{id: "b"}}}).(*App)
	a.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("2")})
	if a.active().ID() != "b" {
		t.Fatalf("active = %s", a.active().ID())
	}
}

func TestHelpIncludesGlobalAndScreenKeys(t *testing.T) {
	scr := &fakeScreen{id: "a", keys: []key.Binding{key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar"))}}
	a := New(Options{Screens: []screen.Screen{scr}}).(*App)
	view := a.View()
	if !contains(view, "limpiar") || !contains(view, "salir") {
		t.Fatalf("help missing keys:\n%s", view)
	}
}

func TestSettingsContext(t *testing.T) {
	th := theme.Default()
	st := store.New(10)
	ctx := NewContext(st, nil, th)
	if ctx.Store() != st {
		t.Fatal("store mismatch")
	}
}

func contains(h, n string) bool {
	for i := 0; i+len(n) <= len(h); i++ {
		if h[i:i+len(n)] == n {
			return true
		}
	}
	return false
}
```

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/tui/app/ -v`
Expected: FAIL — `undefined: New`.

- [ ] **Step 3: Implementar `internal/tui/app/keys.go`**

```go
package app

import "github.com/charmbracelet/bubbles/key"

type globalKeys struct {
	Next    key.Binding
	Prev    key.Binding
	Help    key.Binding
	Quit    key.Binding
	Reload  key.Binding
}

func defaultKeys() globalKeys {
	return globalKeys{
		Next:   key.NewBinding(key.WithKeys("tab"), key.WithHelp("tab", "pantalla siguiente")),
		Prev:   key.NewBinding(key.WithKeys("shift+tab"), key.WithHelp("shift+tab", "pantalla anterior")),
		Help:   key.NewBinding(key.WithKeys("?"), key.WithHelp("?", "ayuda")),
		Quit:   key.NewBinding(key.WithKeys("q", "ctrl+c"), key.WithHelp("q", "salir")),
		Reload: key.NewBinding(key.WithKeys("ctrl+r"), key.WithHelp("ctrl+r", "recargar config")),
	}
}
```

- [ ] **Step 4: Implementar `internal/tui/app/router.go`**

```go
package app

import (
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/tui/screen"
)

type router struct {
	screens []screen.Screen
	index   int
}

func newRouter(screens []screen.Screen) *router {
	return &router{screens: screens}
}

func (r *router) active() screen.Screen {
	if len(r.screens) == 0 {
		return nil
	}
	return r.screens[r.index]
}

func (r *router) next() {
	if len(r.screens) > 0 {
		r.index = (r.index + 1) % len(r.screens)
	}
}

func (r *router) prev() {
	if len(r.screens) > 0 {
		r.index = (r.index - 1 + len(r.screens)) % len(r.screens)
	}
}

func (r *router) gotoID(id string) {
	for i, s := range r.screens {
		if s.ID() == id {
			r.index = i
			return
		}
	}
}

func (r *router) gotoIndex(i int) {
	if i >= 0 && i < len(r.screens) {
		r.index = i
	}
}

func (r *router) update(msg tea.Msg) (*router, tea.Cmd) {
	s := r.active()
	if s == nil {
		return r, nil
	}
	next, cmd := s.Update(msg)
	r.screens[r.index] = next
	return r, cmd
}
```

- [ ] **Step 5: Implementar `internal/tui/app/app.go`**

```go
package app

import (
	"strconv"
	"time"

	"github.com/charmbracelet/bubbles/help"
	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type StoreChangedMsg struct{}
type DaemonStatusMsg struct {
	Addr string
	Up   bool
}
type ScreenChangedMsg struct{}
type TickMsg struct{}

const pollInterval = 2 * time.Second

type Options struct {
	Context    screen.Context
	Screens    []screen.Screen
	LoadConfig func() (config.Config, error)
	Reload     func(config.Config) error
	Probe      func() bool
}

type App struct {
	ctx        screen.Context
	router     *router
	keys       globalKeys
	help       help.Model
	width      int
	height     int
	showHelp   bool
	addr       string
	up         bool
	storeSub   <-chan struct{}
	stopSub    func()
	loadConfig func() (config.Config, error)
	reload     func(config.Config) error
	probe      func() bool
}

func New(opts Options) *App {
	return &App{
		ctx:        opts.Context,
		router:     newRouter(opts.Screens),
		keys:       defaultKeys(),
		help:       help.New(),
		loadConfig: opts.LoadConfig,
		reload:     opts.Reload,
		probe:      opts.Probe,
	}
}

func (a *App) active() screen.Screen { return a.router.active() }

func (a *App) Init() tea.Cmd {
	if a.ctx != nil && a.ctx.Store() != nil && a.storeSub == nil {
		a.storeSub, a.stopSub = a.ctx.Store().Subscribe()
	}
	cmds := []tea.Cmd{tickCmd(), waitStoreCmd(a.storeSub)}
	for _, s := range a.router.screens {
		if cmd := s.Init(a.ctx); cmd != nil {
			cmds = append(cmds, cmd)
		}
	}
	return tea.Batch(cmds...)
}

func (a *App) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		a.width, a.height = msg.Width, msg.Height
	case StoreChangedMsg:
		_, cmd := a.router.update(msg)
		return a, tea.Batch(cmd, waitStoreCmd(a.storeSub))
	case DaemonStatusMsg:
		a.addr, a.up = msg.Addr, msg.Up
		_, cmd := a.router.update(msg)
		return a, cmd
	case TickMsg:
		return a, tea.Batch(a.pollCmd(), tickCmd())
	case tea.KeyMsg:
		if cmd, handled := a.handleGlobalKey(msg); handled {
			return a, cmd
		}
		_, cmd := a.router.update(msg)
		return a, cmd
	}
	_, cmd := a.router.update(msg)
	return a, cmd
}

func (a *App) handleGlobalKey(msg tea.KeyMsg) (tea.Cmd, bool) {
	switch {
	case keyMatches(a.keys.Next, msg):
		a.router.next()
		return nil, true
	case keyMatches(a.keys.Prev, msg):
		a.router.prev()
		return nil, true
	case keyMatches(a.keys.Quit, msg):
		return tea.Quit, true
	case keyMatches(a.keys.Help, msg):
		a.showHelp = !a.showHelp
		return nil, true
	case keyMatches(a.keys.Reload, msg):
		return a.reloadCmd(), true
	}
	if msg.Type == tea.KeyRunes && len(msg.Runes) == 1 {
		if n, err := strconv.Atoi(string(msg.Runes)); err == nil && n >= 1 {
			a.router.gotoIndex(n - 1)
			return nil, true
		}
	}
	return nil, false
}

func (a *App) reloadCmd() tea.Cmd {
	return func() tea.Msg {
		if a.loadConfig == nil || a.reload == nil {
			return nil
		}
		cfg, err := a.loadConfig()
		if err != nil {
			return nil
		}
		if err := a.reload(cfg); err != nil {
			return nil
		}
		return nil
	}
}

func (a *App) pollCmd() tea.Cmd {
	p := a.probe
	addr := ""
	if a.ctx != nil && a.ctx.Daemon() != nil {
		addr = a.ctx.Daemon().Addr()
	}
	return func() tea.Msg {
		up := false
		if p != nil {
			up = p()
		}
		return DaemonStatusMsg{Addr: addr, Up: up}
	}
}

func (a *App) View() string {
	w, h := a.width, a.height
	if w < 48 {
		w = 80
	}
	if h < 12 {
		h = 24
	}
	header := a.header(w)
	body := ""
	if s := a.active(); s != nil {
		body = s.View(w, h-4)
	}
	footer := a.footer(w)
	return lipgloss.JoinVertical(lipgloss.Left, header, body, footer)
}

func (a *App) header(w int) string {
	th := a.theme()
	state := th.Err.Render("down")
	if a.up {
		state = th.OK.Render("up")
	}
	title := th.Title.Render("jevalon")
	addr := th.Label.Render(a.addr)
	return th.Box.Width(w - 2).Render(title + "  proxy " + state + "  " + addr)
}

func (a *App) footer(w int) string {
	th := a.theme()
	if a.showHelp {
		return a.help.View(helpKeys(a.keys, a.active()))
	}
	bindings := []string{}
	for _, b := range globalBindings(a.keys) {
		bindings = append(bindings, b.Help().Key+": "+b.Help().Desc)
	}
	if s := a.active(); s != nil {
		for _, b := range s.Keys() {
			bindings = append(bindings, b.Help().Key+": "+b.Help().Desc)
		}
	}
	line := ""
	for i, b := range bindings {
		if i > 0 {
			line += "   "
		}
		line += b
	}
	return th.Footer.Render(truncate(line, w))
}

func (a *App) theme() theme.Theme {
	if a.ctx != nil {
		return a.ctx.Theme()
	}
	return theme.Default()
}

func tickCmd() tea.Cmd {
	return tea.Tick(pollInterval, func(time.Time) tea.Msg { return TickMsg{} })
}

func waitStoreCmd(ch <-chan struct{}) tea.Cmd {
	if ch == nil {
		return nil
	}
	return func() tea.Msg {
		<-ch
		return StoreChangedMsg{}
	}
}

func truncate(s string, n int) string {
	if len(s) <= n {
		return s
	}
	return s[:n]
}

func keyMatches(b key.Binding, m tea.KeyMsg) bool { return key.Matches(m, b) }
```

Ajustes obligatorios al escribir el archivo:
- `keyMatches` ya está incluido arriba (importa `key`).
- `globalBindings` y `helpKeys` (y el tipo `helpMap`) van en `keys.go`, no en `app.go`.
- `helpKeys` adaptador y `globalBindings` se implementan en `keys.go`:

```go
func globalBindings(k globalKeys) []key.Binding {
	return []key.Binding{k.Next, k.Prev, k.Help, k.Quit, k.Reload}
}

type helpMap struct {
	short []key.Binding
	full  []key.Binding
}

func (h helpMap) ShortHelp() []key.Binding { return h.short }
func (h helpMap) FullHelp() [][]key.Binding {
	return [][]key.Binding{h.full}
}

func helpKeys(g globalKeys, s screen.Screen) helpMap {
	full := globalBindings(g)
	if s != nil {
		full = append(full, s.Keys()...)
	}
	return helpMap{short: full, full: full}
}
```

- `NewContext` (usado por el test) en `app.go`:

```go
type context struct {
	store *store.Store
	daemon daemon.Handle
	theme theme.Theme
	app   *App
}

func NewContext(s *store.Store, d daemon.Handle, th theme.Theme) screen.Context {
	return &context{store: s, daemon: d, theme: th}
}

func (c *context) Store() *store.Store       { return c.store }
func (c *context) Daemon() daemon.Handle     { return c.daemon }
func (c *context) Theme() theme.Theme        { return c.theme }
func (c *context) GoTo(id string) tea.Cmd {
	return func() tea.Msg {
		if c.app != nil {
			c.app.router.gotoID(id)
		}
		return ScreenChangedMsg{}
	}
}
func (c *context) ControlDaemon(a screen.Action) tea.Cmd {
	return func() tea.Msg {
		if c.daemon == nil {
			return DaemonStatusMsg{}
		}
		switch a {
		case screen.ActionStop:
			c.daemon.Stop()
		}
		return DaemonStatusMsg{Addr: c.daemon.Addr()}
	}
}
```

- El test `TestSettingsContext` usa `NewContext(st, nil, th)`; `daemon.Handle` nulo es válido ahí.

- [ ] **Step 6: Ejecutar para verlo pasar**

Run: `go test ./internal/tui/... -v`
Expected: PASS.

- [ ] **Step 7: Commit**

```bash
git add internal/tui/app
git commit -m "Add the TUI app router, global keymap and generated help"
```

---

## Task 6: `tui/screens/dashboard` + borrado del modelo anterior y wiring de `cmd`

**Files:**
- Create: `internal/tui/screens/dashboard/dashboard.go`
- Create: `internal/tui/screens/dashboard/dashboard_test.go`
- Delete: `internal/tui/model.go`, `internal/tui/model_test.go`
- Modify: `cmd/jevalon/tui.go`

**Interfaces:**
- Consumes: `screen.Context`, `screen.Screen`, `store`, `theme`, `widget`.
- Produces: `dashboard.New() *Dashboard` que implementa `screen.Screen`.

- [ ] **Step 1: Escribir el test de la pantalla que falla**

`internal/tui/screens/dashboard/dashboard_test.go`:

```go
package dashboard

import (
	"strings"
	"testing"

	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func newScreen(t *testing.T, st *store.Store) (*Dashboard, screenxp.Context) {
	t.Helper()
	d := New()
	ctx := app.NewContext(st, nil, theme.Default())
	d.Init(ctx)
	return d, ctx
}

func TestDashboardRendersStoreSnapshot(t *testing.T) {
	st := store.New(50)
	em := events.NewEmitter(st, "t1", "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})

	d, _ := newScreen(t, st)
	view := d.View(96, 24)
	for _, want := range []string{"Resumen", "Última decisión", "code-edit", "Eventos"} {
		if !strings.Contains(view, want) {
			t.Fatalf("view missing %q:\n%s", want, view)
		}
	}
}

func TestDashboardEmptyState(t *testing.T) {
	st := store.New(10)
	d, _ := newScreen(t, st)
	if !strings.Contains(d.View(96, 24), "waiting for decisions") {
		t.Fatal("empty state hint missing")
	}
}

func TestDashboardClearKeyEmptiesStore(t *testing.T) {
	st := store.New(10)
	st.Add(events.NewEvent("t", "p", 1, events.HookStart, nil))
	d, _ := newScreen(t, st)

	next, _ := d.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("c")})
	d = next.(*Dashboard)
	if len(st.Events()) != 0 {
		t.Fatalf("store not cleared: %d", len(st.Events()))
	}
}

func TestDashboardReloadsOnWindowSize(t *testing.T) {
	st := store.New(10)
	d, _ := newScreen(t, st)
	next, _ := d.Update(tea.WindowSizeMsg{Width: 120, Height: 40})
	d = next.(*Dashboard)
	if !strings.Contains(d.View(120, 40), "Eventos") {
		t.Fatal("dashboard should render after resize")
	}
}
```

> Nota: `screenxp` es un alias local en el test para `"github.com/jevalon/jevalon/internal/tui/screen"`.

- [ ] **Step 2: Ejecutar para verlo fallar**

Run: `go test ./internal/tui/screens/dashboard/ -v`
Expected: FAIL — `undefined: New`.

- [ ] **Step 3: Implementar `internal/tui/screens/dashboard/dashboard.go`**

```go
package dashboard

import (
	"fmt"
	"strings"

	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
	"github.com/jevalon/jevalon/internal/tui/widget"
)

type Dashboard struct {
	ctx        screen.Context
	width      int
	height     int
	clearKey   key.Binding
	browserKey key.Binding
	startKey   key.Binding
	stopKey    key.Binding
}

func New() *Dashboard {
	return &Dashboard{
		clearKey:   key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar")),
		browserKey: key.NewBinding(key.WithKeys("b"), key.WithHelp("b", "dashboard web")),
		startKey:   key.NewBinding(key.WithKeys("s"), key.WithHelp("s", "arrancar proxy")),
		stopKey:    key.NewBinding(key.WithKeys("x"), key.WithHelp("x", "parar proxy")),
	}
}

func (d *Dashboard) ID() string    { return "dashboard" }
func (d *Dashboard) Title() string { return "Dashboard" }

func (d *Dashboard) Init(ctx screen.Context) tea.Cmd {
	d.ctx = ctx
	return nil
}

func (d *Dashboard) Keys() []key.Binding {
	return []key.Binding{d.clearKey, d.browserKey, d.startKey, d.stopKey}
}

func (d *Dashboard) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		d.width, d.height = msg.Width, msg.Height
	case tea.KeyMsg:
		switch {
		case key.Matches(msg, d.clearKey):
			if d.ctx != nil && d.ctx.Store() != nil {
				d.ctx.Store().Clear()
			}
		case key.Matches(msg, d.startKey):
			if d.ctx != nil {
				return d, d.ctx.ControlDaemon(screen.ActionStart)
			}
		case key.Matches(msg, d.stopKey):
			if d.ctx != nil {
				return d, d.ctx.ControlDaemon(screen.ActionStop)
			}
		}
	}
	return d, nil
}

func (d *Dashboard) View(width, height int) string {
	if width < 48 {
		width = 80
	}
	if height < 8 {
		height = 20
	}
	snap := d.snapshot()
	half := (width - 2) / 2
	summary := widget.Panel(d.th(), "Resumen", summaryBody(d.th(), snap), half-1, 6)
	decision := widget.Panel(d.th(), "Última decisión", decisionBody(d.th(), snap), width-3-half, 6)
	rows := lipgloss.JoinHorizontal(lipgloss.Top, summary, decision)

	eventsHeight := height - 7
	if eventsHeight < 3 {
		eventsHeight = 3
	}
	eventsPanel := widget.Panel(d.th(), "Eventos", eventsBody(d, width-6, eventsHeight), width-2, eventsHeight)
	return lipgloss.JoinVertical(lipgloss.Left, rows, eventsPanel)
}

func (d *Dashboard) th() theme.Theme {
	if d.ctx != nil {
		return d.ctx.Theme()
	}
	return theme.Default()
}

func (d *Dashboard) snapshot() store.Snapshot {
	if d.ctx == nil || d.ctx.Store() == nil {
		return store.Snapshot{}
	}
	return d.ctx.Store().Snapshot()
}

func summaryBody(th theme.Theme, snap store.Snapshot) string {
	line := func(k string, v any) string {
		return th.Label.Render(fmt.Sprintf("%-12s", k)) + th.Value.Render(fmt.Sprint(v))
	}
	return strings.Join([]string{
		line("eventos", snap.Total),
		line("hooks", snap.Hooks),
		line("traces", snap.Traces),
		line("errores", snap.Errors),
		line("decisiones", snap.Decisions),
	}, "\n")
}

func decisionBody(th theme.Theme, snap store.Snapshot) string {
	if snap.Last == nil {
		return th.Label.Render("sin decisiones todavía")
	}
	stops := snap.Last.StopsAt
	if stops == "" {
		stops = "—"
	}
	route := snap.Last.Route
	if route == "" {
		route = "—"
	}
	return strings.Join([]string{
		th.Label.Render("verdict   ") + verdictStyle(snap.Last.Verdict).Render(snap.Last.Verdict),
		th.Label.Render("confidence") + th.Value.Render(fmt.Sprintf(" %.2f", snap.Last.Confidence)),
		th.Label.Render("ruta      ") + th.Value.Render(route),
		th.Label.Render("stops_at  ") + th.Value.Render(stops),
	}, "\n")
}

func (d *Dashboard) eventsBody(width, height int) string {
	if width < 10 {
		width = 10
	}
	if d.ctx == nil || d.ctx.Store() == nil {
		return ""
	}
	evs := d.ctx.Store().Events()
	if len(evs) == 0 {
		return d.th().Footer.Render(`waiting for decisions… send one with ` + "`jevalon run \"...\"`")
	}
	lines := make([]string, 0, height)
	for _, e := range evs {
		line := fmt.Sprintf("%-4d %s", e.Seq, typeStyle(e.Type).Render(fmt.Sprintf("%-18s", string(e.Type))))
		line += " " + d.th().Footer.Render(truncate(e.TraceID, 12))
		lines = append(lines, truncateVisible(line, width))
	}
	if len(lines) > height {
		lines = lines[len(lines)-height:]
	}
	return strings.Join(lines, "\n")
}

func verdictStyle(v string) lipgloss.Style {
	switch v {
	case "deny":
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("203"))
	case "allow":
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("84"))
	default:
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214"))
	}
}

func typeStyle(t events.EventType) lipgloss.Style {
	switch t {
	case events.Error, events.Lagged:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("203"))
	case events.DecisionMade:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("84"))
	case events.Routed:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("214"))
	case events.RequestReceived:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("81"))
	case events.ConfidenceScore:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("177"))
	default:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("110"))
	}
}

func truncate(s string, n int) string {
	if len(s) <= n {
		return s
	}
	return s[:n]
}

// truncateVisible clips a string to n display columns, ignoring ANSI escapes.
func truncateVisible(s string, n int) string {
	if lipgloss.Width(s) <= n {
		return s
	}
	var b strings.Builder
	visible := 0
	escaped := false
	for _, r := range s {
		if escaped {
			b.WriteRune(r)
			if r == 'm' {
				escaped = false
			}
			continue
		}
		if r == 0x1b {
			escaped = true
			b.WriteRune(r)
			continue
		}
		if visible >= n {
			break
		}
		b.WriteRune(r)
		visible++
	}
	b.WriteString("\x1b[0m")
	return b.String()
}
```

Añadir a los imports de `dashboard.go`: `"github.com/charmbracelet/lipgloss"`, `"github.com/jevalon/jevalon/internal/store"`.


- [ ] **Step 4: Ejecutar para verlo pasar**

Run: `go test ./internal/tui/screens/dashboard/ -v`
Expected: PASS (4 tests).

- [ ] **Step 5: Borrar el modelo anterior y su test**

```bash
git rm internal/tui/model.go internal/tui/model_test.go
```

- [ ] **Step 6: Cablear `cmd/jevalon/tui.go`**

Reemplazar el contenido por:

```go
package main

import (
	"context"
	"errors"
	"os"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/mattn/go-isatty"

	"github.com/jevalon/jevalon/internal/client"
	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/screens/dashboard"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func requireTTY(isTTY bool) error {
	if !isTTY {
		return errors.New("jevalon tui needs an interactive terminal; use `jevalon run` or the web UI instead")
	}
	return nil
}

func isTerminal() bool {
	return isatty.IsTerminal(os.Stdin.Fd()) || isatty.IsCygwinTerminal(os.Stdin.Fd())
}

func cmdTUI(ctx context.Context) error {
	if err := requireTTY(isTerminal()); err != nil {
		return err
	}
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}

	bus := events.NewBus()
	h, err := daemon.Resolve(ctx, cfg, bus)
	if err != nil {
		return err
	}
	defer h.Stop()

	st := store.New(store.DefaultCapacity)
	go func() { _ = client.Stream(ctx, h.Addr(), st) }()

	screenCtx := app.NewContext(st, h, theme.Default())
	prog := app.New(app.Options{
		Context:    screenCtx,
		Screens:    []screen.Screen{dashboard.New()},
		LoadConfig: func() (config.Config, error) { return config.Load(configPath()) },
		Reload:     func(c config.Config) error { return h.Reload(c) },
		Probe:      func() bool { return daemon.Probe(ctx, h.Addr()) },
	})

	_, err = tea.NewProgram(prog).Run()
	return err
}
```

- [ ] **Step 7: Suite completa y smoke**

Run: `go vet ./... && go test ./...`
Expected: PASS.

Run (smoke no interactivo):
```bash
JEVALON_ADDR=127.0.0.1:18083 go run ./cmd/jevalon tui
```
Expected: sale con `jevalon tui needs an interactive terminal` (comportamiento correcto sin TTY).

- [ ] **Step 8: Commit**

```bash
git add internal/tui cmd
git commit -m "Rebuild the dashboard as a screen on the new app shell"
```

---

## Self-Review

**1. Cobertura de la spec**

| Sección de la spec | Tarea |
|---|---|
| §2 frontera core/TUI | Tasks 1-6 (ningún paquete core importa tea/lipgloss) |
| §3 estructura de paquetes | Tasks 1-6 (rutas exactas) |
| §4.1 contracts store | Task 1 |
| §4.2 contracts daemon | Task 2 |
| §4.3 contracts screen | Task 4 |
| §4.4 contracts app | Task 5 |
| §5 flujo de datos y eventos | Tasks 1, 3, 5 |
| §6 keymap/help/statusbar | Tasks 4, 5, 6 |
| §7 testing | cada task (TDD) |
| §8 migración incremental | orden de las Tasks 1→6 |
| §9 fuera de alcance | respetado (solo Dashboard) |
| §10 criterios de éxito | help generado (T5), store único (T1), frontera (T1-T6) |

**2. Placeholder scan:** sin TBD; cada step de código trae el código.

**3. Type consistency:** `store.Store`/`Snapshot`/`Decision` estables entre T1 y T6; `daemon.Handle`/`Resolve`/`Probe` estables entre T2, T3 y T6; `screen.Screen`/`Context`/`Action` estables entre T4, T5 y T6; `theme.Default()` usado en T4/T5/T6; `widget.Panel` usado en T6.

**4. Review Focus:** frontera (T1-T6; comprobar imports), reutilización/Stop (T2 `TestResolveReusesRunningDaemon`), pérdida de eventos (T1 ring buffer + señales no bloqueantes; T3 flujo real), reload real (T2 `TestReloadChangesPipelineBehaviour`), help generado (T5 `TestHelpIncludesGlobalAndScreenKeys`).

---

## Execution Handoff

Plan guardado en `docs/superpowers/plans/2026-05-11-tui-architecture.md`. Revisión final y ejecución:

- **Subagent-driven** — subagente por tarea + revisor fresco; más exhaustivo y más caro.
- **Native** — lo implemento yo en esta sesión; un revisor fresco al final.

**Recomendación: Native**, porque las tareas comparten interfaces nuevas (store, daemon, screen, app) y un ejecutor único evita incoherencias de nombres; la revisión final cubre el riesgo. ¿Capta el plan lo que quieres y qué enfoque usamos?
