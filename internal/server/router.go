package server

import "net/http"

func NewMux(deps Deps) *http.ServeMux {
	mux := http.NewServeMux()
	h := &handlers{deps: deps}
	mux.HandleFunc("POST /v1/decide", h.decide)
	mux.HandleFunc("POST /v1/chat/completions", h.chatCompletions)
	mux.HandleFunc("GET /healthz", h.health)
	mux.Handle("GET /", rootHandler(deps))
	return mux
}

func rootHandler(deps Deps) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/" {
			if deps.GUI != nil {
				deps.GUI.ServeHTTP(w, r)
				return
			}
			w.Header().Set("Content-Type", "text/plain")
			_, _ = w.Write([]byte("jevalon: GUI not built\n"))
			return
		}
		http.NotFound(w, r)
	})
}
