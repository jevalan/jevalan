# Inspector prototype

T04 is complete in an isolated package. The package source and lockfile are archived under `artifacts/lab/`; the working copy was built under `target/debug/tui-visual-lab/`. It depends on exact Ratatui 0.30.2 and `tui-tree-widget` 0.24.1, plus the local `jevalan-events` crate to construct real event metadata and Crossterm for terminal input. It does not depend on the daemon or product TUI package.

## Data and behavior

Each fixture is constructed with `jevalan_events::new_event`. F01/F02 take their `NodeEnd.answer` directly as `serde_json::Value`. F03 takes `signals` and stored `rule` from a `NodeAudit`; both display modes receive the same value derived from that event. The header keeps event kind, trace ID, sequence, fixture, and event context.

`Tab` switches JSON/tree modes; `[` and `]` select fixtures and reset scroll/selection; arrows scroll JSON or navigate/open/close tree nodes; left/right shift JSON horizontally; PageUp/PageDown scroll the visible JSON or selected-value detail; `q`/Esc exits. The JSON uses bounded Ratatui `Paragraph` scrolling. Tree identifiers are typed path segments (`Root`, object key, array index), and the separate detail pane renders the complete selected value rather than relying on the abbreviated tree label.

## Verification

- `cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml`: 8 passed, 0 failed.
- Tests cover duplicate keys at distinct full routes, F01 null/false/0/empty distinction and deep target, F02 300 Unicode scalars including the final `x`, F03 signal/rule fields, bounded empty/short/long scrolling, selection reset on fixture change, and headless render of all three fixtures in both modes at 0x0, 1x1, 2x2 and 80x24.
- `cargo check --manifest-path target/debug/tui-visual-lab/Cargo.toml`: passed.
- `cargo fmt --manifest-path target/debug/tui-visual-lab/Cargo.toml -- --check`: passed.
- A real Crossterm PTY smoke with `cargo run` showed JSON F01, `Tab` to the F01 tree, `]` to F02, and `q` exit with code 0 and terminal restoration. The smoke predates the final header/footer height adjustment; it is not screenshot evidence.

The first offline attempt (before crate-download authorization) failed at resolution because the tree crate was absent from the local index; its exact log remains in `artifacts/logs/t04-offline.txt`. After authorization, Cargo fetched/resolved dependencies and all checks above passed.

## T05 boundary

This is sufficient for T04 headless acceptance and a short terminal interaction smoke. T05 is still blocked/partial: no screenshot path is exposed for the PTY; no exact terminal dimensions were recorded; F01 target traversal, final F02 scalar, F03 lookup, resize, per-mode timing, or human legibility feedback were completed. No TestBackend output is represented as visual evidence. Do not integrate the widget into `TraceScreen` from this experiment.
