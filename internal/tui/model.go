package tui

import (
	"fmt"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
	"github.com/jevalon/jevalon/internal/events"
)

const maxEvents = 500

type EventMsg struct{ E events.Event }
type StatusMsg struct{ Text string }

type Model struct {
	events []events.Event
	status string
}

func NewModel() Model {
	return Model{status: "connecting…"}
}

func (m Model) Init() tea.Cmd { return nil }

func (m Model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case EventMsg:
		m.events = append(m.events, msg.E)
		if len(m.events) > maxEvents {
			m.events = m.events[len(m.events)-maxEvents:]
		}
	case StatusMsg:
		m.status = msg.Text
	case tea.KeyMsg:
		if msg.String() == "q" || msg.String() == "ctrl+c" {
			return m, tea.Quit
		}
	}
	return m, nil
}

func (m Model) View() string {
	header := lipgloss.NewStyle().Bold(true).Render("jevalon telemetry")
	out := header + "\n" + m.status + "\n\n"
	for _, e := range m.events {
		out += fmt.Sprintf("%-4d %-18s %s\n", e.Seq, e.Type, e.TraceID)
	}
	return out
}

func (m Model) Count() int { return len(m.events) }

func (m Model) LastType() events.EventType {
	if len(m.events) == 0 {
		return ""
	}
	return m.events[len(m.events)-1].Type
}
