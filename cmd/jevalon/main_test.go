package main

import (
	"context"
	"testing"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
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
