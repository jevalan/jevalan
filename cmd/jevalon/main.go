package main

import (
	"context"
	"fmt"
	"os"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/oklog/ulid/v2"
)

const version = "0.1.0"

func main() {
	if err := config.LoadDotEnv(".env"); err != nil {
		fmt.Fprintln(os.Stderr, "load .env:", err)
		os.Exit(1)
	}
	if len(os.Args) < 2 {
		usage()
		os.Exit(1)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	switch os.Args[1] {
	case "serve":
		if err := cmdServe(ctx); err != nil {
			fmt.Fprintln(os.Stderr, "error:", err)
			os.Exit(1)
		}
	case "mock":
		if err := cmdMock(os.Args[2:]); err != nil {
			fmt.Fprintln(os.Stderr, "error:", err)
			os.Exit(1)
		}
	case "simulate":
		if len(os.Args) > 3 {
			fmt.Fprintln(os.Stderr, "usage: jevalon simulate [addr]")
			os.Exit(1)
		}
		if err := cmdSimulate(ctx, os.Args[2:]); err != nil {
			fmt.Fprintln(os.Stderr, "error:", err)
			os.Exit(1)
		}
	case "run":
		if len(os.Args) < 3 {
			fmt.Fprintln(os.Stderr, `usage: jevalon run "<prompt>"`)
			os.Exit(1)
		}
		if err := cmdRun(ctx, os.Args[2]); err != nil {
			fmt.Fprintln(os.Stderr, "error:", err)
			os.Exit(1)
		}
	case "tui":
		if err := cmdTUI(ctx); err != nil {
			fmt.Fprintln(os.Stderr, "error:", err)
			os.Exit(1)
		}
	case "version":
		fmt.Println("jevalon", version)
	default:
		usage()
		os.Exit(1)
	}
}

func usage() {
	fmt.Fprintln(os.Stderr, "usage: jevalon <serve|run|tui|mock|simulate|version>")
}

func cmdServe(ctx context.Context) error {
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}
	bus := events.NewBus()
	h, err := startDaemon(ctx, bus, cfg)
	if err != nil {
		return err
	}
	defer h.Stop()
	fmt.Println("jevalon listening on", h.Addr())
	<-ctx.Done()
	return nil
}

func cmdRun(ctx context.Context, prompt string) error {
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}
	h, err := startDaemon(ctx, events.NewBus(), cfg)
	if err != nil {
		return err
	}
	defer h.Stop()

	traceID := ulid.Make().String()
	eventsCtx, cancelEvents := context.WithCancel(ctx)
	go streamEvents(eventsCtx, h.Addr(), traceID)

	resp, err := sendDecide(ctx, h.Addr(), prompt, traceID)
	if err != nil {
		cancelEvents()
		return err
	}
	fmt.Printf("trace=%s verdict=%s confidence=%.2f", resp.TraceID, resp.Verdict, resp.Confidence)
	if resp.Route != "" {
		fmt.Printf(" route=%s", resp.Route)
	}
	fmt.Println()
	cancelEvents()
	return nil
}

func configPath() string {
	if p := os.Getenv("JEVALON_CONFIG"); p != "" {
		return p
	}
	return ""
}
