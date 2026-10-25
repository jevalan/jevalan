# Metrics comparison

Decision: deferred. T01 inspected `src/crates/jevalan-tui/src/screens/metrics.rs` and Store. The current screen presents a selected backend's detail; T01 did not establish a requirement to compare multiple backends simultaneously. The conditional T06 entry criterion is therefore unmet.

Store evidence is limited to calls, failures, last duration and a mean computed from successful responses; its latency series uses 60-second buckets with `None` where there is no sample. A future view must preserve those definitions, show the sample/no-data case explicitly, and must not invent percentiles, rates, or zero latency for an empty backend.

Native Ratatui Sparkline is already used, and BarChart is available. `tui-bar-graph 0.3.6` is only compatible-declared; it was not fetched or built. No chart prototype, sample-size label, or visual comparison was implemented. Revisit only if a concrete simultaneous comparison task is established.
