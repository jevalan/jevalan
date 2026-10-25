# Decision

## Recommendation

Keep `tui-tree-widget 0.24.1` as an isolated research prototype only. Do not integrate it into `TraceScreen` until T05 has captured and compared the JSON/tree workflows at the specified sizes and the user has had a chance to give legibility/context feedback. The library compiled and its focused tests passed, but the available terminal evidence does not establish that the tree improves the real trace task.

No first product change is selected in this research. The timeline-scroll source finding in `src/crates/jevalan-tui/src/screens/trace.rs` remains a separate, narrow candidate for a reproducer and regression test; it is not part of this prototype decision.

## Evidence and T05 gate

T04 compiled the isolated lab with Ratatui 0.30.2 and `tui-tree-widget` 0.24.1. Eight tests passed, covering F01–F03 through both render modes, typed full-path identity, falsy values, Unicode, bounded scrolling, fixture reset, and tiny TestBackend areas. Cargo check, format check, and an interactive PTY smoke also passed.

The PTY smoke occurred before the final header/footer height adjustment. Its observed sequence was JSON F01 → Tab → tree F01 → `]` → F02 → `q`; q exited 0 and terminal restoration sequences were observed. It did not capture a screenshot, record exact dimensions, navigate to the F01 target, reach the final F02 scalar, inspect F03, resize, time tasks, or collect human feedback. The current tools provide a real key-driven PTY but no way to capture its screen. TestBackend output is headless evidence only.

T05 is closed here as a documented block, not as a completed comparison. No visual or user-preference conclusion is drawn from the PTY smoke.

## Cost and risk if product integration is proposed later

A product integration would likely touch `src/crates/jevalan-tui/Cargo.toml` and `Cargo.lock`, `src/crates/jevalan-tui/src/screens/trace.rs`, and focused trace tests. It would add the tree dependency plus a `serde_json::Value`-to-`TreeItem` conversion, typed route identity, focus/key routing, a full selected-value detail pane, and selection-to-event mapping. The existing `path_lines` view aggregates multiple events, so using a visible row index as an event index risks displaying the wrong event. Integration must map a stable event identity explicitly.

Main risks are increased navigation complexity without demonstrated task improvement, truncation/legibility of long values, incorrect selection mapping, and added dependency/update surface. Native `Paragraph` remains the lower-cost JSON inspector. The prototype does not justify changing Ratatui versions or the product lockfile.

## Conditional tasks

- T06 deferred: T01 did not establish a need for simultaneous backend comparison; native metrics widgets are already present.
- T07 deferred: multiline editing need is visible in source, but this experiment is gated on T05 and no editor dependency was tested.
- T08 deferred: the static effect review is recorded, but motion and text legibility need terminal observation. `tui-pantry`, Opaline and `tui-nodes` have no demonstrated need here.

## Reproduction and verification

The working lab was `target/debug/tui-visual-lab/`. Source and lock are archived in `artifacts/lab/`, with a relative path to `src/crates/jevalan-events`. Commands ran with `CARGO_TARGET_DIR` under the authorized temp directory:

- `cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml` — 8 passed, 0 failed.
- `cargo check --manifest-path target/debug/tui-visual-lab/Cargo.toml` — passed.
- `cargo fmt --manifest-path target/debug/tui-visual-lab/Cargo.toml -- --check` — passed.
- `cargo run --manifest-path target/debug/tui-visual-lab/Cargo.toml` — PTY smoke exited 0; no screenshot.

The initial offline probe failed before download authorization and remains in `artifacts/logs/t04-offline.txt`; the later fetch/build was authorized. No product source, manifest, lockfile, flow, signal, daemon, event protocol, or CLI was changed. No commit was created.
