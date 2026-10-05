package pipeline

import "github.com/jevalon/jevalon/internal/events"

type Middleware interface {
	Name() string
	Handle(ctx *DecisionContext, em *events.Emitter) Result
}
