package tui

import (
	"fmt"
	"os/exec"
	"runtime"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"
	"github.com/jevalon/jevalon/internal/events"
)

const maxEvents = 500

type EventMsg struct{ E events.Event }
type StatusMsg struct{ Text string }

type Model struct {
	events       []events.Event
	status       string
	dashboardURL string
}

// NewModel builds the dashboard model. dashboardURL is the web dashboard
// address (host:port); when set, pressing "b" opens it in the browser.
func NewModel(dashboardURL string) Model {
	return Model{status: "connecting…", dashboardURL: dashboardURL}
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
		switch msg.String() {
		case "q", "ctrl+c":
			return m, tea.Quit
		case "b":
			if m.dashboardURL != "" {
				return m, openDashboardCmd(m.dashboardURL)
			}
		}
	}
	return m, nil
}

func (m Model) View() string {
	header := lipgloss.NewStyle().Bold(true).Render("jevalon telemetry")
	hint := ""
	if m.dashboardURL != "" {
		hint = fmt.Sprintf("  (b: open http://%s/)", m.dashboardURL)
	}
	out := header + hint + "\n" + m.status + "\n\n"
	if len(m.events) == 0 {
		out += "waiting for decisions… send one with `jevalon run \"...\"`\n"
		return out
	}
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

func openDashboardCmd(hostPort string) tea.Cmd {
	return func() tea.Msg {
		openBrowser("http://" + hostPort + "/")
		return StatusMsg{Text: "opened http://" + hostPort + "/ in the browser"}
	}
}

// browserCommand returns the command used to open url on the given OS.
func browserCommand(goos, url string) (string, []string) {
	switch goos {
	case "windows":
		return "rundll32", []string{"url.dll,FileProtocolHandler", url}
	case "darwin":
		return "open", []string{url}
	default:
		return "xdg-open", []string{url}
	}
}

func openBrowser(url string) {
	name, args := browserCommand(runtime.GOOS, url)
	_ = exec.Command(name, args...).Start()
}
