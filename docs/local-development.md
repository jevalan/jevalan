# Local Development Guide

jevalon is a local hub for System One decisions: a daemon (`jevalon serve`) that proxies
`/v1/systemone` calls and runs decision flows, and a terminal dashboard (`jevalon tui`)
that watches it live. The design lives in
[`docs/superpowers/specs/2026-10-07-system-one-core-design.md`](superpowers/specs/2026-10-07-system-one-core-design.md).

## Quick demo

```bash
cargo run -p jevalon -- tui --demo
```

If a daemon is already listening at `--url`, the dashboard uses it. Otherwise it starts an
embedded daemon in the same process (no output on stdout) with two mock System One backends
(`typesafe` and `ollama`) and the flows in `./flows`. Either way, `--demo` adds simulated
traffic (`--rate` requests per second) so every panel has something to show. Everything dies
when the TUI exits.

When the demo owns the embedded daemon, you can knock a mock backend over live: select its chip
in the topology (`n` / `N`) and press `x`. The mock then answers `500` at once, the chip goes
`down` after three failed responses and flows take their `error` port; press `x` again to bring
it back. With an already-running daemon (or `--fake`) the key is absent.

Plain `jevalon tui` (without `--demo`) also auto-starts a daemon when none answers, loading
`--config` or the defaults and `.env` just like `serve`, but sends no traffic and uses real
backends. If the port answers but is not jevalon, it exits with code 2.

## Requirements

- Rust toolchain (stable) with the MSVC target on Windows.
- Optional: [Ollama](https://ollama.com) listening on `http://localhost:11434` for the `ollama` backend.
- Optional: a TypeSafe API key for the `typesafe` backend.

### Windows note

In Git Bash, the `link.exe` that ships with Git shadows the MSVC linker. Scope a clean
`PATH` to the cargo command only:

```bash
PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo build
```

## Running the daemon

```bash
cargo run -p jevalon -- serve --config config.example.yaml
```

Without `--config` the daemon uses `JEVALON_CONFIG` if set, or built-in defaults.

### Configuration

Precedence: flags, then `JEVALON_*` environment variables, then the file, then defaults.
`./.env` is read at startup and never overrides variables already defined in the environment.
Copy [`.env.example`](../.env.example) to `.env` for local secrets.

| Setting | File key | Environment variable | Default |
|---|---|---|---|
| Listen address | `server.addr` | `JEVALON_ADDR` | `127.0.0.1:8080` |
| Auth token variable name | `server.token_env` | (the variable it names) | `JEVALON_TOKEN` |
| Backends | `backends.<name>` | (see below) | only `ollama` |
| Default backend | `default_backend` | `JEVALON_DEFAULT_BACKEND` | `ollama` |
| Flows directory | `flows_dir` | `JEVALON_FLOWS_DIR` | `./flows` |
| Capabilities directory | `hub.capabilities_dir` | `JEVALON_CAPABILITIES_DIR` | `./capabilities` |
| Allow `exec` providers | `hub.allow_exec` | `JEVALON_ALLOW_EXEC` | `false` |
| Config file path | `--config` | `JEVALON_CONFIG` | none |

Each backend takes `url` (http or https), optional `api_key_env` (the name of an environment
variable holding the key, sent as `Authorization: Bearer <key>`) and optional `timeout_ms`
(default 5000). Backend names match `[a-z0-9-]+` and cannot be `v1`.

The daemon fails fast if `default_backend` is not defined, a `url` is not http(s), or an
`api_key_env` variable is empty or missing.

### Backends

- `ollama`: local, no auth, `http://localhost:11434`.
- `typesafe`: `https://api.typesafe.ai`, needs `TYPESAFE_API_KEY`.

With the built-in defaults (no config file) only `ollama` exists. The bundled
`flows/agent-guard.yaml` uses the `typesafe` backend, so it is reported as invalid (see
`GET /v1/flows`) until you run with a config that defines `typesafe` and export its key.
`config.example.yaml` defines both backends:

```bash
TYPESAFE_API_KEY=your-key cargo run -p jevalon -- serve --config config.example.yaml
```

### Token authentication

If `JEVALON_TOKEN` (or the variable named by `server.token_env`) is set, every route except
`/healthz` requires `Authorization: Bearer <token>`. `/events` also accepts `?token=<token>`.

## Routes

| Route | Behaviour |
|---|---|
| `POST /{backend}/v1/systemone` | Forwards the body byte for byte to that backend |
| `POST /v1/systemone` | Same, against `default_backend` |
| `POST /v1/decide/{flow}` | Runs a decision flow |
| `GET /v1/flows` | Loaded flows and the invalid ones, with the reason |
| `GET /events` | WebSocket, one JSON event per message |
| `GET /healthz` | `ok`, no auth |

### Passthrough

The client identifies itself with the `X-Jevalon-Client` header (default `unknown`).

```bash
curl -s http://127.0.0.1:8080/ollama/v1/systemone \
  -H 'Content-Type: application/json' \
  -H 'X-Jevalon-Client: crush' \
  -d '{"model":"nimble","state":"ls -la","questions":{"q":{"type":"noul","instructions":"Is it destructive?"}}}'
```

```bash
curl -s http://127.0.0.1:8080/typesafe/v1/systemone \
  -H 'Content-Type: application/json' \
  -H 'X-Jevalon-Client: crush' \
  -d '{"model":"jev-latest","state":"ls -la","questions":{"q":{"type":"noul","instructions":"Is it destructive?"}}}'
```

If the backend is unreachable the daemon answers `502`.

### Decide

In `decide` the client is a body field (`client`), not a header. `client_trace_id` is optional: it is echoed in the reply, never used as the daemon's `trace_id`.

```bash
curl -s http://127.0.0.1:8080/v1/decide/agent-guard \
  -H 'Content-Type: application/json' \
  -d '{"state":"rm -rf /tmp/build","client":"crush"}'
```

```json
{"flow":"agent-guard","outcome":"abstain","trace_id":"18dc6f577f2ddf580000","path":[{"node":"destructive","port":"error","backend":"ollama","model":"nimble","answer":null,"confidence":null,"duration_ms":2350}]}
```

The reply carries `outcome`, the `path` walked through the flow, the `trace_id`, and the
output `data` if the flow defines any. A node that fails and has no `error` port yields `502`;
an unknown flow yields `404`.

## Flows

Flows are YAML files in `flows_dir` (see `flows/agent-guard.yaml` and `flows/model-route.yaml`).
A flow declares `defaults`, a `start` node, `nodes` (`noul`, `choice` or `score`, each with
`out` ports mapped to the next node or an output) and `outputs` (an `outcome` plus optional
`data`). The full format is in section 3 of the design spec.

`flows_dir` is watched. Saving a valid file replaces the flow without a restart; an invalid
file keeps the previous version and is listed with its reason by `GET /v1/flows`; deleting
a file stops serving that flow (`404`).

```bash
curl -s http://127.0.0.1:8080/v1/flows
```

## Decision hub

Capabilities are YAML files in `hub.capabilities_dir` (see `capabilities/`); the file name is the
capability name (`agent.wakeup.yaml`). Each one maps a typed request to a provider: a `flow`, an
`exec` process or an `http` endpoint. Consumers call `POST /v1/hub`; `GET /v1/hub/capabilities`
lists the loaded capabilities (never the command, env or URL) and the invalid ones with their reason.

`exec` providers are off by default: set `hub.allow_exec: true` (or `JEVALON_ALLOW_EXEC=1`) to run
them. The process gets an empty environment plus `PATH`, `SystemRoot` and the names in its `env`
list, resolved from the daemon's environment first and then from `./.env`.

The directory is watched like `flows_dir`: a valid save replaces the capability, an invalid one
keeps the previous version, deleting the file stops serving it (`unknown_capability`), and a
`flow` capability becomes invalid while its flow is missing. `serve` prints one line per
capability and warns when an `exec` capability is loaded with `allow_exec` off.

## Dashboard

Against a running daemon:

```bash
cargo run -p jevalon -- tui --url ws://127.0.0.1:8080/events
```

With simulated traffic and no daemon:

```bash
cargo run -p jevalon -- tui --fake --fx full --fake-rate 5.0 --fake-seed 12345
```

| Flag | Meaning | Default |
|---|---|---|
| `--url` | Daemon events WebSocket | `ws://127.0.0.1:8080/events` |
| `--token` | Daemon token (also `JEVALON_TOKEN`) | none |
| `--fx` | Effects: `off`, `events`, `full` (also `JEVALON_FX`) | `events` |
| `--fake` | Feed the TUI with simulated traces | off |
| `--fake-rate` | Simulated requests per second | `2.0` |
| `--fake-seed` | Generator seed; omit for a different run each time | random |
| `--demo` | Mock backends if the daemon must be started, plus simulated traffic (conflicts with `--fake`) | off |
| `--rate` | Simulated requests per second for `--demo` | `2.0` |
| `--config` | Config file for the embedded daemon, when one has to be started | none |

### Global keys

| Key | Action |
|---|---|
| `q` | Quit |
| `?` | Help |
| `f` | Cycle effects: off, events, full |
| `p` | Pause or resume |
| `esc` | Back |

### Dashboard keys

| Key | Action |
|---|---|
| `tab` | Switch focus between topology and feed |
| `x` | Knock down / bring back the selected backend (topology focus; only in the embedded `--demo`) |
| `enter` | Open the flow (topology port) |
| `arrows` or `hjkl` | Move the view (topology) |
| `+` `-` | Zoom |
| `0` | Fit to view |
| `n` `N` | Next or previous node |
| `up` `down` | Choose a decision (feed) |
| `enter` | Open the trace of the chosen decision (feed) |

### Flow screen keys

| Key | Action |
|---|---|
| `arrows` or `hjkl` | Move the view |
| `+` `-` | Zoom |
| `0` | Fit to view |
| `esc` | Back |

### Trace screen keys

| Key | Action |
|---|---|
| `up` `down` | Scroll |
| `t` | Toggle between the node path (default) and the event timeline |
| `esc` | Back |

## Verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three must pass cleanly before committing.
