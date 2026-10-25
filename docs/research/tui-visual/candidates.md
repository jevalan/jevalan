# Candidate feasibility

Research date: 2026-10-16. Candidate metadata was reviewed from primary sources; the selected tree candidate was subsequently compiled in the isolated T04 lab. `compatible-declared` means published version constraints appear compatible with the checked-out product lockfile, before compilation evidence.

## Summary

| Candidate | Exact version | Ratatui requirement | Local classification | Decision |
|---|---:|---|---|---|
| `tui-tree-widget` | 0.24.1 | `ratatui-core ^0.1.0`, `ratatui-widgets ^0.3.0` | compiled | T04 isolated lab builds/tests with Ratatui 0.30.2; no product integration |
| `tui-scrollview` | 0.6.7 | `ratatui-core 0.1`, `ratatui-widgets 0.3` (workspace constraints) | compatible-declared | Defer; native bounded scrolling is enough for current JSON pane |
| `ratatui-textarea` | 0.9.3 | core `0.1.1`, widgets `0.3.1` | compatible-declared | Candidate for future isolated T07 only; no download now |
| `tui-bar-graph` | 0.3.6 | core `0.1` | compatible-declared | Defer; native Ratatui BarChart/Sparkline already exist and T06 gate is unmet |

Checked-out `Cargo.lock` resolves Ratatui 0.30.2, `ratatui-core` 0.1.2, and `ratatui-widgets` 0.3.2. These satisfy the declared lower bounds above. Only the selected tree candidate was fetched for the isolated lab after explicit authorization; no candidate was added to a product manifest.

## `tui-tree-widget` 0.24.1

- Sources: [published docs](https://docs.rs/tui-tree-widget/0.24.1/tui_tree_widget/), [`TreeState`](https://docs.rs/tui-tree-widget/0.24.1/tui_tree_widget/struct.TreeState.html), [official repository manifest](https://github.com/EdJoPaTo/tui-rs-tree-widget/blob/main/Cargo.toml), [0.24.1 package metadata](https://docs.rs/crate/tui-tree-widget/0.24.1).
- The manifest declares edition 2024, Rust 1.86, MIT, and dependencies on `ratatui-core ^0.1.0`, `ratatui-widgets ^0.3.0` and `unicode-width ^0.2`; defaults are disabled for the Ratatui crates. Its test setup uses Ratatui 0.30.
- `TreeState` retains selected/open item paths; its documented operations include selection, open/close, directional navigation and keeping the selection in view. The application must route its own key events and maintain a stable full path for duplicate keys; the widget does not create domain event identity.
- Recent exact release: 0.24.1 dated 2026-08-09 in package/release metadata. This is recent evidence of maintenance, not a quality claim.
- Cost for the isolated lab: one package dependency, JSON-to-tree conversion preserving object/array type and full route identity, key mapping, and a separate scrollable selected-value detail pane. Tree rendering does not itself satisfy the full-value detail requirement.
- Classification: `compiled` in the isolated T04 package against Ratatui 0.30.2. Keyboard behavior received only a short PTY smoke; T05 remains incomplete.

## `tui-scrollview` 0.6.7

- Sources: [official Ratatui widgets repository](https://github.com/ratatui/tui-widgets), [official package manifest](https://github.com/ratatui/tui-widgets/blob/main/tui-scrollview/Cargo.toml), [workspace manifest](https://github.com/ratatui/tui-widgets/blob/main/Cargo.toml), [published API](https://docs.rs/tui-scrollview/0.6.7/tui_scrollview/).
- The official workspace declares edition 2024, Rust 1.88 and MIT OR Apache-2.0. The package uses Ratatui core/widgets 0.1/0.3 workspace constraints and `indoc`; current lock versions satisfy those declarations.
- It provides a scrollable buffer/view with vertical and horizontal offsets and visibility control. It does not own application focus or keyboard navigation; the caller maps keys and bounds state.
- Version 0.6.7 adds a stateful-by-reference rendering path in the release notes; the repository is the current home for Ratatui community widgets. Exact release date is omitted here because the reviewed source did not establish it consistently.
- Cost: one dependency and a wrapper around content rendering plus offset state. For the current JSON pane, Ratatui `Paragraph` already exposes scrolling, so this adds little demonstrated value.
- Classification: `compatible-declared`; not compiled. Defer.

## `ratatui-textarea` 0.9.3

- Sources: [0.9.3 package metadata](https://docs.rs/crate/ratatui-textarea/0.9.3), [public API](https://docs.rs/ratatui-textarea/0.9.3/ratatui_textarea/), [official manifest](https://github.com/ratatui/ratatui-textarea/blob/main/Cargo.toml).
- Package metadata gives release date 2026-10-05, edition 2024, Rust 1.86 and MIT. The manifest requires `ratatui-core 0.1.1` and `ratatui-widgets 0.3.1`; optional Crossterm integration is 0.1.1. It also declares Unicode segmentation/width support; optional regex/serde and other features should remain disabled unless needed.
- The widget supports multiple lines, cursor movement, selection, Unicode-aware editing, and line extraction. Its default Enter inserts a newline. The app must intercept Ctrl+Enter to confirm and Esc to cancel before forwarding other keys; the jevalan edit field still owns the draft/original boundary and must receive a returned `String` only.
- Cost: one dependency plus adapting the existing focused-string widget to initialize/extract lines and route confirmation/cancellation. It must not take over validation or saving.
- Classification: `compatible-declared`; no prototype or build. T07 remains deferred behind T05.

## `tui-bar-graph` 0.3.6

- Sources: [0.3.6 manifest](https://docs.rs/crate/tui-bar-graph/0.3.6/source/Cargo.toml), [published API](https://docs.rs/tui-bar-graph/0.3.6/tui_bar_graph/), [official Ratatui widgets repository](https://github.com/ratatui/tui-widgets).
- Published manifest declares edition 2024, Rust 1.88 and MIT OR Apache-2.0. It depends on `ratatui-core 0.1`, `colorgrad 0.8`, `document-features 0.2.11`, and `strum 0.28` with derives; its default `std` feature does not supply a need identified here.
- It provides colored bar-graph rendering (including Braille/block-oriented styles), but no domain comparison or focus model. Store already exposes native Ratatui Sparkline and current per-node summaries; Ratatui also has BarChart.
- Cost: additional dependency tree and data/style mapping for no demonstrated feature requirement. T06's prerequisite, a need for simultaneous backend comparison, is absent in T01.
- Classification: `compatible-declared`; not compiled. Defer.

## Other named tools

- `tui-pantry`: deferred. T01 found no lab workflow that requires a broader widget showcase; the T04 lab can remain one small screen.
- Opaline: deferred. No theme-selection requirement was found; jevalan already centralizes its theme.
- `tui-nodes`: deferred. The product already uses `rataflow`; no concrete limitation justifies replacing or supplementing it.

## T04 command and authorization gate

The isolated package pins `ratatui = 0.30.2` and `tui-tree-widget = 0.24.1` and uses the plan's command from the repository root:

```powershell
cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml
cargo run --manifest-path target/debug/tui-visual-lab/Cargo.toml
```

The explicit download authorization was provided for this isolated lab. The dependencies were resolved and compiled. The exact lockfile and source are archived in `artifacts/lab/`; no product dependency or lockfile changed.
