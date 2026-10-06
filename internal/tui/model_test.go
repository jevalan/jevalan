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
