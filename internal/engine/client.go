package engine

import "context"

type Request struct {
	TraceID string            `json:"trace_id"`
	Hook    string            `json:"hook"`
	Input   string            `json:"input"`
	Meta    map[string]string `json:"meta,omitempty"`
}

type Decision struct {
	Score  float64 `json:"score"`
	Label  string  `json:"label"`
	Reason string  `json:"reason"`
}

type Client interface {
	Decide(ctx context.Context, req Request) (Decision, error)
}
