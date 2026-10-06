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
