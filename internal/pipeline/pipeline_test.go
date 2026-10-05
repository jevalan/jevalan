package pipeline

import (
	"testing"

	"github.com/jevalon/jevalon/internal/events"
)

type fakeMW struct {
	name   string
	result Result
}

func (f fakeMW) Name() string { return f.name }
func (f fakeMW) Handle(_ *DecisionContext, _ *events.Emitter) Result { return f.result }

func TestRunEmitsHappyPathSequence(t *testing.T) {
	bus := events.NewBus()
	ch, cancel := bus.Subscribe(32)
	defer cancel()
	em := events.NewEmitter(bus, "t1", "pipeline")

	p := New(
		fakeMW{"a", Result{Hook: "a", Verdict: Allow, Score: 0.9, Action: Continue}},
		fakeMW{"b", Result{Hook: "b", Verdict: Allow, Score: 0.8, Action: Continue}},
	)
	results := p.Run(&DecisionContext{Input: "hello"}, em)
	if len(results) != 2 {
		t.Fatalf("results = %d", len(results))
	}

	var got []events.EventType
	for len(got) < 6 {
		got = append(got, (<-ch).Type)
	}
	want := []events.EventType{
		events.HookStart, events.ConfidenceScore, events.HookEnd,
		events.HookStart, events.ConfidenceScore, events.HookEnd,
	}
	for i := range want {
		if got[i] != want[i] {
			t.Fatalf("event[%d] = %s, want %s", i, got[i], want[i])
		}
	}
}

func TestRunStopsOnStopAction(t *testing.T) {
	bus := events.NewBus()
	em := events.NewEmitter(bus, "t2", "pipeline")
	p := New(
		fakeMW{"a", Result{Hook: "a", Verdict: Deny, Score: 0.99, Action: Stop, StopsAt: "a"}},
		fakeMW{"b", Result{Hook: "b", Verdict: Allow, Score: 0.9, Action: Continue}},
	)
	results := p.Run(&DecisionContext{Input: "x"}, em)
	if len(results) != 1 {
		t.Fatalf("expected short-circuit, got %d results", len(results))
	}
	if results[0].Verdict != Deny {
		t.Fatalf("verdict = %s", results[0].Verdict)
	}
}
