package server

import (
	"context"
	"encoding/json"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/events"
)

func TestWSDeliversEventsInOrder(t *testing.T) {
	bus := events.NewBus()
	hub := NewHub(bus)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	go hub.Run(ctx)

	srv := httptest.NewServer(hub)
	defer srv.Close()

	wsURL := "ws" + strings.TrimPrefix(srv.URL, "http")
	c, _, err := websocket.Dial(ctx, wsURL, nil)
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close(websocket.StatusNormalClosure, "")
	time.Sleep(50 * time.Millisecond) // let the client register

	em := events.NewEmitter(bus, "traceZ", "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.9})

	read := func() events.Event {
		rctx, rcancel := context.WithTimeout(ctx, 2*time.Second)
		defer rcancel()
		_, data, err := c.Read(rctx)
		if err != nil {
			t.Fatal(err)
		}
		var e events.Event
		if err := json.Unmarshal(data, &e); err != nil {
			t.Fatal(err)
		}
		return e
	}
	first, second := read(), read()
	if first.TraceID != "traceZ" || first.Seq != 1 || second.Seq != 2 {
		t.Fatalf("unexpected events: %+v / %+v", first, second)
	}
}
