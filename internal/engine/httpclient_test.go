package engine

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

func TestHTTPClientDecide(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/decide" {
			t.Errorf("path = %s", r.URL.Path)
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"score":0.91,"label":"route-to-shell","reason":"looks like shell"}`))
	}))
	defer srv.Close()

	c := NewHTTPClient(srv.URL, time.Second)
	d, err := c.Decide(context.Background(), Request{TraceID: "t", Hook: "h", Input: "x"})
	if err != nil {
		t.Fatal(err)
	}
	if d.Score != 0.91 || d.Label != "route-to-shell" {
		t.Fatalf("decision = %+v", d)
	}
}

func TestHTTPClientTimesOut(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		time.Sleep(200 * time.Millisecond)
	}))
	defer srv.Close()

	c := NewHTTPClient(srv.URL, 20*time.Millisecond)
	if _, err := c.Decide(context.Background(), Request{}); err == nil {
		t.Fatal("expected timeout error")
	}
}
