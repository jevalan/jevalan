package main

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"time"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/tui"
	"github.com/mattn/go-isatty"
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

	if probeDaemon(ctx, cfg.Server.Addr) {
		// A daemon already serves on the configured address; attach to it so
		// the TUI observes the real telemetry instead of an isolated one.
		return runTUI(ctx, cfg.Server.Addr)
	}

	bus := events.NewBus()
	addr, stop, err := startServer(ctx, bus, cfg, cfg.Server.Addr)
	if err != nil {
		return err
	}
	defer stop()
	return runTUI(ctx, addr)
}

func runTUI(ctx context.Context, addr string) error {
	p := tea.NewProgram(tui.NewModel(addr))
	go subscribeEvents(ctx, addr, p)

	_, err := p.Run()
	return err
}

func subscribeEvents(ctx context.Context, addr string, p *tea.Program) {
	wsURL := "ws://" + addr + "/events"
	c, _, err := websocket.Dial(ctx, wsURL, nil)
	if err != nil {
		p.Send(tui.StatusMsg{Text: "ws error: " + err.Error()})
		return
	}
	defer c.Close(websocket.StatusNormalClosure, "")
	p.Send(tui.StatusMsg{Text: "connected to " + addr})
	for {
		rctx, cancel := context.WithTimeout(ctx, 30*time.Second)
		_, data, err := c.Read(rctx)
		cancel()
		if err != nil {
			p.Send(tui.StatusMsg{Text: "disconnected"})
			return
		}
		var e events.Event
		if json.Unmarshal(data, &e) != nil {
			continue
		}
		p.Send(tui.EventMsg{E: e})
	}
}
