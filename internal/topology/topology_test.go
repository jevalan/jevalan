package topology

import (
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/events"
)

func engineReq(traceID, engine, hook string) events.Event {
	return events.NewEvent(traceID, "pipeline", 1, events.EngineRequest, events.EngineRequestPayload{Engine: engine, Hook: hook})
}

func engineResp(traceID, engine, hook string, ok bool) events.Event {
	return events.NewEvent(traceID, "pipeline", 2, events.EngineResponse, events.EngineResponsePayload{Engine: engine, Hook: hook, OK: ok})
}

func TestReduceSpawnsOutboundOnRequest(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	if len(g.Packets) != 2 {
		t.Fatalf("packets = %d, want 2", len(g.Packets))
	}
	if g.Packets[0].To != "hub" || g.Packets[1].To != "laya" {
		t.Fatalf("packets = %+v", g.Packets)
	}
}

func TestReduceSpawnsReturnOnResponse(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, engineResp("t1", "laya", "h", true), now)
	if len(g.Packets) != 4 {
		t.Fatalf("packets = %d, want 4", len(g.Packets))
	}
}

func TestReduceMarksOutboundFailed(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, engineResp("t1", "laya", "h", false), now)
	failed := 0
	for _, p := range g.Packets {
		if p.Failed {
			failed++
		}
	}
	if failed == 0 {
		t.Fatal("expected the outbound packet to be marked failed")
	}
}

func TestReduceExpiresPackets(t *testing.T) {
	now := time.Now()
	g := Reduce(DefaultGraph(), engineReq("t1", "laya", "h"), now)
	g = Reduce(g, events.NewEvent("t2", "pipeline", 3, events.RequestReceived, nil), now.Add(2*DefaultTTL))
	if len(g.Packets) != 0 {
		t.Fatalf("expected all packets expired, got %d", len(g.Packets))
	}
}

func TestProgressIsDerivedFromTime(t *testing.T) {
	now := time.Now()
	p := Packet{From: "a", To: "b", Started: now, TTL: time.Second}
	if got := Progress(p, now.Add(500*time.Millisecond)); got < 0.49 || got > 0.51 {
		t.Fatalf("progress = %v, want ~0.5", got)
	}
	if got := Progress(p, now.Add(2*time.Second)); got != 1 {
		t.Fatalf("progress = %v, want 1", got)
	}
}

func TestLayoutStaysInsideBounds(t *testing.T) {
	placed := Layout(DefaultGraph(), 80, 24)
	if len(placed) != 4 {
		t.Fatalf("placed = %d", len(placed))
	}
	for _, p := range placed {
		if p.X < 0 || p.X >= 80 || p.Y < 0 || p.Y >= 24 {
			t.Fatalf("node %s out of bounds: %+v", p.Node.ID, p)
		}
	}
}

func TestLayoutDefaultGraphHasEngineNodes(t *testing.T) {
	placed := Layout(DefaultGraph(), 80, 24)
	ids := map[string]bool{}
	for _, p := range placed {
		ids[p.Node.ID] = true
	}
	for _, want := range []string{"clients", "hub", "jev", "laya"} {
		if !ids[want] {
			t.Fatalf("layout missing node %q", want)
		}
	}
}
