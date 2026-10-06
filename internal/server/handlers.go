package server

import (
	"encoding/json"
	"net/http"
	"time"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
)

type handlers struct {
	deps Deps
}

type decideRequest struct {
	Input   string            `json:"input"`
	Client  string            `json:"client"`
	TraceID string            `json:"trace_id,omitempty"`
	Meta    map[string]string `json:"meta,omitempty"`
}

type DecisionResponse struct {
	TraceID    string            `json:"trace_id"`
	Verdict    string            `json:"verdict"`
	Confidence float64           `json:"confidence"`
	StopsAt    string            `json:"stops_at,omitempty"`
	Route      string            `json:"route,omitempty"`
	Results    []pipeline.Result `json:"results"`
}

func (h *handlers) decide(w http.ResponseWriter, r *http.Request) {
	if !h.authorized(r) {
		writeJSON(w, http.StatusUnauthorized, map[string]string{"error": "invalid or missing bearer token"})
		return
	}
	var req decideRequest
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "invalid JSON body"})
		return
	}
	if req.TraceID == "" {
		req.TraceID = newTraceID()
	}
	resp := h.runPipeline(r, req.TraceID, "/v1/decide", req.Client, req.Input, req.Meta)
	writeJSON(w, http.StatusOK, resp)
}

func (h *handlers) runPipeline(r *http.Request, traceID, endpoint, client, input string, meta map[string]string) DecisionResponse {
	em := events.NewEmitter(h.deps.Bus, traceID, "pipeline")
	em.Emit(events.RequestReceived, events.RequestReceivedPayload{Endpoint: endpoint, Client: client})

	ctx := &pipeline.DecisionContext{TraceID: traceID, Endpoint: endpoint, Client: client, Input: input, Metadata: meta}
	results := h.deps.Pipe.Run(ctx, em)

	resp := DecisionResponse{TraceID: traceID, Verdict: string(pipeline.Allow), Confidence: 0, Results: results}
	for _, res := range results {
		resp.Confidence = res.Score
		resp.Verdict = string(res.Verdict)
		if res.Action == pipeline.Stop {
			resp.StopsAt = res.StopsAt
			break
		}
		if res.Action == pipeline.Route {
			resp.Route = res.Target
		}
	}
	em.Emit(events.DecisionMade, events.DecisionMadePayload{
		Verdict:    resp.Verdict,
		Confidence: resp.Confidence,
		StopsAt:    resp.StopsAt,
		Route:      resp.Route,
	})
	return resp
}

// authorized reports whether the request may reach the decision endpoints.
// When no token is configured the daemon is open (local-only by default).
func (h *handlers) authorized(r *http.Request) bool {
	if h.deps.Token == "" {
		return true
	}
	return bearerToken(r) == h.deps.Token
}

func bearerToken(r *http.Request) string {
	header := r.Header.Get("Authorization")
	const prefix = "Bearer "
	if len(header) > len(prefix) && header[:len(prefix)] == prefix {
		return header[len(prefix):]
	}
	return ""
}

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

func (h *handlers) health(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, map[string]any{
		"status":     "ok",
		"started_at": h.deps.StartedAt.UTC().Format(time.RFC3339),
	})
}

type chatRequest struct {
	Model    string `json:"model"`
	Messages []struct {
		Role    string `json:"role"`
		Content string `json:"content"`
	} `json:"messages"`
}

func (h *handlers) chatCompletions(w http.ResponseWriter, r *http.Request) {
	if !h.authorized(r) {
		openAIError(w, http.StatusUnauthorized, "invalid or missing bearer token", "invalid_request_error", "unauthorized")
		return
	}
	var req chatRequest
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		openAIError(w, http.StatusBadRequest, "invalid JSON body", "invalid_request_error", "invalid_body")
		return
	}
	if len(req.Messages) == 0 {
		openAIError(w, http.StatusBadRequest, "missing required field: messages", "invalid_request_error", "missing_messages")
		return
	}
	input := ""
	for _, m := range req.Messages {
		input += m.Content + "\n"
	}
	traceID := newTraceID()
	resp := h.runPipeline(r, traceID, "/v1/chat/completions", "chat", input, nil)

	content := "verdict=" + resp.Verdict
	if resp.Route != "" {
		content += " route=" + resp.Route
	}
	if resp.StopsAt != "" {
		content += " stops_at=" + resp.StopsAt
	}

	out := map[string]any{
		"id":      "chatcmpl-" + traceID,
		"object":  "chat.completion",
		"created": time.Now().Unix(),
		"model":   req.Model,
		"choices": []map[string]any{{
			"index":         0,
			"message":       map[string]string{"role": "assistant", "content": content},
			"finish_reason": "stop",
		}},
	}
	writeJSON(w, http.StatusOK, out)
}

func openAIError(w http.ResponseWriter, status int, message, typ, code string) {
	writeJSON(w, status, map[string]any{
		"error": map[string]string{"message": message, "type": typ, "code": code},
	})
}
