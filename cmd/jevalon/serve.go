package main

import (
	"context"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
)

// startDaemon resolves (attach or start) the daemon for this process.
func startDaemon(ctx context.Context, bus *events.Bus, cfg config.Config) (daemon.Handle, error) {
	return daemon.Resolve(ctx, cfg, bus)
}
