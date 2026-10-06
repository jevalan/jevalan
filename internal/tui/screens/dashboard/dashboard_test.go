package dashboard

import (
	"strings"
	"testing"

	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

func newScreen(t *testing.T, st *store.Store) (*Dashboard, screen.Context) {
	t.Helper()
	d := New()
	ctx := app.NewContext(st, nil, theme.Default(), nil)
	d.Init(ctx)
	return d, ctx
}

func TestDashboardRendersStoreSnapshot(t *testing.T) {
	st := store.New(50)
	em := events.NewEmitter(st, "t1", "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})

	d, _ := newScreen(t, st)
	view := d.View(96, 24)
	for _, want := range []string{"Resumen", "Última decisión", "code-edit", "Eventos"} {
		if !strings.Contains(view, want) {
			t.Fatalf("view missing %q:\n%s", want, view)
		}
	}
}

func TestDashboardEmptyState(t *testing.T) {
	st := store.New(10)
	d, _ := newScreen(t, st)
	if !strings.Contains(d.View(96, 24), "waiting for decisions") {
		t.Fatal("empty state hint missing")
	}
}

func TestDashboardClearKeyEmptiesStore(t *testing.T) {
	st := store.New(10)
	st.Add(events.NewEvent("t", "p", 1, events.HookStart, nil))
	d, _ := newScreen(t, st)

	next, _ := d.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("c")})
	d = next.(*Dashboard)
	if len(st.Events()) != 0 {
		t.Fatalf("store not cleared: %d", len(st.Events()))
	}
}

func TestDashboardReloadsOnWindowSize(t *testing.T) {
	st := store.New(10)
	d, _ := newScreen(t, st)
	next, _ := d.Update(tea.WindowSizeMsg{Width: 120, Height: 40})
	d = next.(*Dashboard)
	if !strings.Contains(d.View(120, 40), "Eventos") {
		t.Fatal("dashboard should render after resize")
	}
}

func TestDashboardDeclaresItsKeys(t *testing.T) {
	d := New()
	if len(d.Keys()) == 0 {
		t.Fatal("dashboard must declare its keys for the help footer")
	}
}

func TestRenderDashboardSample(t *testing.T) {
	st := store.New(50)
	em := events.NewEmitter(st, "01HZTRACE0000000000000000A", "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: "/v1/decide", Client: "cli"})
	em.Emit(events.HookStart, events.HookStartPayload{Hook: "is-malicious"})
	em.Emit(events.Routed, events.RoutedPayload{Target: "code-edit", Reason: "keyword"})
	em.Emit(events.HookEnd, events.HookEndPayload{Hook: "jev-belay", Verdict: "allow", DurationMS: 3})
	em.Emit(events.DecisionMade, events.DecisionMadePayload{Verdict: "allow", Confidence: 0.85, Route: "code-edit"})

	d, _ := newScreen(t, st)
	t.Log("\n" + d.View(96, 24))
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
