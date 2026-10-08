package topology

import (
	"time"

	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/jevalon/jevalon/internal/events"
	core "github.com/jevalon/jevalon/internal/topology"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
	"github.com/jevalon/jevalon/internal/tui/widget"
)

type Screen struct {
	ctx      screen.Context
	graph    core.Graph
	lastID   string
	clearKey key.Binding
}

func New() *Screen {
	return &Screen{
		graph:    core.DefaultGraph(),
		clearKey: key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar paquetes")),
	}
}

func (s *Screen) ID() string                      { return "topology" }
func (s *Screen) Title() string                   { return "Topología" }
func (s *Screen) Keys() []key.Binding             { return []key.Binding{s.clearKey} }
func (s *Screen) Graph() core.Graph               { return s.graph }
func (s *Screen) Init(ctx screen.Context) tea.Cmd { s.ctx = ctx; return nil }

func (s *Screen) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.KeyMsg:
		if key.Matches(msg, s.clearKey) {
			s.graph.Packets = nil
			return s, nil
		}
	case screen.StoreChangedMsg:
		s.ingest()
		return s, s.tick()
	case screen.TickMsg:
		s.graph = core.Reduce(s.graph, events.Event{}, time.Now())
		return s, s.tick()
	}
	return s, nil
}

func (s *Screen) ingest() {
	if s.ctx == nil || s.ctx.Store() == nil {
		return
	}
	events := s.ctx.Store().Events()
	if len(events) == 0 {
		s.graph = core.DefaultGraph()
		s.lastID = ""
		return
	}
	start := 0
	if s.lastID != "" {
		found := false
		for i, e := range events {
			if e.ID == s.lastID {
				start, found = i+1, true
				break
			}
		}
		if !found {
			s.graph = core.DefaultGraph()
		}
	}
	for _, e := range events[start:] {
		s.graph = core.Reduce(s.graph, e, time.Now())
	}
	s.lastID = events[len(events)-1].ID
}

func (s *Screen) tick() tea.Cmd {
	if len(s.graph.Packets) == 0 {
		return nil
	}
	return tea.Tick(screen.Frame, func(time.Time) tea.Msg { return screen.TickMsg{} })
}

func (s *Screen) View(width, height int) string {
	return widget.Panel(s.th(), "Topología", widget.DrawTopology(s.th(), s.graph, width-4, height-3), width-2, height-2)
}

func (s *Screen) th() theme.Theme {
	if s.ctx != nil {
		return s.ctx.Theme()
	}
	return theme.Default()
}
