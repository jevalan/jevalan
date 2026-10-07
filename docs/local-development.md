# Local Development Guide

## Rust TUI (preview)

### Running the Dashboard

The Rust TUI is the primary interface for the jevalon decision hub. Launch it with:

```bash
cargo run -p jevalon -- tui --fake
```

This command starts the dashboard with simulated traffic. The following options customize the simulation:

- `--fx {off|events|full}`: Visual effects mode. Default is `events` (can also be set via `JEVALON_FX` environment variable).
  - `off`: No visual effects.
  - `events`: Highlight incoming events and decision verdicts.
  - `full`: Full animation suite (topology motion, confidence scoring animations, etc.).
- `--fake-rate N`: Simulated requests per second. Default is `2.0`.
- `--fake-seed N`: Random seed for reproducibility. Omit for a different sequence each run.

Example with custom parameters:

```bash
cargo run -p jevalon -- tui --fake --fx full --fake-rate 5.0 --fake-seed 12345
```

Or using the environment variable:

```bash
JEVALON_FX=full cargo run -p jevalon -- tui --fake --fake-rate 1.0
```

### Global Keys

These keys work across all screens:

| Key | Action |
|-----|--------|
| `q` | Exit the dashboard |
| `?` | Show help overlay |
| `f` | Cycle through visual effects: `off` → `events` → `full` |
| `p` | Pause/resume event processing |
| `esc` | Navigate back to the previous screen |

### Dashboard Screen

Primary view showing topology, metrics, and decision feed.

**Navigation:**

| Key | Action |
|-----|--------|
| `tab` | Switch focus between topology and decision feed |
| `↑↓←→` or `hjkl` | Move the topology view (when focused) |
| `+ -` | Zoom in/out on the topology |
| `0` | Reset zoom and center the topology |
| `n` / `N` | Jump to next/previous node |
| `↑↓` | Navigate decisions in the feed (when focused) |
| `enter` | Open trace details for the selected decision |

### Trace Screen

Displays the event timeline for a decision trace.

| Key | Action |
|-----|--------|
| `↑↓` | Scroll through events |
| `esc` | Return to dashboard |

### Windows-Specific Notes

On Windows with Git Bash, the linker shipped with Git Bash shadows the MSVC linker. Always use the following PATH override when running cargo:

```bash
cd /e/workspace/personal/jevalon-rust-tui && PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo build
```

This ensures the correct linker is used by temporarily adjusting the PATH to prioritize cargo's directory and Windows system binaries.

### Verification Checklist

Before committing changes, verify code quality with:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three commands must pass without errors or warnings.
