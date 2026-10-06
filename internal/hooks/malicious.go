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
	EngineID  string
	Threshold float64
	Timeout   time.Duration
}

func (h *Malicious) Name() string { return "is-malicious" }

func (h *Malicious) Handle(ctx *pipeline.DecisionContext, em *events.Emitter) pipeline.Result {
	for _, re := range maliciousPatterns {
		if re.MatchString(ctx.Input) {
			return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Deny, Score: 0.98, Action: pipeline.Stop, StopsAt: h.Name(), Reason: "matched malicious pattern"}
		}
	}
	res := pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.2, Action: pipeline.Continue}
	return escalate(ctx, res, h.Engine, h.EngineID, h.Threshold, h.Timeout, em)
}

// escalate calls the decision engine when local confidence is below threshold.
// It emits ENGINE_REQUEST/ENGINE_RESPONSE so consumers can see real engine
// traffic. An engine error abstains, leaving the decision to the remaining hooks.
func escalate(ctx *pipeline.DecisionContext, res pipeline.Result, c engine.Client, engineID string, threshold float64, timeout time.Duration, em *events.Emitter) pipeline.Result {
	if c == nil || res.Score >= threshold {
		return res
	}
	if timeout <= 0 {
		timeout = 500 * time.Millisecond
	}
	if em != nil {
		em.Emit(events.EngineRequest, events.EngineRequestPayload{Engine: engineID, Hook: res.Hook})
	}
	start := time.Now()
	cctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()
	d, err := c.Decide(cctx, engine.Request{TraceID: ctx.TraceID, Hook: res.Hook, Input: ctx.Input})
	if em != nil {
		em.Emit(events.EngineResponse, events.EngineResponsePayload{
			Engine:     engineID,
			Hook:       res.Hook,
			OK:         err == nil,
			DurationMS: time.Since(start).Milliseconds(),
		})
	}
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
