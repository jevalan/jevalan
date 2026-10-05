package events

import "sync"

type Publisher interface {
	Publish(Event)
}

type Bus struct {
	mu   sync.RWMutex
	subs map[int]chan Event
	next int
}

func NewBus() *Bus {
	return &Bus{subs: make(map[int]chan Event)}
}

func (b *Bus) Subscribe(buf int) (<-chan Event, func()) {
	if buf < 1 {
		buf = 1
	}
	b.mu.Lock()
	id := b.next
	b.next++
	ch := make(chan Event, buf)
	b.subs[id] = ch
	b.mu.Unlock()

	cancel := func() {
		b.mu.Lock()
		defer b.mu.Unlock()
		if c, ok := b.subs[id]; ok {
			delete(b.subs, id)
			close(c)
		}
	}
	return ch, cancel
}

// Publish never blocks the caller. If a subscriber's buffer is full the event
// is dropped for that subscriber; slow consumers (e.g. the WS hub) are expected
// to keep up, and the hub handles per-client LAGGED signalling.
func (b *Bus) Publish(e Event) {
	b.mu.RLock()
	defer b.mu.RUnlock()
	for _, ch := range b.subs {
		select {
		case ch <- e:
		default:
		}
	}
}

type Emitter struct {
	pub     Publisher
	traceID string
	source  string
	mu      sync.Mutex
	seq     uint64
}

func NewEmitter(pub Publisher, traceID, source string) *Emitter {
	return &Emitter{pub: pub, traceID: traceID, source: source}
}

func (e *Emitter) Emit(typ EventType, payload any) {
	e.mu.Lock()
	e.seq++
	seq := e.seq
	e.mu.Unlock()
	e.pub.Publish(NewEvent(e.traceID, e.source, seq, typ, payload))
}
