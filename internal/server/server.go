package server

import (
	"context"
	"errors"
	"net/http"
	"time"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/pipeline"
	"github.com/oklog/ulid/v2"
)

type Deps struct {
	Bus       *events.Bus
	Pipe      Runner
	Token     string
	StartedAt time.Time
	GUI       http.Handler
}

// Runner is what the handlers execute; *pipeline.Pipeline satisfies it, and a
// swappable implementation lets the daemon reload its pipeline in place.
type Runner interface {
	Run(ctx *pipeline.DecisionContext, em *events.Emitter) []pipeline.Result
}

func newTraceID() string {
	return ulid.Make().String()
}

func Listen(ctx context.Context, addr string, handler http.Handler) error {
	srv := &http.Server{Addr: addr, Handler: handler}
	errCh := make(chan error, 1)
	go func() {
		if err := srv.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
			errCh <- err
		}
	}()
	select {
	case <-ctx.Done():
		shutdownCtx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		return srv.Shutdown(shutdownCtx)
	case err := <-errCh:
		return err
	}
}
