# AGENTS.md

Operational notes for agents working in this repository. Read this before you run
anything — the first section can cost you a whole session.

## 1. Windows: the `TEMP`/`TMP` trap blocks *every* command

**Symptom.** Every `pwsh`/shell call fails before it starts, even a bare
`Get-Location` or a read, with:

```
sandbox-local windows-acl temp grant materialization failed
```

(or `… failed and its cleanup also failed`), regardless of the working directory.

**Cause.** For each command it runs, the harness materialises a temporary permission
grant in the **user** temp directory. If the user's `TEMP`/`TMP` point at `G:` — or
anywhere outside what the sandbox can reach — the grant and its cleanup both fail, and no
child process starts at all.

**Fix**, both steps:

1. Point `TEMP` and `TMP` back at `C:\Users\<user>\AppData\Local\Temp`.
2. **Restart the harness.** It caches the environment it started with, so fixing the
   variable alone does not repair the running session.

**Measured on 2026-10-11**, in a session where every command failed this way: the *user*-level
`TEMP`/`TMP` were already correct and the harness process still carried `TEMP=G:\dev\tmp`,
inherited from the shell it was started from. So check what the **harness process** sees
(`$env:TEMP` from inside a command), not what the registry says. A per-command override does
reach child processes, and pointing it inside the repo is what makes the test suite pass:

```powershell
$env:TEMP = Join-Path (Get-Location) '.tmp-tests'; $env:TMP = $env:TEMP
```

Without that, every test that writes through `std::env::temp_dir()` fails with
`Os code 5, PermissionDenied`: the binaries under `target/` cannot create directories on `G:`.
That single cause accounted for 108 failures across five crates. See §8.

**Do not go chasing ACLs.** This looks like a permissions problem on the workspace, and it
is not. The workspace root is normally fine — owned by you, with full control and both
rights the harness needs. Running an ACL repair against it returns `NOT_THIS_CLASS` and
changes nothing. The failing directory is the **user temp** one. Diagnose accordingly.

`G:\dev\tmp` remains usable per-command via `$env:TEMP`; that is harmless. The trap is
specifically the user-level variable.

Full explanation: [`docs/local-development.md`](docs/local-development.md), section
*"Where the build artifacts go, and the sandbox trap"*.

## 2. What a confined process can reach

An agent session's confined child processes may write **only** under the workspace root and
one per-session directory inside `%TEMP%`. `G:`, `D:` and the rest of `E:` are read-only to
them.

Consequences:

- Point cargo at the session temp, or the build fails with *Access denied*:
  ```powershell
  $env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'jevalan-target'
  cargo test --workspace
  ```
- Such a target directory is thrown away with the session.
- Granting the sandbox identity (`S-1-4-…`) rights on `G:\dev` was tried and does **not**
  lift this. The confinement is not only an ACL question. Do not repeat that experiment.

## 3. File tools and child processes differ

The harness's own file tools do read and write inside `crates/` and `docs/` even when
confined child processes cannot. So an edit can succeed where `cargo fmt` fails. Do not
conclude from a failing child process that the file is unwritable — and do not "fix"
permissions because of it.

## 4. The Go tree is gone, and there is no web UI

`cmd/`, `internal/`, `web/`, `go.mod`, `go.sum` and `config.mock.yaml` were **removed on
2026-10-11**. The live product is the Rust workspace in `crates/`. Git history holds the
Go implementation, and [`docs/legacy-go-local-development.md`](docs/legacy-go-local-development.md)
is its written record. Note that `sdk-ts/` was **not** removed: a current design reserves
it as the reference provider's SDK. Do not delete it.

- Do not go looking for Go code, and do not re-add it. If a document still describes the
  Go tree as present, the document is stale — fix it.
- The Rust workspace serves **no** web UI: `crates/` contains no static-file serving at
  all. The Go daemon's 19-line event log went with the tree.
- If someone asks "can I see it in the browser?", the answer is no. The TUI is the live
  view.

## 5. Windows: the Git Bash linker trap

Under Git Bash, the `link.exe` shipped with Git shadows the MSVC linker. Scope a clean
`PATH` for the cargo command only:

```bash
PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo build
```

## 6. Orientation

- [`README.md`](README.md) — what jevalan is, what is alive and what is not.
- [`docs/architecture.md`](docs/architecture.md) — how the pieces fit.
- [`docs/local-development.md`](docs/local-development.md) — running it, configuration, and the
  flow editor's keys and manual script.
- [`docs/superpowers/specs/`](docs/superpowers/specs/) — design specs.

To confirm your toolchain is healthy, and to see the thing work right now:

```bash
cargo run -p jevalan -- tui --fake
```

`--fake` drives the TUI from a deterministic in-process generator — no daemon, no
capabilities. `--demo` is the richer path (embedded daemon, three mock backends, simulated
traffic), and its manifests are v2 like everyone else's (§8).

## 7. Language

Code comments and CLI strings are Spanish; the development guides are English; the specs
are Spanish. Match the file you are editing rather than converting it.

## 8. Manifest v2: the migration landed — and the red suite was `TEMP`, not the code

What this section used to say is no longer true. All four v1 producers are migrated and their
tests pass. Measured on 2026-10-11 with `cargo test --workspace --no-fail-fast` and a `TEMP`
the binaries under `target/` can write to (see §1):

| Target | Result |
|---|---|
| `jevalan` (main + `cli`) | 23 + 15 green |
| `jevalan-daemon` (lib, plus `batch`, `capabilities`, `decide`, `demo`, `draft`, `execute`, `flows`, `hub`, `mock`, `proxy`) | all green, including `capabilities` 15/15 and `hub` 21/21 |
| `jevalan-hub` | 58 green |
| `jevalan-edit` | 61 green |
| `jevalan-tui` | 190 green |
| `jevalan-lab` (lib + `lab`) | 13 + 27 green |
| `jevalan-servers` (lib) | **42 pass, 11 fail** — the `proceso` module (`arrancar`, `parar`, `esperar`, `estado`), the one that launches and supervises real processes |

So the only red target is `jevalan-servers`, and those tests are about spawning processes and
ports. `jevalan tui --demo` now loads valid capabilities: the demo manifests
([`crates/jevalan-daemon/src/mock.rs:99-127`](crates/jevalan-daemon/src/mock.rs#L99-L127)) are v2.

**Check `$env:TEMP` before blaming your change for a test failure** (§1). That day, 108 failures
across five crates were *one* problem: the test helpers call `std::env::temp_dir()` and the
binary, living under `target/`, could not create the directory. With `TEMP` inside the repo they
all went away at once. A failure that repeats on the same line of a test file across dozens of
tests is almost always the helper, not the product.

## 9. Editing a flow: `jevalan edit`, and never on the flow that serves

The flow editor is a TUI over one `flows/*.yaml`, and it is the only supported way to
change a flow without hand-editing YAML:

```bash
cargo run -p jevalan -- edit flows/<flujo>.yaml          # --url/--token/--no-events, see --help
```

What matters before you run it:

- **`flows/tool-risk-local.yaml` decides for real.** The Claude Code hook and the DSH plugin
  ask it, and the daemon hot-reloads the file the moment it changes. Practise on a **copy**
  under `$env:TEMP`; the manual script in `docs/local-development.md` does exactly that and
  checks at the end that the original is untouched.
- **So does `signals/`.** `tool-risk-local` reads its fixed rules and its four questions from there, and the
  daemon reloads every flow when a signal changes. Editing `signals/destructive.yaml` changes what the Claude
  Code hook is asked. Practise on copies, with `JEVALAN_SIGNALS_DIR` (daemon) or `--signals-dir` (editor)
  pointing at them.
- The editor works on a **draft**: it never publishes, never touches the daemon's registry,
  and saving rewrites the YAML **by patches** so comments, order and line endings survive.
- A draft that does not validate is **never written to disk** — not with `s`, not with `g`
  (save aside). If you need to leave a bad draft on disk for inspection, copy it out
  yourself; the editor will refuse.
- With no daemon it validates against the local parser and says in the band that the
  **backends could not be checked**. Everything else — CEL, ports, cycles, models — still is.
- It needs a real terminal: do not launch it from a test or a script. `cargo test -p
  jevalan-edit` covers it headlessly.
