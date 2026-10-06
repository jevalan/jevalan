package tui

import (
	"strings"
	"testing"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/jevalon/jevalon/internal/events"
)

func TestModelAppendsEventsAndTracksCounts(t *testing.T) {
	m := NewModel("")
	tm, _ := m.Update(EventMsg{E: events.NewEvent("t1", "pipeline", 1, events.RequestReceived, nil)})
	m = tm.(Model)
	tm, _ = m.Update(EventMsg{E: events.NewEvent("t1", "pipeline", 2, events.DecisionMade, nil)})
	m = tm.(Model)
	if m.Count() != 2 || m.LastType() != events.DecisionMade {
		t.Fatalf("count=%d last=%s", m.Count(), m.LastType())
	}
}

func TestModelBoundedEventBuffer(t *testing.T) {
	m := NewModel("")
	for i := 0; i < 600; i++ {
		tm, _ := m.Update(EventMsg{E: events.NewEvent("t", "p", uint64(i), events.HookStart, nil)})
		m = tm.(Model)
	}
	if m.Count() > maxEvents {
		t.Fatalf("buffer not bounded: %d", m.Count())
	}
}

func TestModelEmptyStateShowsHint(t *testing.T) {
	m := NewModel("127.0.0.1:9090")
	if !strings.Contains(m.View(), "waiting for decisions") {
		t.Fatalf("empty view lacks a hint: %q", m.View())
	}
	tm, _ := m.Update(EventMsg{E: events.NewEvent("t", "p", 1, events.RequestReceived, nil)})
	m = tm.(Model)
	if strings.Contains(m.View(), "waiting for decisions") {
		t.Fatal("hint should disappear once events arrive")
	}
}

func TestModelHandlesWindowSize(t *testing.T) {
	m := NewModel("127.0.0.1:9090")
	tm, _ := m.Update(tea.WindowSizeMsg{Width: 100, Height: 30})
	m = tm.(Model)
	if m.width != 100 || m.height != 30 {
		t.Fatalf("size = %dx%d", m.width, m.height)
	}
	if !strings.Contains(m.View(), "Eventos") {
		t.Fatal("dashboard should render its panels after a resize")
	}
}

func TestViewShowsPanelsAndFooter(t *testing.T) {
	m := NewModel("127.0.0.1:9090")
	tm, _ := m.Update(tea.WindowSizeMsg{Width: 100, Height: 30})
	m = tm.(Model)
	tm, _ = m.Update(EventMsg{E: events.NewEvent("t1", "pipeline", 1, events.RequestReceived, nil)})
	m = tm.(Model)

	view := m.View()
	for _, want := range []string{"Resumen", "Última decisión", "Eventos", "q: salir", "REQUEST_RECEIVED"} {
		if !strings.Contains(view, want) {
			t.Fatalf("dashboard missing %q in:\n%s", want, view)
		}
	}
}

func TestViewShowsLastDecision(t *testing.T) {
	m := NewModel("127.0.0.1:9090")
	bus := events.NewBus()
	ch, cancel := bus.Subscribe(4)
	defer cancel()
	em := events.NewEmitter(bus, "t1", "pipeline")
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})
	e := <-ch

	tm, _ := m.Update(EventMsg{E: e})
	m = tm.(Model)
	if !strings.Contains(m.View(), "code-edit") {
		t.Fatalf("last decision not rendered:\n%s", m.View())
	}
}

func TestClearOnCKey(t *testing.T) {
	m := NewModel("")
	tm, _ := m.Update(EventMsg{E: events.NewEvent("t", "p", 1, events.HookStart, nil)})
	m = tm.(Model)
	tm, _ = m.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("c")})
	m = tm.(Model)
	if m.Count() != 0 {
		t.Fatalf("expected cleared events, got %d", m.Count())
	}
}

func TestRenderDashboardSample(t *testing.T) {
	m := NewModel("127.0.0.1:9090")
	tm, _ := m.Update(tea.WindowSizeMsg{Width: 96, Height: 28})
	m = tm.(Model)
	bus := events.NewBus()
	em := events.NewEmitter(bus, "01HZTRACE0000000000000000A", "pipeline")
	ch, cancel := bus.Subscribe(16)
	defer cancel()
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.HookStart, events.HookStartPayload{Hook: "is-malicious"})
	em.Emit(events.Routed, events.RoutedPayload{Target: "code-edit", Reason: "keyword"})
	em.Emit(events.HookEnd, events.HookEndPayload{Hook: "jev-belay", Verdict: "allow", DurationMS: 3})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})
	for i := 0; i < 5; i++ {
		tm, _ = m.Update(EventMsg{E: <-ch})
		m = tm.(Model)
	}
	t.Log("\n" + m.View())
}

func TestModelShowsDashboardHint(t *testing.T) {
	m := NewModel("127.0.0.1:8080")
	if !strings.Contains(m.View(), "127.0.0.1:8080") {
		t.Fatalf("view does not mention the dashboard url: %q", m.View())
	}
}

func TestModelOpensDashboardOnBKey(t *testing.T) {
	m := NewModel("127.0.0.1:8080")
	_, cmd := m.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("b")})
	if cmd == nil {
		t.Fatal("expected a command to open the dashboard")
	}

	empty := NewModel("")
	_, cmd = empty.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("b")})
	if cmd != nil {
		t.Fatal("expected no command when there is no dashboard url")
	}
}

func TestQuitOnQKey(t *testing.T) {
	m := NewModel("")
	_, cmd := m.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("q")})
	if cmd == nil {
		t.Fatal("expected quit command")
	}
}

func TestBrowserCommandPerOS(t *testing.T) {
	name, args := browserCommand("windows", "http://x/")
	if name != "rundll32" || len(args) != 2 || args[1] != "http://x/" {
		t.Fatalf("windows: %s %v", name, args)
	}
	if name, _ := browserCommand("darwin", "http://x/"); name != "open" {
		t.Fatalf("darwin: %s", name)
	}
	if name, _ := browserCommand("linux", "http://x/"); name != "xdg-open" {
		t.Fatalf("linux: %s", name)
	}
}
