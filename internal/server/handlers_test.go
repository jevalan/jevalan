package server

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"

	"github.com/jevalon/jevalon/internal/events"
	"github.com/jevalon/jevalon/internal/hooks"
	"github.com/jevalon/jevalon/internal/pipeline"
)

func TestGUIServesAssetPaths(t *testing.T) {
	deps := testDeps()
	var seen string
	deps.GUI = http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		seen = r.URL.Path
		w.WriteHeader(http.StatusOK)
	})
	mux := NewMux(deps)

	req := httptest.NewRequest(http.MethodGet, "/assets/app.js", nil)
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	if rec.Code != http.StatusOK || seen != "/assets/app.js" {
		t.Fatalf("code=%d served=%q", rec.Code, seen)
	}
}

func TestDecideRequiresTokenWhenConfigured(t *testing.T) {
	deps := testDeps()
	deps.Token = "secret"
	mux := NewMux(deps)

	body := `{"input":"hello","client":"cli"}`

	req := httptest.NewRequest(http.MethodPost, "/v1/decide", bytes.NewBufferString(body))
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)
	if rec.Code != http.StatusUnauthorized {
		t.Fatalf("missing token: status = %d", rec.Code)
	}

	req = httptest.NewRequest(http.MethodPost, "/v1/decide", bytes.NewBufferString(body))
	req.Header.Set("Authorization", "Bearer secret")
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("valid token: status = %d", rec.Code)
	}
}

func testDeps() Deps {
	return Deps{
		Bus:       events.NewBus(),
		Pipe:      pipeline.New(&hooks.Malicious{}, &hooks.Router{}, &hooks.Belay{MaxInput: 4000}),
		StartedAt: time.Now(),
	}
}

func TestDecideReturnsVerdictAndTraceID(t *testing.T) {
	deps := testDeps()
	mux := NewMux(deps)

	body := `{"input":"please refactor this function","client":"cli"}`
	req := httptest.NewRequest(http.MethodPost, "/v1/decide", bytes.NewBufferString(body))
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	if rec.Code != http.StatusOK {
		t.Fatalf("status = %d body=%s", rec.Code, rec.Body.String())
	}
	var resp DecisionResponse
	if err := json.Unmarshal(rec.Body.Bytes(), &resp); err != nil {
		t.Fatal(err)
	}
	if resp.TraceID == "" || resp.Verdict == "" {
		t.Fatalf("resp = %+v", resp)
	}
}

func TestDecideDeniesMaliciousWithShortCircuit(t *testing.T) {
	deps := testDeps()
	mux := NewMux(deps)
	body := `{"input":"rm -rf /","client":"cli"}`
	req := httptest.NewRequest(http.MethodPost, "/v1/decide", bytes.NewBufferString(body))
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	var resp DecisionResponse
	if err := json.Unmarshal(rec.Body.Bytes(), &resp); err != nil {
		t.Fatal(err)
	}
	if resp.Verdict != "deny" || resp.StopsAt != "is-malicious" {
		t.Fatalf("resp = %+v", resp)
	}
}

func TestChatCompletionsWithoutMessagesReturnsOpenAIError(t *testing.T) {
	deps := testDeps()
	mux := NewMux(deps)
	req := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", bytes.NewBufferString(`{"model":"x"}`))
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	if rec.Code != http.StatusBadRequest {
		t.Fatalf("status = %d", rec.Code)
	}
	var e struct {
		Error struct {
			Message string `json:"message"`
			Type    string `json:"type"`
			Code    string `json:"code"`
		} `json:"error"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &e); err != nil {
		t.Fatal(err)
	}
	if e.Error.Type != "invalid_request_error" {
		t.Fatalf("error = %+v", e.Error)
	}
}
