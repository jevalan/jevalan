# Local development (retired Go tree)

> **The code this documents was removed on 2026-10-11.** `cmd/`, `internal/`, `web/` and
> `go.mod` no longer exist, so none of the commands below can be run. This file is kept as
> the written record of how the Go daemon and its web GUI worked; git history has the code.
>
> The live product is the Rust workspace — see [`local-development.md`](local-development.md).

Copy `.env.example` to `.env`; the CLI loads it automatically. Values already
set in the shell take precedence. `.env` is gitignored.

Run these in separate terminals:

```powershell
go run ./cmd/jevalon mock jev
go run ./cmd/jevalon mock laya
go run ./cmd/jevalon tui
go run ./cmd/jevalon simulate
```

Set `JEVALON_CONFIG` in `.env` only when you want to load an alternate YAML
config; the other `JEVALON_*` variables still override its matching settings.

## The web GUI

`go run ./cmd/jevalon serve` starts the daemon on `127.0.0.1:8080` and, on that same port,
serves the web GUI at `GET /` and the event WebSocket at `GET /events`.

The frontend is [`../web/src/main.ts`](../web/src/main.ts) — **19 lines** that prepend one
line per event (`seq type trace_id`) to a list. Vite builds it into `internal/web/dist`
([`../web/vite.config.ts`](../web/vite.config.ts)) and the daemon embeds that directory with
`go:embed` ([`../internal/web/embed.go`](../internal/web/embed.go)), serving it through
[`../internal/server/router.go`](../internal/server/router.go).

To watch events in a browser, run the two mocks above plus `serve`, then drive traffic from a
fourth terminal:

```powershell
go run ./cmd/jevalon serve       # prints the address it actually bound
go run ./cmd/jevalon simulate    # continuous traffic; Ctrl+C to stop
```

Then open the address it printed. Notes:

- `simulate` requires the daemon to be up already (it probes `/healthz`). `run "<prompt>"`
  instead starts its own daemon when none answers, and sends a single request.
- If `:8080` is taken, `serve` silently falls back to a random port — read the printed line
  rather than assuming the port.
- The page is a raw event log: no dashboard, no topology, no flow graph. Those exist only in
  the TUI, and only in the Rust product.
- `npm run dev` in `web/` renders an empty page. The client connects to `/events` on its own
  host and Vite has no proxy configured, so the WebSocket never resolves. The page works only
  when served by the daemon.

The Rust daemon serves no web UI at all.
