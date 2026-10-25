# Baseline procedure and capture record

The deterministic JSON/tree laboratory is now built and tested. A short interactive PTY smoke was completed, but no terminal screenshot has been captured. TestBackend rendering and PTY text output are not screenshots and do not complete the T05 capture matrix.

## Commands and scope

The product fake scenario remains useful only for its real scalar events:

```powershell
cargo run -p jevalan -- tui --fake
```

F01/F02/F03 use the isolated lab; these synthetic fixtures are not emitted by `--fake`. From the repository `target/debug` directory:

```powershell
cargo test --manifest-path target/debug/tui-visual-lab/Cargo.toml
cargo run --manifest-path target/debug/tui-visual-lab/Cargo.toml
```

T04 validation also ran `cargo check` and `cargo fmt -- --check` for the isolated manifest. Dependency lock and small package source are archived in `artifacts/lab/`. No product manifest or lock was changed.

## Observation matrix

| Fixture / size | Command + mode | Keys / steps | Expected | Observed | Screenshot | Status |
|---|---|---|---|---|---|---|
| F01 / not measured | isolated lab, JSON | Initial screen | Event context and JSON answer | PTY output showed synthetic F01, NODE_END, trace `synthetic-f01`, seq 1, JSON body | none | partial-pty-smoke |
| F01 / not measured | isolated lab, tree | Tab | Same event/value as JSON, expandable tree | PTY output showed the tree root and nested branch nodes | none | partial-pty-smoke |
| F02 / not measured | isolated lab, tree | `]` | Switch fixture, preserve event context, full value accessible in detail | PTY output showed F02 and Unicode prefix followed by repeated `x`; no navigation to final scalar was recorded | none | partial-pty-smoke |
| F03 / not measured | isolated lab | Not exercised in PTY | Locate all signals and stored rule | F03 data and both render modes covered by unit/headless tests only | none | pending-terminal |
| F01 / 80x24, 120x40, 160x50 | isolated lab | Navigate/resize | Find target and retain selection | Headless test rendered F01 at 80x24 and tiny areas; no terminal resize/session observation | none | pending-terminal |
| F02 / 80x24, 120x40, 160x50 | isolated lab | Page to final scalar | Verify full Unicode content | F02 exact value tested; terminal end traversal not run | none | pending-terminal |

## PTY evidence and limits

`exec_command(tty:true)` provided real Crossterm terminal input/output without launching a GUI. The short sequence was initial JSON F01 → Tab → F01 tree → `]` → F02 → `q`. Exit code was 0 and terminal restoration sequences were observed. This run happened before the final one-row header/footer adjustment. No exact dimensions, screenshots, target path traversal, resize behavior, F03 terminal lookup, measurement timings, or human legibility feedback were captured. The complete smoke note is in `artifacts/logs/t05-pty-smoke.txt`.
