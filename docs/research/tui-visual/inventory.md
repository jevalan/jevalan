# TUI behavior inventory

Static inspection of checkout HEAD `246e55fd0e4e98ce3911a455280f230f4a303dce` on 2026-10-16. This inventory is not visual or interactive validation. The codebase graph MCP server is not exposed in this session, so symbol discovery used `rg --files` and targeted `rg -n` searches.

## Event data and trace path

| Capability | Code and current behavior | Limitation / evidence state |
|---|---|---|
| Structured event payload | `src/crates/jevalan-events/src/v2.rs:10-20,30-151`: `Event` contains trace id, sequence and typed `EventKind`; `NodeEnd.answer` is `serde_json::Value`, `NodeAudit.signals` is a JSON map and `rule` is `Option<u32>`. Backend response carries status, success, duration and optional input tokens. | Payload schema supports nested JSON for answer and signals, including null/booleans/numbers/arrays/objects. Static schema evidence only; F01 shape has not been fed through the live TUI. No request body is retained in these event variants. |
| Event → Store | `src/crates/jevalan-tui/src/store.rs:26-31,98-128`: Store records events with arrival `Instant`, sorts by `seq`, and rejects duplicate sequence numbers per trace. `TraceRecord.events` preserves typed `Event` objects. | This is sufficient to select and inspect the actual event value in a prototype without reconstructing it from a string. Store's trace capacity is bounded (`MAX_TRACES`). Static only. |
| Trace screen → summary text | `src/crates/jevalan-tui/src/screens/trace.rs:32-70`: `answer_text` keeps scalar strings/numbers and uses JSON compact rendering for other values; `detail`/`audit_text` flatten event fields into strings. `path_lines` also turns node answers and audit signals into display lines (`:125-192`). | Nested JSON becomes one line; no structured selection, expansion, or detail panel exists. Long values can exceed allocated columns/terminal width. `rule` is rendered one-based. Static only. |
| Timeline | `trace.rs:212-238,241-~340`: `t` switches path/timeline; Up/Down mutate `scroll`. Timeline renders `Table` without a `TableState` or scroll offset. | Static finding: arrow keys change a variable that timeline rendering does not consume. Path view uses `Paragraph::scroll`, but its row list contains aggregated node/audit/outcome lines while Down is capped by raw event count. Reproduction is pending. |
| Path aggregation / incomplete events | `trace.rs:114-192`: NodeStart opens a row; BackendResponse records `ms`/success; NodeEnd closes it; Error closes an open node and prints error; an unclosed node is rendered as pending/failure based on response. Audit lines and decision outcome lines are additional rows. | Does not expose the source event identity for each aggregated line, so selection of a line cannot safely assume the same index as an event. No fabricated answer for an open node is added (`node_line` shows an ellipsis or em dash). Static only. |
| Trace tests | `trace.rs` unit tests cover `detail` by event kind, one-based audit rule, and TestBackend snapshots for path/timeline. Snapshot files are under `src/crates/jevalan-tui/src/screens/snapshots/`. | Existing tests prove rendered buffer strings for fixed cases, not keyboard scrolling, user legibility, resize stability, or animation. No tests were run for this research task. |

## Metrics

| Capability | Code and current behavior | Limitation / evidence state |
|---|---|---|
| Backend values | `src/crates/jevalan-tui/src/store.rs:57-70,137-155,298-329`: stats include calls, failures, latest latency, and average response latency. `avg_ms()` is absent when no responses exist. Series are 60 one-second buckets of successful-response means, with failures tracked separately. | There is no backend sample-count accessor; averages use response count internally. A future comparison must label its denominator carefully. `None` is distinct from zero. Static only. |
| Dashboard metric view | `src/crates/jevalan-tui/src/widgets/metrics.rs:1-106`: native `Sparkline` plus summary or detail for one selected `NodeId`; backend detail shows calls, failures, and mean. Tests assert known values and empty-backend `—`. | Does not compare several backends in one view. The need for simultaneous comparison has not been demonstrated; do not run T06 unless later task evidence establishes it. |
| Selection | Dashboard owns current selection/topology and passes one `NodeId` to metrics render. See `src/crates/jevalan-tui/src/screens/dashboard.rs` and `widgets/metrics.rs`. | No new navigation/API requirement established. Static only. |

## Flow editor

| Capability | Code and current behavior | Limitation / evidence state |
|---|---|---|
| Rows and fields | `src/crates/jevalan-edit/src/inspector.rs:7-89`: typed `Campo`/`Fila` values expose instructions, CEL `when`, thresholds, routes, backend/model and related fields. `Inspector` holds a row cursor and optional edit string (`:93-147`). | Cursor is clamped to the available rows, but there is no editor cursor or viewport state. Tests cover row mapping and basic append/pop/cancel. Static only. |
| Key routing | `src/crates/jevalan-edit/src/app.rs:120-179,191-203`: while editing, Enter commits to `Borrador.campo`, Esc cancels, Backspace pops the last Rust `char`, and `Char(c)` appends. Other keys—including arrows and a second line—are ignored in the edit branch. | Concrete multiline/cursor limitation for CEL/instructions. Backspace is Unicode-scalar-safe but not grapheme-aware; no paste path was found in this key handler. Not reproduced in terminal. |
| Inspector display | `src/crates/jevalan-edit/src/vista.rs:17-24,106-140,225-230`: minimum terminal size 76×20; row values are shortened to 80 characters and displayed as one Paragraph line per row. | Long values are truncated by `recorta`; no way to read beyond the shown prefix in the inspector. Editing still displays a truncated value. Static only. |
| Draft, validation, save | `src/crates/jevalan-edit/src/edicion.rs:34-47,83-110,163-205` owns draft and validation; `documento.rs:119-160` checks external changes and saves through patches; `patch.rs` preserves untouched sections/comments/line endings. `App::confirmar_campo` updates the draft and revalidates through existing logic. | A visual widget must return a String to the existing draft path; it must not replace validation or persistence. Existing editor/app and patch tests cover these protections. No product changes made. |
| Editor tests | `inspector.rs:150+`, `app.rs` tests, `patch.rs` tests. | Existing tests cover typed rows, key-driven edits, validation and patch preservation; no multiline editor, cursor movement, Unicode grapheme, or live resize acceptance test identified. No tests run. |

## Focus, resize, effects and helpers

- Shared TUI screen contract is `src/crates/jevalan-tui/src/screen.rs:17-110`: messages include Key, Mouse, Resize, Tick, Event and Status; `Ctx` owns Store/topology/flow activity and current FX mode. A screen receives events through `update` and paints through `draw`.
- The editor divides focus between graph, inspector and bottom band (`src/crates/jevalan-edit/src/app.rs:17-23,303+`); `Tab` changes focus and the focused block border is styled in `vista.rs:205-214`. There is no nested edit cursor/focus state.
- Existing helpers are substantial: native Ratatui `Paragraph`, `Table`, `Sparkline`; shared `theme`; flow graph via `rataflow`; and `tachyonfx` (`src/crates/jevalan-tui/src/fx.rs:13-143`). Current modes are `off/events/full`; cue effects cover denied, client join/leave, backend down, while `Cue::Error` produces no effect. `FxMode::Off` clears effects. Unit tests exercise effect mapping and state completion, but not perceived legibility or live animation.
- `src/crates/jevalan-tui/src/widgets/topology.rs` and `flow_graph.rs` already use the shared graph path; no concrete graph limitation is established, so `tui-nodes` remains deferred.
- Theme is centralized in `src/crates/jevalan-tui/src/theme.rs`; no configurable-theme requirement is present, so Opaline remains deferred.
- No new test framework or demo abstraction is justified by the current inventory. Existing TestBackend tests and snapshots suffice for static rendering checks; TUI behavior still requires a real terminal for keyboard/animation claims.

## Gate result

The current event model has a real structured value suitable for the tree-vs-JSON task: `NodeEnd.answer` is a `Value` and `NodeAudit.signals` is a typed map. A prototype can use that value directly from an `Event` held in `Store`. This passes T01's data gate for an isolated synthetic fixture; it does not show that the live `--fake` generator emits the complex F01 payload. Do not change the event protocol to manufacture a live scenario.

Recommended T02/T03 continuation: prepare F01/F02 around the current `NodeEnd.answer` shape; compare a single compatible tree candidate against a native JSON Paragraph implementation. Defer integration and all visual claims until T04/T05 have evidence.
