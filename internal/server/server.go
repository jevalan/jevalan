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
	Pipe      *pipeline.Pipeline
	Token     string
	StartedAt time.Time
	GUI       http.Handler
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
