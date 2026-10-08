package main

import (
	"context"
	"errors"
	"os"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/mattn/go-isatty"

	"github.com/jevalon/jevalon/internal/client"
	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
	"github.com/jevalon/jevalon/internal/tui/app"
	"github.com/jevalon/jevalon/internal/tui/screen"
	"github.com/jevalon/jevalon/internal/tui/screens/dashboard"
	topologyscreen "github.com/jevalon/jevalon/internal/tui/screens/topology"
	"github.com/jevalon/jevalon/internal/tui/theme"
)

// requireTTY guards the interactive TUI: without a terminal on stdin,
// bubbletea blocks forever waiting for input, which looks like a hang.
func requireTTY(isTTY bool) error {
	if !isTTY {
		return errors.New("jevalon tui needs an interactive terminal; use `jevalon run` or the web UI instead")
	}
	return nil
}

func isTerminal() bool {
	return isatty.IsTerminal(os.Stdin.Fd()) || isatty.IsCygwinTerminal(os.Stdin.Fd())
}

func cmdTUI(ctx context.Context) error {
	if err := requireTTY(isTerminal()); err != nil {
		return err
	}
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}

	bus := events.NewBus()
	h, err := daemon.Resolve(ctx, cfg, bus)
	if err != nil {
		return err
	}
	defer h.Stop()

	st := store.New(store.DefaultCapacity)
	go func() { _ = client.Stream(ctx, h.Addr(), st) }()

	screenCtx := app.NewContext(st, h, theme.Default(), func() (daemon.Handle, error) {
		next, err := config.Load(configPath())
		if err != nil {
			return nil, err
		}
		return daemon.Resolve(ctx, next, bus)
	})
	prog := app.New(app.Options{
		Context:    screenCtx,
		Screens:    []screen.Screen{dashboard.New(), topologyscreen.New()},
		LoadConfig: func() (config.Config, error) { return config.Load(configPath()) },
		Reload:     func(c config.Config) error { return h.Reload(c) },
		Probe:      func() bool { return daemon.Probe(ctx, h.Addr()) },
	})

	_, err = tea.NewProgram(prog, tea.WithAltScreen()).Run()
	return err
}
