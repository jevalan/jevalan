package main

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"

	"github.com/jevalon/jevalon/internal/engine"
)

func TestMockEngineDecide(t *testing.T) {
	body, err := json.Marshal(engine.Request{TraceID: "trace-1", Hook: "jev-belay", Input: "hello"})
	if err != nil {
		t.Fatal(err)
	}
	req := httptest.NewRequest(http.MethodPost, "/decide", bytes.NewReader(body))
	res := httptest.NewRecorder()
	mockEngineHandler().ServeHTTP(res, req)
	if res.Code != http.StatusOK {
		t.Fatalf("status = %d, want 200", res.Code)
	}
	var got engine.Decision
	if err := json.NewDecoder(res.Body).Decode(&got); err != nil {
		t.Fatal(err)
	}
	if got.Label != "allow" || got.Score != 0.95 {
		t.Fatalf("decision = %+v", got)
	}
}
