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
