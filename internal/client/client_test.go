package client

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/config"
	"github.com/jevalon/jevalon/internal/daemon"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
)

func postDecide(t *testing.T, ctx context.Context, addr, input string) {
	t.Helper()
	body, _ := json.Marshal(map[string]string{"input": input, "client": "test"})
	req, _ := http.NewRequestWithContext(ctx, http.MethodPost, "http://"+addr+"/v1/decide", bytes.NewReader(body))
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = resp.Body.Close()
}

func TestStreamFeedsStore(t *testing.T) {
	cfg := config.Defaults()
	cfg.Engine.Jev.URL = "http://jev"
	cfg.Engine.Laya.URL = "http://laya"
	cfg.Server.Addr = "127.0.0.1:0"

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	h, err := daemon.Resolve(ctx, cfg, events.NewBus())
	if err != nil {
		t.Fatal(err)
	}
	defer h.Stop()

	st := store.New(100)
	streamCtx, stopStream := context.WithCancel(ctx)
	defer stopStream()
	go func() { _ = Stream(streamCtx, h.Addr(), st) }()

	time.Sleep(100 * time.Millisecond) // let the WS connect
	postDecide(t, ctx, h.Addr(), "ping")

	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if len(st.Events()) > 0 {
			return
		}
		time.Sleep(20 * time.Millisecond)
	}
	t.Fatal("store received no events from the stream")
}
