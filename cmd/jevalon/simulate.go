package main

import (
	"context"
	"fmt"
	"math/rand/v2"
	"os"
	"os/signal"
	"sync"
	"sync/atomic"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/oklog/ulid/v2"
)

var agentQuestions = []string{
	"Hi, can you help me understand this service?",
	"Find where the request pipeline handles routing.",
	"Explain how the daemon reports engine timeouts.",
	"How do I implement a Go hook for code-edit?",
	"Look up the command to run the Go tests.",
	"Help me fix a bug in the router.",
	"Which shell command checks formatting?",
	"Summarize what the decision hook does.",
}

func cmdSimulate(ctx context.Context, args []string) error {
	if len(args) > 1 {
		return fmt.Errorf("usage: jevalon simulate [addr]")
	}
	cfg, err := config.Load(configPath())
	if err != nil {
		return err
	}
	addr := cfg.Server.Addr
	if len(args) == 1 {
		addr = args[0]
	}
	if !daemon.Probe(ctx, addr) {
		return fmt.Errorf("no Jevalon daemon at %s; start the TUI first", addr)
	}
	runCtx, stop := signal.NotifyContext(ctx, os.Interrupt)
	defer stop()
	fmt.Printf("simulated agents -> %s · 6 clients · up to 8 concurrent requests · Ctrl+C to stop\n", addr)
	var wg sync.WaitGroup
	var active atomic.Int32
	var output sync.Mutex
	// ponytail: cap at eight in-flight calls; raise it only for load testing.
	slots := make(chan struct{}, 8)

sendLoop:
	for seq := 1; ; seq++ {
		if !waitForNextRequest(runCtx, time.Duration(100+rand.IntN(401))*time.Millisecond) {
			break
		}
		select {
		case <-runCtx.Done():
			break sendLoop
		case slots <- struct{}{}:
		}
		question := agentQuestions[rand.IntN(len(agentQuestions))]
		client := fmt.Sprintf("agent-%02d", 1+rand.IntN(6))
		current := active.Add(1)
		output.Lock()
		fmt.Printf("→ agent #%03d · %s (%d in flight): %s\n", seq, client, current, question)
		output.Unlock()
		wg.Add(1)
		go func(seq int, client, question string) {
			defer wg.Done()
			defer func() { <-slots }()
			requestCtx, cancel := context.WithTimeout(runCtx, 5*time.Second)
			resp, err := sendDecideAs(requestCtx, addr, question, ulid.Make().String(), client, cfg.Token)
			cancel()
			current := active.Add(-1)
			output.Lock()
			defer output.Unlock()
			if err != nil {
				if runCtx.Err() == nil {
					fmt.Printf("  #%03d error: %v (%d in flight)\n", seq, err, current)
				}
				return
			}
			fmt.Printf("  #%03d → %s (%.2f)", seq, resp.Verdict, resp.Confidence)
			if resp.Route != "" {
				fmt.Printf(" · %s", resp.Route)
			}
			fmt.Printf(" (%d in flight)\n", current)
		}(seq, client, question)
	}
	wg.Wait()
	return nil
}

func waitForNextRequest(ctx context.Context, delay time.Duration) bool {
	timer := time.NewTimer(delay)
	defer timer.Stop()
	select {
	case <-ctx.Done():
		return false
	case <-timer.C:
		return true
	}
}
