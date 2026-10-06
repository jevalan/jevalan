package events

import (
	"encoding/json"
	"testing"
	"time"
)

func TestBusDeliversAndCancels(t *testing.T) {
	bus := NewBus()
	ch, cancel := bus.Subscribe(4)

	bus.Publish(NewEvent("trace1", "test", 1, RequestReceived, RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"}))

	select {
	case e := <-ch:
		if e.Type != RequestReceived || e.TraceID != "trace1" || e.Seq != 1 {
			t.Fatalf("bad event: %+v", e)
		}
		var p RequestReceivedPayload
		if err := json.Unmarshal(e.Payload, &p); err != nil {
			t.Fatal(err)
		}
		if p.Client != "cli" {
			t.Fatalf("payload = %+v", p)
		}
	case <-time.After(time.Second):
		t.Fatal("no event delivered")
	}

	cancel()
	if _, ok := <-ch; ok {
		t.Fatal("channel should be closed after cancel")
	}
}

func TestEmitterSequencesEvents(t *testing.T) {
	bus := NewBus()
	ch, cancel := bus.Subscribe(8)
	defer cancel()

	em := NewEmitter(bus, "traceX", "pipeline")
	em.Emit(HookStart, HookStartPayload{Hook: "h1"})
	em.Emit(HookEnd, HookEndPayload{Hook: "h1", Verdict: "allow"})

	first := <-ch
	second := <-ch
	if first.Seq != 1 || second.Seq != 2 {
		t.Fatalf("seq not monotonic: %d, %d", first.Seq, second.Seq)
	}
	if first.Source != "pipeline" {
		t.Fatalf("source = %q", first.Source)
	}
}

func TestEventTypeValid(t *testing.T) {
	if !RequestReceived.Valid() {
		t.Fatal("REQUEST_RECEIVED should be valid")
	}
	if EventType("NOPE").Valid() {
		t.Fatal("unknown type should be invalid")
	}
}

func TestEngineEventTypesValid(t *testing.T) {
	if !EngineRequest.Valid() || !EngineResponse.Valid() {
		t.Fatal("ENGINE_REQUEST/ENGINE_RESPONSE should be valid")
	}
}

func TestEnginePayloadsSerialize(t *testing.T) {
	bus := NewBus()
	ch, cancel := bus.Subscribe(4)
	defer cancel()
	em := NewEmitter(bus, "t1", "pipeline")
	em.Emit(EngineRequest, EngineRequestPayload{Engine: "laya", Hook: "jev-belay"})

	e := <-ch
	var p EngineRequestPayload
	if err := json.Unmarshal(e.Payload, &p); err != nil {
		t.Fatal(err)
	}
	if p.Engine != "laya" || p.Hook != "jev-belay" {
		t.Fatalf("payload = %+v", p)
	}
}
