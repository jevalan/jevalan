package server

import (
	"context"
	"encoding/json"
	"net/http"
	"sync"
	"time"

	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/events"
)

type Hub struct {
	bus     *events.Bus
	mu      sync.Mutex
	clients map[*client]struct{}
}

type client struct {
	ch      chan events.Event
	dropped int
}

func NewHub(bus *events.Bus) *Hub {
	return &Hub{bus: bus, clients: make(map[*client]struct{})}
}

func (h *Hub) Run(ctx context.Context) {
	evCh, cancel := h.bus.Subscribe(1024)
	defer cancel()
	for {
		select {
		case <-ctx.Done():
			return
		case e := <-evCh:
			h.fanout(e)
		}
	}
}

func (h *Hub) fanout(e events.Event) {
	h.mu.Lock()
	defer h.mu.Unlock()
	for c := range h.clients {
		select {
		case c.ch <- e:
		default:
			select {
			case <-c.ch:
			default:
			}
			c.dropped++
			select {
			case c.ch <- e:
			default:
			}
		}
	}
}

func (h *Hub) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	c, err := websocket.Accept(w, r, &websocket.AcceptOptions{InsecureSkipVerify: true})
	if err != nil {
		return
	}
	cl := &client{ch: make(chan events.Event, 256)}
	h.mu.Lock()
	h.clients[cl] = struct{}{}
	h.mu.Unlock()

	defer func() {
		h.mu.Lock()
		delete(h.clients, cl)
		h.mu.Unlock()
		_ = c.Close(websocket.StatusNormalClosure, "")
	}()

	ctx := r.Context()
	for {
		select {
		case <-ctx.Done():
			return
		case e := <-cl.ch:
			if cl.dropped > 0 {
				lagged, _ := json.Marshal(events.NewEvent(e.TraceID, "hub", 0, events.Lagged, events.LaggedPayload{Dropped: cl.dropped}))
				cl.dropped = 0
				wctx, cancel := context.WithTimeout(ctx, 5*time.Second)
				err := c.Write(wctx, websocket.MessageText, lagged)
				cancel()
				if err != nil {
					return
				}
			}
			data, err := json.Marshal(e)
			if err != nil {
				continue
			}
			wctx, cancel := context.WithTimeout(ctx, 5*time.Second)
			err = c.Write(wctx, websocket.MessageText, data)
			cancel()
			if err != nil {
				return
			}
		}
	}
}
