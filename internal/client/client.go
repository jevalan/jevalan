package client

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/coder/websocket"
	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/store"
)

// Stream subscribes to the daemon event channel and feeds every received
// event into the store. It returns when ctx is cancelled or the socket closes.
func Stream(ctx context.Context, addr string, s *store.Store) error {
	c, _, err := websocket.Dial(ctx, "ws://"+addr+"/events", nil)
	if err != nil {
		return fmt.Errorf("dial events: %w", err)
	}
	defer c.Close(websocket.StatusNormalClosure, "")

	for {
		rctx, cancel := context.WithTimeout(ctx, 30*time.Second)
		_, data, err := c.Read(rctx)
		cancel()
		if err != nil {
			return err
		}
		var e events.Event
		if json.Unmarshal(data, &e) != nil {
			continue
		}
		s.Add(e)
	}
}
