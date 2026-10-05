package tui

import (
	"testing"

	"github.com/jevalon/jevalon/internal/events"
)

func TestModelAppendsEventsAndTracksCounts(t *testing.T) {
	m := NewModel()
	tm, _ := m.Update(EventMsg{E: events.NewEvent("t1", "pipeline", 1, events.RequestReceived, nil)})
	m = tm.(Model)
	tm, _ = m.Update(EventMsg{E: events.NewEvent("t1", "pipeline", 2, events.DecisionMade, nil)})
	m = tm.(Model)
	if m.Count() != 2 || m.LastType() != events.DecisionMade {
		t.Fatalf("count=%d last=%s", m.Count(), m.LastType())
	}
}

func TestModelBoundedEventBuffer(t *testing.T) {
	m := NewModel()
	for i := 0; i < 600; i++ {
		tm, _ := m.Update(EventMsg{E: events.NewEvent("t", "p", uint64(i), events.HookStart, nil)})
		m = tm.(Model)
	}
	if m.Count() > maxEvents {
		t.Fatalf("buffer not bounded: %d", m.Count())
	}
}
