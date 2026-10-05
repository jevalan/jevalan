package main

import (
	"context"
	"encoding/json"
	"time"

	tea "github.com/charmbracelet/bubbletea"
	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/tui"
)

func cmdTUI(ctx context.Context) error {
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}
	bus := events.NewBus()
	addr, stop, err := startServer(ctx, bus, cfg, cfg.Server.Addr)
	if err != nil {
		return err
	}
	defer stop()

	p := tea.NewProgram(tui.NewModel())
	go subscribeEvents(ctx, addr, p)

	_, err = p.Run()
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
