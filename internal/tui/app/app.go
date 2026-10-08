package app

import (
	"strconv"
	"sync"
	"time"

	"github.com/charmbracelet/bubbles/help"
	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"
	"github.com/charmbracelet/lipgloss"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type StoreChangedMsg = screen.StoreChangedMsg

type DaemonStatusMsg = screen.DaemonStatusMsg

type ScreenChangedMsg struct{}

type TickMsg = screen.TickMsg

const pollInterval = 2 * time.Second

type Options struct {
	Context    screen.Context
	Screens    []screen.Screen
	LoadConfig func() (config.Config, error)
	Reload     func(config.Config) error
	Probe      func() bool
}

type App struct {
	ctx        screen.Context
	router     *router
	keys       globalKeys
	help       help.Model
	width      int
	height     int
	showHelp   bool
	addr       string
	up         bool
	storeSub   <-chan struct{}
	stopSub    func()
	loadConfig func() (config.Config, error)
	reload     func(config.Config) error
	probe      func() bool
}

func New(opts Options) *App {
	a := &App{
		ctx:        opts.Context,
		router:     newRouter(opts.Screens),
		keys:       defaultKeys(),
		help:       help.New(),
		loadConfig: opts.LoadConfig,
		reload:     opts.Reload,
		probe:      opts.Probe,
	}
	if c, ok := opts.Context.(*appContext); ok {
		c.app = a
	}
	return a
}

func (a *App) active() screen.Screen { return a.router.active() }

func (a *App) Init() tea.Cmd {
	if a.ctx != nil && a.ctx.Store() != nil && a.storeSub == nil {
		a.storeSub, a.stopSub = a.ctx.Store().Subscribe()
	}
	cmds := []tea.Cmd{tickCmd(), waitStoreCmd(a.storeSub)}
	for _, s := range a.router.screens {
		if cmd := s.Init(a.ctx); cmd != nil {
			cmds = append(cmds, cmd)
		}
	}
	return tea.Batch(cmds...)
}

func (a *App) Update(msg tea.Msg) (tea.Model, tea.Cmd) {
	switch msg := msg.(type) {
	case tea.WindowSizeMsg:
		a.width, a.height = msg.Width, msg.Height
		a.help.Width = msg.Width
		return a, a.router.update(msg)
	case StoreChangedMsg:
		return a, tea.Batch(a.router.update(msg), waitStoreCmd(a.storeSub))
	case DaemonStatusMsg:
		a.addr, a.up = msg.Addr, msg.Up
		return a, a.router.update(msg)
	case ScreenChangedMsg:
		return a, a.router.update(StoreChangedMsg{})
	case TickMsg:
		return a, tea.Batch(a.router.update(msg), a.pollCmd(), tickCmd())
	case tea.KeyMsg:
		if cmd, handled := a.handleGlobalKey(msg); handled {
			return a, cmd
		}
		return a, a.router.update(msg)
	}
	return a, a.router.update(msg)
}

func (a *App) handleGlobalKey(msg tea.KeyMsg) (tea.Cmd, bool) {
	switch {
	case keyMatches(a.keys.Next, msg):
		a.router.next()
		return func() tea.Msg { return ScreenChangedMsg{} }, true
	case keyMatches(a.keys.Prev, msg):
		a.router.prev()
		return func() tea.Msg { return ScreenChangedMsg{} }, true
	case keyMatches(a.keys.Quit, msg):
		return tea.Quit, true
	case keyMatches(a.keys.Help, msg):
		a.showHelp = !a.showHelp
		return nil, true
	case keyMatches(a.keys.Reload, msg):
		return a.reloadCmd(), true
	}
	if msg.Type == tea.KeyRunes && len(msg.Runes) == 1 {
		if n, err := strconv.Atoi(string(msg.Runes)); err == nil && n >= 1 {
			a.router.gotoIndex(n - 1)
			return func() tea.Msg { return ScreenChangedMsg{} }, true
		}
	}
	return nil, false
}

func (a *App) reloadCmd() tea.Cmd {
	load := a.loadConfig
	reload := a.reload
	return func() tea.Msg {
		if load == nil || reload == nil {
			return nil
		}
		cfg, err := load()
		if err != nil {
			return nil
		}
		if err := reload(cfg); err != nil {
			return nil
		}
		return nil
	}
}

func (a *App) pollCmd() tea.Cmd {
	probe := a.probe
	addr := ""
	if a.ctx != nil && a.ctx.Daemon() != nil {
		addr = a.ctx.Daemon().Addr()
	}
	return func() tea.Msg {
		up := false
		if probe != nil {
			up = probe()
		}
		return DaemonStatusMsg{Addr: addr, Up: up}
	}
}

func (a *App) View() string {
	w, h := a.width, a.height
	if w < 48 {
		w = 80
	}
	if h < 12 {
		h = 24
	}
	header := a.header(w)
	body := ""
	if s := a.active(); s != nil {
		body = s.View(w, h-4)
	}
	footer := a.footer(w)
	return lipgloss.JoinVertical(lipgloss.Left, header, body, footer)
}

func (a *App) header(w int) string {
	th := a.theme()
	state := th.Err.Render("down")
	if a.up {
		state = th.OK.Render("up")
	}
	title := th.Title.Render("jevalon")
	return th.Box.Width(w - 2).Render(title + "  proxy " + state + "  " + th.Label.Render(a.addr))
}

func (a *App) footer(w int) string {
	a.help.Width = w
	a.help.ShowAll = a.showHelp
	return a.help.View(helpKeys(a.keys, a.active()))
}

func (a *App) theme() theme.Theme {
	if a.ctx != nil {
		return a.ctx.Theme()
	}
	return theme.Default()
}

func tickCmd() tea.Cmd {
	return tea.Tick(pollInterval, func(time.Time) tea.Msg { return TickMsg{} })
}

func waitStoreCmd(ch <-chan struct{}) tea.Cmd {
	if ch == nil {
		return nil
	}
	return func() tea.Msg {
		<-ch
		return StoreChangedMsg{}
	}
}

func keyMatches(b key.Binding, m tea.KeyMsg) bool { return key.Matches(m, b) }

// appContext is the concrete screen.Context handed to every screen.
type appContext struct {
	mu     sync.Mutex
	store  *store.Store
	daemon daemon.Handle
	theme  theme.Theme
	app    *App
	start  func() (daemon.Handle, error)
}

func NewContext(s *store.Store, d daemon.Handle, th theme.Theme, start func() (daemon.Handle, error)) screen.Context {
	return &appContext{store: s, daemon: d, theme: th, start: start}
}

func (c *appContext) Store() *store.Store { return c.store }

func (c *appContext) Daemon() daemon.Handle {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.daemon
}

func (c *appContext) Theme() theme.Theme { return c.theme }

func (c *appContext) GoTo(id string) tea.Cmd {
	return func() tea.Msg {
		if c.app != nil {
			c.app.router.gotoID(id)
		}
		return ScreenChangedMsg{}
	}
}

func (c *appContext) ControlDaemon(action screen.Action) tea.Cmd {
	return func() tea.Msg {
		c.mu.Lock()
		defer c.mu.Unlock()

		switch action {
		case screen.ActionStart:
			if c.start == nil {
				return DaemonStatusMsg{}
			}
			h, err := c.start()
			if err != nil {
				return DaemonStatusMsg{}
			}
			c.daemon = h
			return DaemonStatusMsg{Addr: h.Addr(), Up: true}
		case screen.ActionStop:
			if c.daemon == nil {
				return DaemonStatusMsg{}
			}
			addr := c.daemon.Addr()
			c.daemon.Stop()
			c.daemon = nil
			return DaemonStatusMsg{Addr: addr, Up: false}
		}
		if c.daemon == nil {
			return DaemonStatusMsg{}
		}
		return DaemonStatusMsg{Addr: c.daemon.Addr(), Up: true}
	}
}
