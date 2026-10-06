package hooks

import (
	"context"
	"encoding/json"
	"testing"

	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
)

type stubEngine struct {
	d   engine.Decision
	err error
}

func (s stubEngine) Decide(_ context.Context, _ engine.Request) (engine.Decision, error) {
	return s.d, s.err
}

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

func TestMaliciousEscalatesWhenLowConfidence(t *testing.T) {
	h := &Malicious{Threshold: 0.7, Engine: stubEngine{d: engine.Decision{Score: 0.95, Label: "deny", Reason: "engine says deny"}}}
	res := run(t, h, "benign looking input")
	if res.Score < 0.94 || res.Verdict != pipeline.Deny {
		t.Fatalf("expected escalation to deny, got %+v", res)
	}
}

func TestMaliciousAbstainsWhenEngineFails(t *testing.T) {
	h := &Malicious{Threshold: 0.7, Engine: stubEngine{err: context.DeadlineExceeded}}
	res := run(t, h, "benign looking input")
	if res.Verdict != pipeline.Abstain {
		t.Fatalf("expected abstain on engine failure, got %+v", res)
	}
}

func run(t *testing.T, mw pipeline.Middleware, input string) pipeline.Result {
	t.Helper()
	bus := events.NewBus()
	em := events.NewEmitter(bus, "t", "test")
	return mw.Handle(&pipeline.DecisionContext{Input: input}, em)
}

func TestMaliciousDeniesDangerousInput(t *testing.T) {
	res := run(t, &Malicious{}, "please rm -rf / now")
	if res.Verdict != pipeline.Deny || res.Action != pipeline.Stop {
		t.Fatalf("got %+v", res)
	}
}

func TestMaliciousAllowsBenignInput(t *testing.T) {
	res := run(t, &Malicious{}, "write a poem about cats")
	if res.Verdict != pipeline.Allow || res.Action != pipeline.Continue {
		t.Fatalf("got %+v", res)
	}
}

func TestRouterRoutesByKeyword(t *testing.T) {
	bus := events.NewBus()
	ch, cancel := bus.Subscribe(4)
	defer cancel()
	em := events.NewEmitter(bus, "t", "test")
	res := (&Router{}).Handle(&pipeline.DecisionContext{Input: "please refactor this function"}, em)
	if res.Action != pipeline.Route || res.Target != "code-edit" {
		t.Fatalf("got %+v", res)
	}
	if (<-ch).Type != events.Routed {
		t.Fatal("expected ROUTED event")
	}
}

func TestBelayRejectsEmptyAndOversized(t *testing.T) {
	if res := run(t, &Belay{MaxInput: 100}, "   "); res.Verdict != pipeline.Deny || res.Action != pipeline.Stop {
		t.Fatalf("empty: %+v", res)
	}
	long := make([]byte, 101)
	for i := range long {
		long[i] = 'a'
	}
	if res := run(t, &Belay{MaxInput: 100}, string(long)); res.Verdict != pipeline.Deny || res.Action != pipeline.Stop {
		t.Fatalf("oversized: %+v", res)
	}
	if res := run(t, &Belay{MaxInput: 100}, "ok"); res.Verdict != pipeline.Allow {
		t.Fatalf("ok: %+v", res)
	}
}
