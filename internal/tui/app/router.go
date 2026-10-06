package app

import (
	tea "github.com/charmbracelet/bubbletea"

	"github.com/jevalon/jevalon/internal/tui/screen"
)

type router struct {
	screens []screen.Screen
	index   int
}

func newRouter(screens []screen.Screen) *router {
	return &router{screens: screens}
}

func (r *router) active() screen.Screen {
	if len(r.screens) == 0 {
		return nil
	}
	return r.screens[r.index]
}

func (r *router) next() {
	if len(r.screens) > 0 {
		r.index = (r.index + 1) % len(r.screens)
	}
}

func (r *router) prev() {
	if len(r.screens) > 0 {
		r.index = (r.index - 1 + len(r.screens)) % len(r.screens)
	}
}

func (r *router) gotoID(id string) {
	for i, s := range r.screens {
		if s.ID() == id {
			r.index = i
			return
		}
	}
}

func (r *router) gotoIndex(i int) {
	if i >= 0 && i < len(r.screens) {
		r.index = i
	}
}

func (r *router) update(msg tea.Msg) tea.Cmd {
	s := r.active()
	if s == nil {
		return nil
	}
	next, cmd := s.Update(msg)
	r.screens[r.index] = next
	return cmd
}
