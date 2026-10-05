package hooks

import (
	"regexp"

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

type Malicious struct{}

func (h *Malicious) Name() string { return "is-malicious" }

func (h *Malicious) Handle(ctx *pipeline.DecisionContext, _ *events.Emitter) pipeline.Result {
	for _, re := range maliciousPatterns {
		if re.MatchString(ctx.Input) {
			return pipeline.Result{
				Hook:    h.Name(),
				Verdict: pipeline.Deny,
				Score:   0.98,
				Action:  pipeline.Stop,
				StopsAt: h.Name(),
				Reason:  "matched malicious pattern",
			}
		}
	}
	return pipeline.Result{Hook: h.Name(), Verdict: pipeline.Allow, Score: 0.2, Action: pipeline.Continue}
}
