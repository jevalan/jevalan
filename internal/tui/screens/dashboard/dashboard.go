package dashboard

import (
	"fmt"
	"strings"

	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
	"github.com/jevalon/jevalon/internal/tui/widget"
)

type Dashboard struct {
	ctx        screen.Context
	width      int
	height     int
	clearKey   key.Binding
	browserKey key.Binding
	startKey   key.Binding
	stopKey    key.Binding
}

func New() *Dashboard {
	return &Dashboard{
		clearKey:   key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar")),
		browserKey: key.NewBinding(key.WithKeys("b"), key.WithHelp("b", "dashboard web")),
		startKey:   key.NewBinding(key.WithKeys("s"), key.WithHelp("s", "arrancar proxy")),
		stopKey:    key.NewBinding(key.WithKeys("x"), key.WithHelp("x", "parar proxy")),
	}
}

func (d *Dashboard) ID() string    { return "dashboard" }
func (d *Dashboard) Title() string { return "Dashboard" }

func (d *Dashboard) Init(ctx screen.Context) tea.Cmd {
	d.ctx = ctx
	return nil
}

func (d *Dashboard) Keys() []key.Binding {
	return []key.Binding{d.clearKey, d.browserKey, d.startKey, d.stopKey}
}

func (d *Dashboard) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		d.width, d.height = msg.Width, msg.Height
	case tea.KeyMsg:
		switch {
		case key.Matches(msg, d.clearKey):
			if d.ctx != nil && d.ctx.Store() != nil {
				d.ctx.Store().Clear()
			}
		case key.Matches(msg, d.startKey):
			if d.ctx != nil {
				return d, d.ctx.ControlDaemon(screen.ActionStart)
			}
		case key.Matches(msg, d.stopKey):
			if d.ctx != nil {
				return d, d.ctx.ControlDaemon(screen.ActionStop)
			}
		case key.Matches(msg, d.browserKey):
			if d.ctx != nil && d.ctx.Daemon() != nil {
				addr := d.ctx.Daemon().Addr()
				return d, func() tea.Msg {
					openBrowser("http://" + addr + "/")
					return nil
				}
			}
		}
	}
	return d, nil
}

func (d *Dashboard) View(width, height int) string {
	if width < 48 {
		width = 80
	}
	if height < 8 {
		height = 20
	}
	snap := d.snapshot()

	half := (width - 2) / 2
	summary := widget.Panel(d.th(), "Resumen", summaryBody(d.th(), snap), half-1, 6)
	decision := widget.Panel(d.th(), "Última decisión", decisionBody(d.th(), snap), width-3-half, 6)
	rows := lipgloss.JoinHorizontal(lipgloss.Top, summary, decision)

	eventsHeight := height - 7
	if eventsHeight < 3 {
		eventsHeight = 3
	}
	eventsPanel := widget.Panel(d.th(), "Eventos", d.eventsBody(width-6, eventsHeight), width-2, eventsHeight)
	return lipgloss.JoinVertical(lipgloss.Left, rows, eventsPanel)
}

func (d *Dashboard) th() theme.Theme {
	if d.ctx != nil {
		return d.ctx.Theme()
	}
	return theme.Default()
}

func (d *Dashboard) snapshot() store.Snapshot {
	if d.ctx == nil || d.ctx.Store() == nil {
		return store.Snapshot{}
	}
	return d.ctx.Store().Snapshot()
}

func summaryBody(th theme.Theme, snap store.Snapshot) string {
	line := func(k string, v any) string {
		return th.Label.Render(fmt.Sprintf("%-12s", k)) + th.Value.Render(fmt.Sprint(v))
	}
	return strings.Join([]string{
		line("eventos", snap.Total),
		line("hooks", snap.Hooks),
		line("motor", snap.EngineCalls),
		line("traces", snap.Traces),
		line("errores", snap.Errors),
		line("decisiones", snap.Decisions),
	}, "\n")
}

func decisionBody(th theme.Theme, snap store.Snapshot) string {
	if snap.Last == nil {
		return th.Label.Render("sin decisiones todavía")
	}
	stops := snap.Last.StopsAt
	if stops == "" {
		stops = "—"
	}
	route := snap.Last.Route
	if route == "" {
		route = "—"
	}
	return strings.Join([]string{
		th.Label.Render("verdict   ") + verdictStyle(snap.Last.Verdict).Render(snap.Last.Verdict),
		th.Label.Render("confidence") + th.Value.Render(fmt.Sprintf(" %.2f", snap.Last.Confidence)),
		th.Label.Render("ruta      ") + th.Value.Render(route),
		th.Label.Render("stops_at  ") + th.Value.Render(stops),
	}, "\n")
}

func (d *Dashboard) eventsBody(width, height int) string {
	if width < 10 {
		width = 10
	}
	if d.ctx == nil || d.ctx.Store() == nil {
		return ""
	}
	evs := d.ctx.Store().Events()
	if len(evs) == 0 {
		return d.th().Footer.Render(`waiting for decisions… send one with ` + "`jevalon run \"...\"`")
	}
	lines := make([]string, 0, height)
	for _, e := range evs {
		line := fmt.Sprintf("%-4d %s", e.Seq, typeStyle(e.Type).Render(fmt.Sprintf("%-18s", string(e.Type))))
		line += " " + d.th().Footer.Render(truncate(e.TraceID, 12))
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
