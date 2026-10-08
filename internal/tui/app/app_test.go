package app

import (
	"testing"

	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type fakeScreen struct {
	id   string
	keys []key.Binding
	last tea.Msg
}

func (f *fakeScreen) ID() string    { return f.id }
func (f *fakeScreen) Title() string { return "Fake " + f.id }
func (f *fakeScreen) Init(_ screen.Context) tea.Cmd {
	return nil
}
func (f *fakeScreen) Keys() []key.Binding { return f.keys }
func (f *fakeScreen) View(w, h int) string {
	return "view:" + f.id
}
func (f *fakeScreen) Update(msg tea.Msg) (screen.Screen, tea.Cmd) {
	f.last = msg
	return f, nil
}

func newApp(screens ...screen.Screen) *App {
	return New(Options{Screens: screens})
}

func TestRouterCyclesScreens(t *testing.T) {
	a := newApp(&fakeScreen{id: "a"}, &fakeScreen{id: "b"})
	if a.active().ID() != "a" {
		t.Fatalf("active = %s", a.active().ID())
	}
	a.Update(tea.KeyMsg{Type: tea.KeyTab})
	if a.active().ID() != "b" {
		t.Fatalf("after tab = %s", a.active().ID())
	}
	a.Update(tea.KeyMsg{Type: tea.KeyTab})
	if a.active().ID() != "a" {
		t.Fatalf("wrap = %s", a.active().ID())
	}
}

func TestNavigationRefreshesNewScreen(t *testing.T) {
	first, second := &fakeScreen{id: "first"}, &fakeScreen{id: "second"}
	a := newApp(first, second)
	_, cmd := a.Update(tea.KeyMsg{Type: tea.KeyTab})
	if cmd == nil {
		t.Fatal("navigation should schedule a screen refresh")
	}
	msg := cmd()
	a.Update(msg)
	if _, ok := second.last.(StoreChangedMsg); !ok {
		t.Fatalf("new screen received %T, want StoreChangedMsg", second.last)
	}
}

func TestDirectNavigationByNumber(t *testing.T) {
	a := newApp(&fakeScreen{id: "a"}, &fakeScreen{id: "b"})
	a.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("2")})
	if a.active().ID() != "b" {
		t.Fatalf("active = %s", a.active().ID())
	}
}

func TestHelpIncludesGlobalAndScreenKeys(t *testing.T) {
	scr := &fakeScreen{id: "a", keys: []key.Binding{key.NewBinding(key.WithKeys("c"), key.WithHelp("c", "limpiar"))}}
	a := newApp(scr)
	view := a.View()
	if !contains(view, "limpiar") || !contains(view, "pantalla siguiente") || !contains(view, "salir") {
		t.Fatalf("help missing keys:\n%s", view)
	}
}

func TestScreenKeysAreNotConsumedGlobally(t *testing.T) {
	scr := &fakeScreen{id: "a", keys: []key.Binding{key.NewBinding(key.WithKeys("c"))}}
	a := newApp(scr)
	a.Update(tea.KeyMsg{Type: tea.KeyRunes, Runes: []rune("c")})
	if scr.last == nil {
		t.Fatal("screen key not delegated to the active screen")
	}
}

type fakeHandle struct {
	addr  string
	stops int
}

func (f *fakeHandle) Addr() string                 { return f.addr }
func (f *fakeHandle) Stop()                        { f.stops++ }
func (f *fakeHandle) Reload(_ config.Config) error { return nil }

func TestContextStartsAndStopsDaemon(t *testing.T) {
	st := store.New(10)
	h := &fakeHandle{addr: "127.0.0.1:1234"}
	ctx := NewContext(st, nil, theme.Default(), func() (daemon.Handle, error) { return h, nil })

	msg := ctx.ControlDaemon(screen.ActionStart)()
	status, ok := msg.(DaemonStatusMsg)
	if !ok || !status.Up || status.Addr != "127.0.0.1:1234" {
		t.Fatalf("start msg = %#v", msg)
	}
	if ctx.Daemon().Addr() != "127.0.0.1:1234" {
		t.Fatal("started handle not adopted")
	}

	msg = ctx.ControlDaemon(screen.ActionStop)()
	if status, ok := msg.(DaemonStatusMsg); !ok || status.Up {
		t.Fatalf("stop msg = %#v", msg)
	}
	if h.stops != 1 {
		t.Fatalf("stop not called: %d", h.stops)
	}
}

func TestContextExposesStore(t *testing.T) {
	th := theme.Default()
	st := store.New(10)
	ctx := NewContext(st, nil, th, nil)
	if ctx.Store() != st {
		t.Fatal("store mismatch")
	}
}

func contains(h, n string) bool {
	for i := 0; i+len(n) <= len(h); i++ {
		if h[i:i+len(n)] == n {
			return true
		}
	}
	return false
}
