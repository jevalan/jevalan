package app

import (
	"github.com/charmbracelet/bubbles/key"

	"github.com/jevalon/jevalon/internal/tui/screen"
)

type globalKeys struct {
	Next   key.Binding
	Prev   key.Binding
	Help   key.Binding
	Quit   key.Binding
	Reload key.Binding
}

func defaultKeys() globalKeys {
	return globalKeys{
		Next:   key.NewBinding(key.WithKeys("tab"), key.WithHelp("tab", "pantalla siguiente")),
		Prev:   key.NewBinding(key.WithKeys("shift+tab"), key.WithHelp("shift+tab", "pantalla anterior")),
		Help:   key.NewBinding(key.WithKeys("?"), key.WithHelp("?", "ayuda")),
		Quit:   key.NewBinding(key.WithKeys("q", "ctrl+c"), key.WithHelp("q", "salir")),
		Reload: key.NewBinding(key.WithKeys("ctrl+r"), key.WithHelp("ctrl+r", "recargar config")),
	}
}

func globalBindings(k globalKeys) []key.Binding {
	return []key.Binding{k.Next, k.Prev, k.Help, k.Quit, k.Reload}
}

type helpMap struct {
	short []key.Binding
	full  []key.Binding
}

func (h helpMap) ShortHelp() []key.Binding { return h.short }

func (h helpMap) FullHelp() [][]key.Binding { return [][]key.Binding{h.full} }

// helpKeys builds the help model's key map: the short form favours the active
// screen's keys (plus help and quit) so they are always visible, while the full
// form lists the global keys too.
func helpKeys(g globalKeys, s screen.Screen) helpMap {
	full := globalBindings(g)
	short := []key.Binding{}
	if s != nil {
		short = append(short, s.Keys()...)
		full = append(full, s.Keys()...)
	}
	short = append(short, g.Next)
	short = append(short, g.Help, g.Quit)
	return helpMap{short: short, full: full}
}
