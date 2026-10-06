package hooks

import (
	"math"
	"strings"
	"time"

	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
)

type Router struct {
	Engine    engine.Client
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}

func (h *Router) Name() string { return "jev-skill-router" }

var routes = []struct {
	target   string
	keywords []string
}{
	{"code-edit", []string{"refactor", "implement", "fix", "bug", "function"}},
	{"shell", []string{"run", "execute", "command", "terminal"}},
	{"research", []string{"search", "find", "lookup", "explain"}},
}

func (h *Router) Handle(ctx *pipeline.DecisionContext, em *events.Emitter) pipeline.Result {
	input := strings.ToLower(ctx.Input)
	best := ""
	bestHits := 0
	for _, r := range routes {
		hits := 0
		for _, kw := range r.keywords {
			if strings.Contains(input, kw) {
				hits++
			}
		}
		if hits > bestHits {
			bestHits = hits
			best = r.target
		}
	}
	if best == "" {
		res := pipeline.Result{Hook: h.Name(), Verdict: pipeline.Abstain, Score: 0.1, Action: pipeline.Continue}
		return escalate(ctx, res, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
	}
	em.Emit(events.Routed, events.RoutedPayload{Target: best, Reason: "keyword match"})
	score := math.Min(0.5+0.2*float64(bestHits), 0.95)
	return pipeline.Result{
		Hook:    h.Name(),
		Verdict: pipeline.Allow,
		Score:   score,
		Action:  pipeline.Route,
		Target:  best,
		Reason:  "keyword match",
	}
}
