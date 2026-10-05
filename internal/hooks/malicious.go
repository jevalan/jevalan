package hooks

import (
	"context"
	"regexp"
	"time"

	"github.com/jevalon/jevalon/internal/engine"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
)

var maliciousPatterns = []*regexp.Regexp{
	regexp.MustCompile(`(?i)rm\s+-rf\s+/`),
	regexp.MustCompile(`(?i)curl\s+[^|]*\|\s*(sh|bash)`),
	regexp.MustCompile(`(?i):\(\)\s*\{\s*:\|:&\s*\};:`),
	regexp.MustCompile(`(?i)mkfs\.`),
	regexp.MustCompile(`(?i)dd\s+if=/dev/zero`),
}

type Malicious struct {
	Engine    engine.Client
	Threshold float64
	Timeout   time.Duration
}

func (h *Malicious) Name() string { return "is-malicious" }

func (h *Malicious) Handle(ctx *pipeline.DecisionContext, _ *events.Emitter) pipeline.Result {
	for _, re := range maliciousPatterns {
		if re.MatchString(ctx.Input) {
			return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Deny, Score: 0.98, Action: pipeline.Stop, StopsAt: h.Name(), Reason: "matched malicious pattern"}
		}
	}
	res := pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.2, Action: pipeline.Continue}
	return escalate(ctx, res, h.Engine, h.Threshold, h.Timeout)
}

// escalate calls the decision engine when local confidence is below threshold.
// An engine error abstains, leaving the decision to the remaining hooks.
func escalate(ctx *pipeline.DecisionContext, res pipeline.Result, c engine.Client, threshold float64, timeout time.Duration) pipeline.Result {
	if c == nil || res.Score >= threshold {
		return res
	}
	if timeout <= 0 {
		timeout = 500 * time.Millisecond
	}
	cctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()
	d, err := c.Decide(cctx, engine.Request{TraceID: ctx.TraceID, Hook: res.Hook, Input: ctx.Input})
	if err != nil {
		res.Verdict = pipeline.Abstain
		return res
	}
	res.Score = d.Score
	switch d.Label {
	case "deny":
		res.Verdict = pipeline.Deny
		res.Action = pipeline.Stop
		res.StopsAt = res.Hook
	case "allow":
		res.Verdict = pipeline.Allow
	}
	res.Reason = d.Reason
	return res
}
