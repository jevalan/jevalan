package daemon

import (
	"context"
	"encoding/json"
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
	addr   string
	srv    *http.Server
	runner *swappableRunner
	shared bool // true when we attached to an existing daemon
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
			mws = append(mws, &hooks.Malicious{Engine: jev, EngineID: "jev", Threshold: th, Timeout: to})
		case "jev-skill-router":
			mws = append(mws, &hooks.Router{Engine: laya, EngineID: "laya", Threshold: th, Timeout: to})
		case "jev-belay":
			mws = append(mws, &hooks.Belay{MaxInput: 4000, Engine: laya, EngineID: "laya", Threshold: th, Timeout: to})
		}
	}
	return pipeline.New(mws...)
}

// Resolve reuses a jevalon daemon already answering on cfg.Server.Addr;
// otherwise it starts one.
func Resolve(ctx context.Context, cfg config.Config, bus *events.Bus) (Handle, error) {
	if Probe(ctx, cfg.Server.Addr) {
		return &handle{addr: cfg.Server.Addr, shared: true}, nil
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

	return &handle{addr: ln.Addr().String(), srv: srv, runner: runner}, nil
}

// Probe reports whether a jevalon daemon answers on addr.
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
