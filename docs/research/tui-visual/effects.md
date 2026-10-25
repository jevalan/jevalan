# Effects and secondary tools

T08 static review only; motion and terminal legibility remain unverified because no interactive terminal is exposed.

The existing `jevalan-tui` effect mapping covers denied requests, client join/leave, and backend-down events. `Cue::Error` has no effect mapping. Existing tests exercise cue mapping/finish behavior, not whether text remains legible during and after animation. The current plan is to keep the same event facts visible in `off`, `events`, and `full`; no effects were changed and no new dependency was added.

| Item | Decision | Evidence / limitation |
|---|---|---|
| Existing effects | Retain for now; inspect in terminal later | Static mapping/tests only; no motion or legibility observation |
| `tui-pantry` | Defer | A single isolated lab screen is sufficient for the current comparison |
| Opaline | Defer | No theme-selection requirement found; project already centralizes theme |
| `tui-nodes` | Defer | No concrete need to replace/supplement existing `rataflow` graph |

Do not treat unit tests or TestBackend output as proof of real animation behavior. If T05 becomes available, use a deterministic local event sequence and compare off/events/full while checking that the underlying fact remains readable.
