# jevalon

A local decision hub. Agents (Claude Code, Crush, scripts…) ask it whether to do
something; jevalon decides — or has a specialist decide — and returns a typed answer.
**It never performs the effect**: that stays with whoever asked.

The full design, with diagrams, is in [`docs/architecture.md`](docs/architecture.md).

## Status: Rust is the product, the Go tree is legacy

The repository is a single Rust workspace: `crates/` and the root `Cargo.toml`.

The Go implementation that preceded it — `cmd/`, `internal/`, `web/`, `go.mod`,
`go.sum` and `config.mock.yaml` — **was removed on 2026-10-11**. Its history lives in
git, and [`docs/legacy-go-local-development.md`](docs/legacy-go-local-development.md) is
kept as the record of how it worked.

The live view is the **terminal UI**, not a browser. The Go daemon's web GUI — a 19-line
event log, with no dashboard, topology or flow graph — went with the tree.
`docs/superpowers/specs/2026-10-07-system-one-core-design.md` puts the web GUI and the
TS SDK out of scope, and `2026-10-07-rust-tui-dashboard-design.md` marked them stopped.

If you are an agent working in this repo, read [`AGENTS.md`](AGENTS.md) first: it
documents the traps that cost real time.

## Quick start

A deterministic fake feed — no daemon, no capabilities involved, so it works today:

```bash
cargo run -p jevalon -- tui --fake
```

The richer demo — embedded daemon, three mock backends, simulated traffic — is
`cargo run -p jevalon -- tui --demo`. It is **currently degraded**: the demo's capability
manifests are still v1 and the loader now requires v2, so it starts with nothing to serve.
See [`AGENTS.md`](AGENTS.md) §8.

Select a backend chip in the topology (`n` / `N`) and press `x` to knock it over live:
it starts answering `500`, the chip goes `down` after three failed responses, and flows
take their `error` port. Press `x` again to bring it back. Everything dies when the TUI
exits.

Plain `cargo run -p jevalon -- tui` (no `--demo`) instead attaches to a daemon if one
answers, or starts one against real backends — and sends no traffic of its own.

More detail, including the `--fake` generator and the sandbox caveats:
[`docs/local-development.md`](docs/local-development.md).

## Command surface

| Command | What it is |
|---|---|
| `jevalon tui [--demo\|--fake]` | Terminal dashboard: topology, metrics, decision feed, trace view |
| `jevalon edit <FICHERO> [--url] [--token] [--no-events]` | Flow editor: opens a `flows/*.yaml` as a draft and never publishes it |
| `jevalon serve [--config]` | The daemon: System One proxy, decision flows, event bus |
| `jevalon hook claude-code [--mode shadow\|enforce]` | Claude Code `PreToolUse` hook; asks for `tool.risk` |
| `jevalon lab {check,offline,record,live}` | Fixture lab: regression offline, measurement live |
| `jevalon shadow {report,fixtures}` | Reports over `shadow.jsonl`, and fixtures mined from it |

## The flow editor

```powershell
cargo run -p jevalon -- edit flows/tool-risk-local.yaml
```

It opens the flow as a **draft**: nothing is published, the daemon's registry is untouched, and
saving writes the YAML **by patches**, so comments, order and line endings survive. The draft is
validated against the daemon when one answers, and against the same local parser
(`jevalon_flow::parse`) when none does — in that second case the band says the backends could not be
checked, and everything else (the CEL, the ports, the cycles, the models) still is. A draft that
does not validate is **never written to disk**, not even with `g` (save aside).

Keys: `tab` moves between graph, inspector and band; arrows (or `hjkl`) move the selection; `e`
edits the selected field; `a` adds a node, `d` deletes it and `c` rewires a port, each with its
one-line menu; `s` saves and `enter` confirms the destructive actions; `q` quits with a warning if
there are unsaved changes.

The full key table, and a manual script that works on a **copy**, are in
[`docs/local-development.md`](docs/local-development.md) — worth following, because
`flows/tool-risk-local.yaml` decides for real: the Claude Code hook and the DSH plugin ask it.

## Repository layout

```
crates/
  jevalon/          binary: tui, edit, serve, hook, lab, shadow
  jevalon-hub/      capabilities, providers, decision hub (pure)
  jevalon-daemon/   HTTP daemon, backends, event bus
  jevalon-flow/     decision flows: rule, noul, choice, score, batch
  jevalon-events/   event types
  jevalon-tui/      terminal dashboard
  jevalon-lab/      the lab
  jevalon-edit/     flow editor workbench
flows/              decision flows as YAML
capabilities/       capability definitions
lab/                fixtures and lab.yaml
sdk-ts/             TypeScript client SDK
docs/               architecture, guides, specs
```

## Documentation

| Document | Contents |
|---|---|
| [`docs/architecture.md`](docs/architecture.md) | How the pieces fit, with diagrams |
| [`docs/local-development.md`](docs/local-development.md) | Running it, configuration, **the sandbox trap** |
| [`docs/local-models.md`](docs/local-models.md) | Local backend setup |
| [`docs/claude-code-hook-install.md`](docs/claude-code-hook-install.md) | Installing the Claude Code hook |
| [`docs/legacy-go-local-development.md`](docs/legacy-go-local-development.md) | History: the retired Go daemon and its web GUI |
| [`docs/superpowers/specs/`](docs/superpowers/specs/) | Design specs |

## The retired Go tree

Until 2026-10-11 the repository also held a Go implementation: `cmd/`, `internal/`, `web/`
and `go.mod`. It was removed. Git history has it, and
[`docs/legacy-go-local-development.md`](docs/legacy-go-local-development.md) records how
it worked.

Its one web frontend was a 19-line event log (`web/src/main.ts`) served by the Go daemon
at `GET /`. It had no dashboard, no topology and no flow graph — those exist only in the
TUI. The Rust workspace serves **no** web UI at all: use `jevalon tui`.
