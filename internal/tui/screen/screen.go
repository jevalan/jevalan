package screen

import (
	"github.com/charmbracelet/bubbles/key"
	tea "github.com/charmbracelet/bubbletea"
	"time"

	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

type Action int

const (
	ActionStart Action = iota
	ActionStop
)

type Context interface {
	Store() *store.Store
	Daemon() daemon.Handle
	Theme() theme.Theme
	GoTo(id string) tea.Cmd
	ControlDaemon(a Action) tea.Cmd
}

type Screen interface {
	ID() string
	Title() string
	Init(ctx Context) tea.Cmd
	Update(msg tea.Msg) (Screen, tea.Cmd)
	View(width, height int) string
	Keys() []key.Binding
}

type StoreChangedMsg struct{}
type TickMsg struct{}
type DaemonStatusMsg struct {
	Addr string
	Up   bool
}

const Frame = 33 * time.Millisecond
