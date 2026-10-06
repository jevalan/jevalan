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
