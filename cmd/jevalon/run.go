package main

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"time"

	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/server"
)

func sendDecide(ctx context.Context, baseURL, input, traceID string) (server.DecisionResponse, error) {
	return sendDecideAs(ctx, baseURL, input, traceID, "run", "")
}

func sendDecideAs(ctx context.Context, baseURL, input, traceID, client, token string) (server.DecisionResponse, error) {
	body, _ := json.Marshal(map[string]string{"input": input, "client": client, "trace_id": traceID})
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, "http://"+baseURL+"/v1/decide", bytes.NewReader(body))
	if err != nil {
		return server.DecisionResponse{}, err
	}
	req.Header.Set("Content-Type", "application/json")
	if token != "" {
		req.Header.Set("Authorization", "Bearer "+token)
	}
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return server.DecisionResponse{}, err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return server.DecisionResponse{}, fmt.Errorf("jevalon returned %s", resp.Status)
	}
	var out server.DecisionResponse
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		return server.DecisionResponse{}, err
	}
	return out, nil
}

func streamEvents(ctx context.Context, baseURL, traceID string) {
	wsURL := "ws://" + baseURL + "/events"
	c, _, err := websocket.Dial(ctx, wsURL, nil)
	if err != nil {
		return
	}
	defer c.Close(websocket.StatusNormalClosure, "")
	for {
		rctx, cancel := context.WithTimeout(ctx, 3*time.Second)
		_, data, err := c.Read(rctx)
		cancel()
		if err != nil {
			return
		}
		var e struct {
			TraceID string `json:"trace_id"`
			Type    string `json:"type"`
			Seq     uint64 `json:"seq"`
		}
		if json.Unmarshal(data, &e) != nil {
			continue
		}
		if e.TraceID == traceID {
			fmt.Printf("  [%d] %s\n", e.Seq, e.Type)
		}
	}
}
