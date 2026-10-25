# Deterministic fixtures

These are synthetic test inputs for an isolated view only. They do not claim to be events emitted by `jevalan tui --fake`, and they do not change the event protocol.

| ID | Event/source | Fixed data | Expected check |
|---|---|---|---|
| F01 | `EventKind::NodeEnd.answer` | JSON below. Six object levels from `root` through `l6`; repeated key `value` in separate branches; an array of 20 entries; `null`, `false`, `0`, and `""`; Unicode target `objetivo-ñ-42` at `root.l1.l2.l3.l4.l5.l6.items[17].value`. | Locate the exact target while keeping event/node context. Distinguish all four empty/falsy values. Repeated `value` keys must resolve by full path. |
| F02 | `EventKind::NodeEnd.answer` | String defined exactly as `"ñ漢🙂" + "x" repeated 297 times` (300 Unicode scalar values). | Read the first and final characters without silent truncation. |
| F03 | `EventKind::NodeAudit` | `signals = { destructive: 0.2, privilege: false, repeated: { value: 1 } }`, `rule = Some(1)`. | Show every signal and display the winning rule as rule 2, following the existing one-based convention. |
| F04 | Two separate traces | A `NodeStart` without `NodeEnd`; a separate `Error { stage: "backend", message: "timeout" }` trace. | Pending node remains pending; error is visible; neither gains a fabricated answer. |
| F05 | Store with 120 ordered events | Stable `seq` values 1..=120, `Instant` values derived from one captured origin plus `seq` milliseconds, target `NodeEnd` at sequence 120. | Find the last event and retain its sequence, type and owning trace. |
| F06 | Backend response events | A: 2 good responses of 100 ms; B: 2 good responses of 300 ms and 1 failure; C: no response. All events use one stable origin for `now`. | Calls: A=2, B=3, C=0 if C is declared in topology; failures A=0/B=1; good-response means A=100 ms/B=300 ms; C has no mean (`None`/dash), never 0 ms. Denominator is successful latency samples as implied by Store's `responses` counter. |
| F07 | Copy of test fixture `src/crates/jevalan-flow/fixtures/tool-risk-local-v1.yaml`; inspect `risks.instructions` and `rm_root.when`. | The selected node has instructions with the fixture's existing long sentence; use a local copied fixture and replace only the instructions value in the test copy with `"línea uno\nlínea dos\nlínea tres"`. Keep the existing CEL expression unchanged. | Confirm exact lines, Unicode insertion, cancel restores the original value, and confirm returns the edited text to the existing draft path. Never open `config/flows/tool-risk-local.yaml` for editing. |

F01 value:

```json
{
  "root": {
    "value": "outer-value",
    "l1": {
      "value": null,
      "l2": {
        "value": false,
        "l3": {
          "value": 0,
          "l4": {
            "value": "",
            "l5": {
              "value": "branch-value",
              "l6": {
                "value": "deep-value",
                "items": [
                  0, 1, 2, 3, 4, 5, 6, 7, 8, 9,
                  10, 11, 12, 13, 14, 15, 16,
                  { "value": "objetivo-ñ-42" },
                  { "value": "otro-value" },
                  19
                ]
              }
            }
          }
        }
      }
    }
  }
}
```

`items` has exactly 20 elements. Depth is measured as the six named object levels (`l1` through `l6`); the wrapper `root` is context. The expected route to the target is `root.l1.l2.l3.l4.l5.l6.items[17].value`.

## Construction constraints

- Construct the same `serde_json::Value` that is stored in `NodeEnd.answer`; pass that value to both JSON and tree views.
- Use `jevalan_events::new_event` or the current event constructors for Event metadata, and `Store::ingest` with `Instant` values derived from one `Instant::now()` origin. Do not serialize `Instant` as wall-clock time.
- Label all of these rows as synthetic in the lab. Preserve real EventKind distinctions for F04; do not infer an answer from `detail()` or `answer_text()`.
- Use checked-in test fixture content for F07, copied to the lab. Do not read/copy/edit the operational flow under `config/flows/` for the exercise.
