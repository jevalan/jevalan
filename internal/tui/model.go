package tui

import (
	"encoding/json"
	"fmt"
	"os/exec"
	"runtime"
	"strings"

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
	width        int
	height       int
}

// NewModel builds the dashboard model. dashboardURL is the web dashboard
// address (host:port); when set, pressing "b" opens it in the browser.
func NewModel(dashboardURL string) Model {
	return Model{status: "connecting…", dashboardURL: dashboardURL}
}

func (m Model) Init() tea.Cmd { return nil }

func (m Model) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		m.width = msg.Width
		m.height = msg.Height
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
		case "c":
			m.events = nil
		}
	}
	return m, nil
}

func (m Model) Count() int { return len(m.events) }

func (m Model) LastType() events.EventType {
	if len(m.events) == 0 {
		return ""
	}
	return m.events[len(m.events)-1].Type
}

var (
	boxStyle    = lipgloss.NewStyle().Border(lipgloss.RoundedBorder()).BorderForeground(lipgloss.Color("240")).Padding(0, 1)
	titleStyle  = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("39"))
	labelStyle  = lipgloss.NewStyle().Foreground(lipgloss.Color("245"))
	valueStyle  = lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("252"))
	footerStyle = lipgloss.NewStyle().Foreground(lipgloss.Color("241"))
)

func (m Model) View() string {
	w, h := m.width, m.height
	if w < 48 {
		w = 80
	}
	if h < 12 {
		h = 24
	}

	header := boxStyle.Width(w - 2).Render(
		titleStyle.Render("jevalon telemetry") + "  " + labelStyle.Render("proxy "+m.proxyLabel()) + "  " + m.statusText(),
	)

	half := (w - 2) / 2
	summary := boxStyle.Width(half - 1).Height(6).Render(titleStyle.Render("Resumen") + "\n" + m.summary())
	decision := boxStyle.Width(w - 3 - half).Height(6).Render(titleStyle.Render("Última decisión") + "\n" + m.lastDecision())

	body := lipgloss.JoinHorizontal(lipgloss.Top, summary, decision)

	eventsHeight := h - 9
	if eventsHeight < 3 {
		eventsHeight = 3
	}
	eventsPanel := boxStyle.Width(w - 2).Height(eventsHeight).Render(
		titleStyle.Render("Eventos") + "\n" + m.eventsList(w-6, eventsHeight),
	)

	footer := footerStyle.Render("q: salir   b: dashboard web   c: limpiar")

	return lipgloss.JoinVertical(lipgloss.Left, header, body, eventsPanel, footer)
}

func (m Model) proxyLabel() string {
	if m.dashboardURL == "" {
		return "—"
	}
	return m.dashboardURL
}

func (m Model) statusText() string {
	s := m.status
	if m.dashboardURL != "" {
		s += "  " + labelStyle.Render("(b: open http://"+m.dashboardURL+"/)")
	}
	return s
}

func (m Model) summary() string {
	counts := map[events.EventType]int{}
	traces := map[string]struct{}{}
	for _, e := range m.events {
		counts[e.Type]++
		traces[e.TraceID] = struct{}{}
	}
	line := func(k string, v any) string {
		return labelStyle.Render(fmt.Sprintf("%-12s", k)) + valueStyle.Render(fmt.Sprint(v))
	}
	rows := []string{
		line("eventos", len(m.events)),
		line("hooks", counts[events.HookStart]),
		line("traces", len(traces)),
	}
	rows = append(rows, line("errores", counts[events.Error]+counts[events.Lagged]))
	rows = append(rows, line("decisiones", counts[events.DecisionMade]))
	return strings.Join(rows, "\n")
}

func (m Model) lastDecision() string {
	for i := len(m.events) - 1; i >= 0; i-- {
		e := m.events[i]
		if e.Type != events.DecisionMade {
			continue
		}
		var p events.DecisionMadePayload
		if json.Unmarshal(e.Payload, &p) != nil {
			continue
		}
		stops := p.StopsAt
		if stops == "" {
			stops = "—"
		}
		route := p.Route
		if route == "" {
			route = "—"
		}
		return strings.Join([]string{
			labelStyle.Render("verdict   ") + verdictStyle(p.Verdict).Render(p.Verdict),
			labelStyle.Render("confidence") + valueStyle.Render(fmt.Sprintf(" %.2f", p.Confidence)),
			labelStyle.Render("ruta      ") + valueStyle.Render(route),
			labelStyle.Render("stops_at  ") + valueStyle.Render(stops),
		}, "\n")
	}
	return labelStyle.Render("sin decisiones todavía")
}

func (m Model) eventsList(width, height int) string {
	if width < 10 {
		width = 10
	}
	if len(m.events) == 0 {
		return footerStyle.Render("waiting for decisions… send one with `jevalon run \"...\"`")
	}
	lines := make([]string, 0, height)
	for _, e := range m.events {
		line := fmt.Sprintf("%-4d %s", e.Seq, typeStyle(e.Type).Render(fmt.Sprintf("%-18s", string(e.Type))))
		line += " " + footerStyle.Render(truncate(e.TraceID, 12))
		lines = append(lines, truncateVisible(line, width))
	}
	if len(lines) > height {
		lines = lines[len(lines)-height:]
	}
	return strings.Join(lines, "\n")
}

func verdictStyle(v string) lipgloss.Style {
	switch v {
	case "deny":
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("203"))
	case "allow":
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("84"))
	default:
		return lipgloss.NewStyle().Bold(true).Foreground(lipgloss.Color("214"))
	}
}

func typeStyle(t events.EventType) lipgloss.Style {
	switch t {
	case events.Error, events.Lagged:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("203"))
	case events.DecisionMade:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("84"))
	case events.Routed:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("214"))
	case events.RequestReceived:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("81"))
	case events.ConfidenceScore:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("177"))
	default:
		return lipgloss.NewStyle().Foreground(lipgloss.Color("110"))
	}
}

func truncate(s string, n int) string {
	if len(s) <= n {
		return s
	}
	return s[:n]
}

// truncateVisible clips a string to n display columns, ignoring ANSI escapes.
func truncateVisible(s string, n int) string {
	if lipgloss.Width(s) <= n {
		return s
	}
	var b strings.Builder
	visible := 0
	escaped := false
	for _, r := range s {
		if escaped {
			b.WriteRune(r)
			if r == 'm' {
				escaped = false
			}
			continue
		}
		if r == 0x1b {
			escaped = true
			b.WriteRune(r)
			continue
		}
		if visible >= n {
			break
		}
		b.WriteRune(r)
		visible++
	}
	b.WriteString("\x1b[0m")
	return b.String()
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
