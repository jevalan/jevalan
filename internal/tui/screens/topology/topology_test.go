package topology

import (
	"strings"
	"testing"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func TestScreenIngestsAndClearsPackets(t *testing.T) {
	st := store.New(10)
	s := New()
	s.Init(app.NewContext(st, nil, theme.Default(), nil))
	if !strings.Contains(s.View(80, 24), "Topología") {
		t.Fatal("topology screen title missing")
	}
	st.Add(events.NewEvent("t1", "pipeline", 1, events.EngineRequest, events.EngineRequestPayload{Engine: "laya", Hook: "h"}))
	s.Update(app.StoreChangedMsg{})
	if got := len(s.Graph().Packets); got != 2 {
		t.Fatalf("packets = %d, want 2", got)
	}
	s.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune{'c'}})
	if got := len(s.Graph().Packets); got != 0 {
		t.Fatalf("packets after clear = %d, want 0", got)
	}
}
