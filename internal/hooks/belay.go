package hooks

import (
	"strings"
	"time"

	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
)

type Belay struct {
	MaxInput  int
	Engine    engine.Client
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}

func (h *Belay) Name() string { return "jev-belay" }

func (h *Belay) Handle(ctx *pipeline.DecisionContext, em *events.Emitter) pipeline.Result {
	if h.MaxInput > 0 && len(ctx.Input) > h.MaxInput {
		return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Deny, Score: 0.9, Action: pipeline.Stop, StopsAt: h.Name(), Reason: "input exceeds limit"}
	}
	if strings.TrimSpace(ctx.Input) == "" {
		return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Deny, Score: 0.95, Action: pipeline.Stop, StopsAt: h.Name(), Reason: "empty input"}
	}
	return escalate(ctx, pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.85, Action: pipeline.Continue}, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
}
