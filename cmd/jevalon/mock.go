package main

import (
	"encoding/json"
	"fmt"
	"math/rand/v2"
	"net/http"
	"os"
	"time"

	"github.com/jevalon/jevalon/internal/engine"
)

func cmdMock(args []string) error {
	if len(args) > 1 {
		return fmt.Errorf("usage: jevalon mock [jev|laya|addr]")
	}
	name, addr := "jev", os.Getenv("JEVALON_MOCK_JEV_ADDR")
	if addr == "" {
		addr = "127.0.0.1:9001"
	}
	if len(args) == 1 {
		switch args[0] {
		case "jev":
			name = "jev"
		case "laya":
			name, addr = "laya", os.Getenv("JEVALON_MOCK_LAYA_ADDR")
			if addr == "" {
				addr = "127.0.0.1:9002"
			}
		default:
			name, addr = "engine", args[0]
		}
	}
	srv := &http.Server{Addr: addr, Handler: mockEngineHandler()}
	fmt.Printf("mock %s listening on %s\n", name, addr)
	return srv.ListenAndServe()
}

func mockEngineHandler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusNoContent)
	})
	mux.HandleFunc("POST /decide", func(w http.ResponseWriter, r *http.Request) {
		var req engine.Request
		if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 1<<20)).Decode(&req); err != nil {
			http.Error(w, "invalid JSON request", http.StatusBadRequest)
			return
		}
		delay := time.Duration(100+rand.IntN(401)) * time.Millisecond
		timer := time.NewTimer(delay)
		defer timer.Stop()
		select {
		case <-r.Context().Done():
			return
		case <-timer.C:
		}
		fmt.Printf("mock request trace=%s hook=%s latency=%s\n", req.TraceID, req.Hook, delay)
		w.Header().Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(engine.Decision{
			Score:  0.95,
			Label:  "allow",
			Reason: "respuesta simulada",
		})
	})
	return mux
}
