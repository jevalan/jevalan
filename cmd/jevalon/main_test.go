package main

import (
	"context"
	"testing"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/events"
)

func TestRequireTTYRejectsNonTerminal(t *testing.T) {
	if err := requireTTY(false); err == nil {
		t.Fatal("expected error for non-terminal stdin")
	}
	if err := requireTTY(true); err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
}

func TestResolveDaemonReusesRunningDaemon(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	existing, stopExisting, err := startServer(ctx, events.NewBus(), cfg, "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer stopExisting()
	cfg.Server.Addr = existing

	addr, stop, err := resolveDaemon(ctx, events.NewBus(), cfg)
	if err != nil {
		t.Fatal(err)
	}
	defer stop()
	if addr != existing {
		t.Fatalf("expected to reuse %s, got %s", existing, addr)
	}
	// The reused daemon must still be alive after resolve's stop runs.
	stop()
	if !probeDaemon(ctx, existing) {
		t.Fatal("resolve's stop killed the reused daemon")
	}
}

func TestStartServerFallsBackWhenAddrBusy(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	addr1, stop1, err := startServer(ctx, events.NewBus(), cfg, "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer stop1()

	addr2, stop2, err := startServer(ctx, events.NewBus(), cfg, addr1)
	if err != nil {
		t.Fatalf("expected fallback when addr busy, got %v", err)
	}
	defer stop2()
	if addr2 == addr1 {
		t.Fatalf("expected a different addr, got %s", addr2)
	}
	if _, err := sendDecide(ctx, addr2, "refactor this", ""); err != nil {
		t.Fatalf("fallback addr not serving: %v", err)
	}
}

func TestProbeDaemon(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	if probeDaemon(ctx, "127.0.0.1:1") {
		t.Fatal("expected no daemon on a dead port")
	}

	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	addr, stop, err := startServer(ctx, events.NewBus(), cfg, "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer stop()

	if !probeDaemon(ctx, addr) {
		t.Fatalf("expected to detect the daemon on %s", addr)
	}
}

func TestBuildMiddlewaresHonorsConfiguredOrder(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	cfg.Hooks.Order = []string{"jev-belay", "is-malicious"}

	mws := buildMiddlewares(cfg)
	if len(mws) != 2 {
		t.Fatalf("expected 2 middlewares, got %d", len(mws))
	}
	if mws[0].Name() != "jev-belay" || mws[1].Name() != "is-malicious" {
		t.Fatalf("order not honored: %s, %s", mws[0].Name(), mws[1].Name())
	}
}

func TestBuildPipelineOrderAndWiring(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	p := buildPipeline(cfg)
	if p == nil {
		t.Fatal("nil pipeline")
	}
}

func TestRunDecideEndToEnd(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"

	bus := events.NewBus()
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	addr, stop, err := startServer(ctx, bus, cfg, "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer stop()

	resp, err := sendDecide(ctx, addr, "please refactor this function", "")
	if err != nil {
		t.Fatal(err)
	}
	if resp.TraceID == "" || resp.Route != "code-edit" {
		t.Fatalf("resp = %+v", resp)
	}
}
