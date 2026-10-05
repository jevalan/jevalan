package pipeline

import (
	"crypto/sha256"
	"encoding/hex"
	"time"

	"github.com/jevalon/jevalon/internal/events"
)

type Pipeline struct {
	middlewares []Middleware
}

func New(mws ...Middleware) *Pipeline {
	return &Pipeline{middlewares: mws}
}

func (p *Pipeline) Run(ctx *DecisionContext, em *events.Emitter) []Result {
	results := make([]Result, 0, len(p.middlewares))
	for _, mw := range p.middlewares {
		start := time.Now()
		em.Emit(events.HookStart, events.HookStartPayload{
			Hook:        mw.Name(),
			InputDigest: Digest(ctx.Input),
		})
		res := mw.Handle(ctx, em)
		em.Emit(events.ConfidenceScore, events.ConfidenceScorePayload{Hook: res.Hook, Score: res.Score})
		em.Emit(events.HookEnd, events.HookEndPayload{
			Hook:       res.Hook,
			Verdict:    string(res.Verdict),
			DurationMS: time.Since(start).Milliseconds(),
		})
		results = append(results, res)
		if res.Action == Stop {
			break
		}
	}
	return results
}

// Digest returns a stable SHA-256 hex digest used to log input without leaking it.
func Digest(input string) string {
	sum := sha256.Sum256([]byte(input))
	return hex.EncodeToString(sum[:])
}
