package widget

import (
	"strings"
	"testing"
	"time"

	"github.com/charmbracelet/lipgloss"
	"github.com/charmbracelet/x/ansi"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/theme"
	"github.com/muesli/termenv"
)

func TestDrawTopologyShowsNodes(t *testing.T) {
	out := strings.ToLower(ansi.Strip(DrawTopology(theme.Default(), topology.DefaultGraph(), 76, 17)))
	for _, want := range []string{"clientes", "jevalon", "jev", "laya"} {
		if !strings.Contains(out, want) {
			t.Fatalf("missing node %q in:\n%s", want, out)
		}
	}
}

func TestDrawTopologyShowsBranchedConnections(t *testing.T) {
	out := ansi.Strip(DrawTopology(theme.Default(), topology.DefaultGraph(), 76, 17))
	for _, want := range []string{"▶", "┤", "└", "┌"} {
		if !strings.Contains(out, want) {
			t.Fatalf("missing connection glyph %q in:\n%s", want, out)
		}
	}
}

func TestDrawTopologyKeepsStyledLabelsVisible(t *testing.T) {
	previous := lipgloss.ColorProfile()
	lipgloss.SetColorProfile(termenv.ANSI)
	t.Cleanup(func() { lipgloss.SetColorProfile(previous) })
	out := strings.ToLower(ansi.Strip(DrawTopology(theme.Default(), topology.DefaultGraph(), 80, 20)))
	for _, want := range []string{"clientes", "jevalon", "jev", "laya"} {
		if !strings.Contains(out, want) {
			t.Fatalf("styled render missing node %q in:\n%s", want, out)
		}
	}
}

func TestDrawTopologyDrawsPackets(t *testing.T) {
	g := topology.Reduce(topology.DefaultGraph(), events.NewEvent("t1", "p", 1, events.EngineRequest,
		events.EngineRequestPayload{Engine: "laya", Hook: "h"}), time.Now())
	if out := DrawTopology(theme.Default(), g, 80, 20); !strings.Contains(out, "●") {
		t.Fatalf("expected packet in:\n%s", out)
	}
}

func TestDrawTopologyHandlesTinyArea(t *testing.T) {
	if out := DrawTopology(theme.Default(), topology.DefaultGraph(), 5, 2); out == "" {
		t.Fatal("tiny area should still render")
	}
}

func TestRenderTopologySample(t *testing.T) {
	g := topology.Reduce(topology.DefaultGraph(), events.NewEvent("t1", "p", 1, events.EngineRequest,
		events.EngineRequestPayload{Engine: "laya", Hook: "h"}), time.Now())
	t.Log("\n" + ansi.Strip(DrawTopology(theme.Default(), g, 76, 17)))
}
