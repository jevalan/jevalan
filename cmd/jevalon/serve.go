package main

import (
	"context"
	"encoding/json"
	"net"
	"net/http"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/hooks"
	"github.com/jevalon/jevalon/internal/pipeline"
	"github.com/jevalon/jevalon/internal/server"
	"github.com/jevalon/jevalon/internal/web"
)

func buildPipeline(cfg config.Config) *pipeline.Pipeline {
	return pipeline.New(buildMiddlewares(cfg)...)
}

// buildMiddlewares instantiates the hooks named in cfg.Hooks.Order, skipping
// unknown names, so the configured order is what the pipeline actually runs.
func buildMiddlewares(cfg config.Config) []pipeline.Middleware {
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
	return mws
}

// startServer binds and starts the daemon; returns the bound address and a stop func.
func startServer(ctx context.Context, bus *events.Bus, cfg config.Config, addr string) (string, func(), error) {
	hub := server.NewHub(bus)
	go hub.Run(ctx)

	deps := server.Deps{Bus: bus, Pipe: buildPipeline(cfg), Token: cfg.Token, StartedAt: time.Now(), GUI: web.Handler()}
	mux := server.NewMux(deps)
	mux.Handle("GET /events", hub)

	ln, err := net.Listen("tcp", addr)
	if err != nil {
		// The configured address is taken (by another app); fall back to an
		// ephemeral loopback port so the daemon still comes up.
		ln, err = net.Listen("tcp", "127.0.0.1:0")
		if err != nil {
			return "", nil, err
		}
	}
	srv := &http.Server{Handler: mux}
	go srv.Serve(ln)

	stop := func() {
		sctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
		defer cancel()
		_ = srv.Shutdown(sctx)
	}
	return ln.Addr().String(), stop, nil
}

// resolveDaemon reuses a jevalon daemon already serving on the configured
// address, otherwise starts one. The returned stop is a no-op when reusing.
func resolveDaemon(ctx context.Context, bus *events.Bus, cfg config.Config) (string, func(), error) {
	if probeDaemon(ctx, cfg.Server.Addr) {
		return cfg.Server.Addr, func() {}, nil
	}
	return startServer(ctx, bus, cfg, cfg.Server.Addr)
}

// probeDaemon reports whether a jevalon daemon is already answering on addr.
func probeDaemon(ctx context.Context, addr string) bool {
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
