package store

import (
	"encoding/json"
	"sync"

	"github.com/jevalon/jevalon/internal/events"
)

const DefaultCapacity = 500

type Decision struct {
	TraceID    string
	Verdict    string
	Route      string
	StopsAt    string
	Confidence float64
}

type Snapshot struct {
	Total        int
	Hooks        int
	EngineCalls  int
	Decisions    int
	Errors       int
	Traces       int
	Last         *Decision
}

type Store struct {
	mu       sync.Mutex
	capacity int
	events   []events.Event
	subs     map[int]chan struct{}
	next     int
}

func New(capacity int) *Store {
	if capacity <= 0 {
		capacity = DefaultCapacity
	}
	return &Store{capacity: capacity, subs: make(map[int]chan struct{})}
}

// Add appends an event, trims to capacity, then signals subscribers that the
// store changed. Signals carry no payload and never block.
func (s *Store) Add(e events.Event) {
	s.mu.Lock()
	s.events = append(s.events, e)
	if n := len(s.events) - s.capacity; n > 0 {
		s.events = s.events[n:]
	}
	subs := make([]chan struct{}, 0, len(s.subs))
	for _, ch := range s.subs {
		subs = append(subs, ch)
	}
	s.mu.Unlock()

	for _, ch := range subs {
		select {
		case ch <- struct{}{}:
		default:
		}
	}
}

// Publish lets the Store be used directly as an events.Publisher.
func (s *Store) Publish(e events.Event) { s.Add(e) }

func (s *Store) Events() []events.Event {
	s.mu.Lock()
	defer s.mu.Unlock()
	out := make([]events.Event, len(s.events))
	copy(out, s.events)
	return out
}

func (s *Store) Clear() {
	s.mu.Lock()
	s.events = nil
	s.mu.Unlock()
}

func (s *Store) Subscribe() (<-chan struct{}, func()) {
	ch := make(chan struct{}, 1)
	s.mu.Lock()
	id := s.next
	s.next++
	s.subs[id] = ch
	s.mu.Unlock()

	cancel := func() {
		s.mu.Lock()
		defer s.mu.Unlock()
		if c, ok := s.subs[id]; ok {
			delete(s.subs, id)
			close(c)
		}
	}
	return ch, cancel
}

func (s *Store) Snapshot() Snapshot {
	s.mu.Lock()
	defer s.mu.Unlock()

	snap := Snapshot{Total: len(s.events), Hooks: 0, EngineCalls: 0, Decisions: 0, Errors: 0, Traces: 0}
	traces := map[string]struct{}{}
	for _, e := range s.events {
		traces[e.TraceID] = struct{}{}
		switch e.Type {
		case events.HookStart:
			snap.Hooks++
		case events.EngineRequest:
			snap.EngineCalls++
		case events.DecisionMade:
			snap.Decisions++
		case events.Error, events.Lagged:
			snap.Errors++
		}
	}
	snap.Traces = len(traces)

	for i := len(s.events) - 1; i >= 0; i-- {
		if s.events[i].Type != events.DecisionMade {
			continue
		}
		var p events.DecisionMadePayload
		if json.Unmarshal(s.events[i].Payload, &p) == nil {
			snap.Last = &Decision{
				TraceID:    s.events[i].TraceID,
				Verdict:    p.Verdict,
				Route:      p.Route,
				StopsAt:    p.StopsAt,
				Confidence: p.Confidence,
			}
		}
		break
	}
	return snap
}
