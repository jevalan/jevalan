# Progress

Research spec: `docs/superpowers/specs/2026-10-16-tui-visual-research.md`.
Plan: `docs/superpowers/plans/2026-10-16-tui-visual-research-plan.md`.
Checkout: `E:/workspace/personal/jevalan`; branch `plan/config-servers-2`; HEAD `246e55fd0e4e98ce3911a455280f230f4a303dce`.

| ID | State | Files / commands | Evidence | Limitation | Next |
|---|---|---|---|---|---|
| T00 | passed-static | Read root `AGENTS.md`, `C:/Users/negrero/.codex/RTK.md`, spec and plan. `git rev-parse --show-toplevel`; `git status --short`; `git branch --show-current`; `git rev-parse HEAD`; `rustc --version`; `cargo --version`; inspected manifests and write probe under target/debug. | Root/branch/HEAD, Rust/Cargo 1.89.0 and TEMP/TMP were recorded. Graph tools were unavailable; local search fallback documented. `exec_command(tty:true)` reports redirected input/output false. | CUA has no open app/browser and no PTY screenshot surface. | T01 |
| T01 | passed-static | Read planned source/tests; wrote `inventory.md`. | Event config/schema/store/screen/editor behavior and timeline-scroll candidate issue recorded with source paths. | Static only. | T02/T03 |
| T02 | passed-static | Wrote `fixtures.md`, updated `baseline.md`. | F01-F07 deterministic data. `--fake` not represented as emitting these complex fixtures. | No screenshots for matrix. | T05 remains partial. |
| T03 | passed-static | Primary package/API/manifest research in `candidates.md`. | Four candidates compared. `tui-tree-widget 0.24.1` selected; initially compatible-declared. | Other candidates remain uncompiled. | T04 |
| T04 | passed | Built isolated lab at `target/debug/tui-visual-lab/`; copied source/lock to `artifacts/lab/`. `cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml` (8 passed); `cargo check --manifest-path ...` (passed); `cargo fmt --manifest-path ... -- --check` (passed). | Same event-derived Value feeds JSON and tree. Tests cover unique typed routes, falsy values, deep F01 target, 300-scalar F02, F03 config/signals/rule, bounded scrolling, fixture reset and both modes for F01-F03 at 0x0/1x1/2x2/80x24. PTY smoke run: JSON F01 → Tab tree F01 → `]` F02 → q, exit 0 and terminal restored. | PTY smoke preceded final header/footer layout adjustment. No screenshot path, exact dimensions, full F01/F02/F03 terminal tasks, resize or human legibility observation. PTY smoke predates final layout adjustment; headless evidence is separately labeled. | T05 partial. |
| T05 | blocked | `baseline.md`, `inspector.md`, `artifacts/logs/t05-pty-smoke.txt`; CUA inventory and PTY run. | Real key-driven PTY smoke confirms mode/fixture switch and clean exit. | No screenshot path is exposed for the PTY; no exact terminal dimensions were recorded; F01 target traversal, final F02 scalar, F03 lookup, resize, per-mode timing, or human legibility feedback were completed. No TestBackend output is represented as visual evidence. PTY smoke predates final layout adjustment; headless evidence is separately labeled. | Needs screenshots and visual evidence for F01/F02/F03 traversal and resize behavior. |
| T06 | deferred | `metrics.md`. | No simultaneous-backend comparison need demonstrated in T01. | Conditional gate unmet. | Revisit only if concrete need appears. |
| T07 | deferred | `editing.md`. | Multiline need static; `ratatui-textarea` remains compatible-declared only. | Depends on T05 and separate authorization/evaluation. | Revisit after T05. |
| T08 | deferred | `effects.md`. | Static pre-review records current effect mappings and deferred tools. | Depends on T05; motion/legibility not observed. | Revisit with terminal evidence. |
| T09 | passed | Consolidated `decision.md`; archived package source/lock/logs; synchronized reports to `docs/research/tui-visual/`; checked stage/docs hashes. | T05 is explicitly closed as a block; T06-T08 are deferred with reasons. Provisional recommendation is prototype-only; no product change selected. | Visual comparison and user feedback remain open research gates, not deliverables of this blocked run. | Reopen research only when screenshot and feedback path is available. |

Pre-existing `git status --short` at T00:

```text
?? .claude/
?? .serena/
?? docs/superpowers/plans/2026-10-16-tui-visual-research-plan.md
?? docs/superpowers/specs/2026-10-16-tui-visual-research.md
```

The new untracked output is `docs/research/tui-visual/`; product files remain unchanged. `target/debug/tui-visual-lab/` and Cargo build artifacts are local lab outputs, not copied as binaries or caches.

## Archived deliverables

`docs/research/tui-visual/` contains the ten research reports, `artifacts/lab/Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, and logs for the initial offline probe, final tests/check/fmt, and PTY smoke. The package copy uses relative paths and does not embed user-specific paths.