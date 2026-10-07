//! Estado derivado de los eventos: trazas completas y métricas. Lógica pura.

use jevalon_events::{Event, EventKind, Verdict};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

pub const MAX_TRACES: usize = 500;
pub const MAX_DECISIONS: usize = 200;
pub const RATE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct TraceRecord {
    pub trace_id: String,
    pub client: Option<String>,
    /// Eventos ordenados por `seq`, con el instante de llegada.
    pub events: Vec<(Instant, Event)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub trace_id: String,
    pub ts: String,
    pub at: Instant,
    pub verdict: Verdict,
    pub client: String,
    pub hook: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineStats {
    pub calls: u64,
    pub failures: u64,
    pub last_ms: Option<i64>,
    total_ms: i64,
    responses: u64,
}

impl EngineStats {
    pub fn avg_ms(&self) -> Option<f64> {
        (self.responses > 0).then(|| self.total_ms as f64 / self.responses as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientStats {
    pub requests: u64,
    pub last_seen: Instant,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VerdictCounts {
    pub allow: u64,
    pub deny: u64,
    pub abstain: u64,
}

impl VerdictCounts {
    fn add(&mut self, v: Verdict) {
        match v {
            Verdict::Allow => self.allow += 1,
            Verdict::Deny => self.deny += 1,
            Verdict::Abstain => self.abstain += 1,
        }
    }

    pub fn total(&self) -> u64 {
        self.allow + self.deny + self.abstain
    }

    /// Porcentaje entero (0-100) de un veredicto; 0 si no hay datos.
    pub fn pct(&self, v: Verdict) -> u64 {
        let n = match v {
            Verdict::Allow => self.allow,
            Verdict::Deny => self.deny,
            Verdict::Abstain => self.abstain,
        };
        if self.total() == 0 { 0 } else { (n * 100 + self.total() / 2) / self.total() }
    }
}

#[derive(Debug, Default)]
pub struct Store {
    traces: HashMap<String, TraceRecord>,
    order: VecDeque<String>,
    decisions: VecDeque<Decision>,
    requests: VecDeque<Instant>,
    verdicts: VerdictCounts,
    hooks: BTreeMap<String, VerdictCounts>,
    engines: BTreeMap<String, EngineStats>,
    clients: BTreeMap<String, ClientStats>,
    errors: u64,
    lagged: i64,
    dropped: u64,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Guarda el evento en su traza. Devuelve `false` si (`trace_id`, `seq`) ya se había visto.
    pub fn ingest(&mut self, e: Event, now: Instant) -> bool {
        if !self.traces.contains_key(&e.trace_id) {
            if self.order.len() == MAX_TRACES
                && let Some(old) = self.order.pop_front()
            {
                self.traces.remove(&old);
            }
            self.order.push_back(e.trace_id.clone());
            self.traces.insert(
                e.trace_id.clone(),
                TraceRecord { trace_id: e.trace_id.clone(), client: None, events: Vec::new() },
            );
        }
        let trace = self.traces.get_mut(&e.trace_id).expect("traza recién insertada");
        let pos = match trace.events.binary_search_by_key(&e.seq, |(_, ev)| ev.seq) {
            Ok(_) => return false,
            Err(pos) => pos,
        };

        match &e.kind {
            EventKind::RequestReceived { client, .. } => {
                trace.client = Some(client.clone());
                self.requests.push_back(now);
                let stats = self.clients.entry(client.clone()).or_insert(ClientStats { requests: 0, last_seen: now });
                stats.requests += 1;
                stats.last_seen = now;
            }
            EventKind::HookEnd { hook, verdict, .. } => {
                self.hooks.entry(hook.clone()).or_default().add(*verdict);
            }
            EventKind::EngineRequest { engine, .. } => {
                self.engines.entry(engine.clone()).or_default().calls += 1;
            }
            EventKind::EngineResponse { engine, ok, duration_ms, .. } => {
                let stats = self.engines.entry(engine.clone()).or_default();
                if !ok {
                    stats.failures += 1;
                }
                stats.last_ms = Some(*duration_ms);
                stats.total_ms += duration_ms;
                stats.responses += 1;
            }
            EventKind::DecisionMade { verdict, confidence, stops_at, .. } => {
                self.verdicts.add(*verdict);
                let hook = if stops_at.is_empty() {
                    trace
                        .events
                        .iter()
                        .rev()
                        .find_map(|(_, ev)| match &ev.kind {
                            EventKind::HookEnd { hook, .. } => Some(hook.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "-".into())
                } else {
                    stops_at.clone()
                };
                if self.decisions.len() == MAX_DECISIONS {
                    self.decisions.pop_back();
                }
                self.decisions.push_front(Decision {
                    trace_id: e.trace_id.clone(),
                    ts: e.ts.clone(),
                    at: now,
                    verdict: *verdict,
                    client: trace.client.clone().unwrap_or_else(|| "?".into()),
                    hook,
                    confidence: *confidence,
                });
            }
            EventKind::Error { .. } => self.errors += 1,
            EventKind::Lagged { dropped } => self.lagged += dropped,
            EventKind::HookStart { .. } | EventKind::Routed { .. } | EventKind::ConfidenceScore { .. } => {}
        }

        trace.events.insert(pos, (now, e));
        while self.requests.front().is_some_and(|t| now.duration_since(*t) > RATE_WINDOW) {
            self.requests.pop_front();
        }
        true
    }

    /// Cuenta un evento que no se pudo deserializar.
    pub fn note_dropped(&mut self) {
        self.dropped += 1;
    }

    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    pub fn lagged(&self) -> i64 {
        self.lagged
    }

    pub fn errors(&self) -> u64 {
        self.errors
    }

    pub fn trace(&self, trace_id: &str) -> Option<&TraceRecord> {
        self.traces.get(trace_id)
    }

    pub fn trace_count(&self) -> usize {
        self.traces.len()
    }

    /// Decisiones recientes, de la más nueva a la más antigua.
    pub fn decisions(&self) -> impl Iterator<Item = &Decision> {
        self.decisions.iter()
    }

    pub fn verdicts(&self) -> VerdictCounts {
        self.verdicts
    }

    pub fn hook(&self, name: &str) -> Option<VerdictCounts> {
        self.hooks.get(name).copied()
    }

    pub fn engine(&self, name: &str) -> Option<&EngineStats> {
        self.engines.get(name)
    }

    pub fn client(&self, name: &str) -> Option<&ClientStats> {
        self.clients.get(name)
    }

    /// Peticiones por segundo, media de los últimos 5 s.
    pub fn rate(&self, now: Instant) -> f64 {
        let n = self.requests.iter().filter(|t| now.duration_since(**t) < Duration::from_secs(5)).count();
        n as f64 / 5.0
    }

    /// Peticiones por segundo de los últimos 60 s, de la más antigua a la más reciente.
    pub fn sparkline(&self, now: Instant) -> Vec<u64> {
        let mut buckets = vec![0u64; 60];
        for t in &self.requests {
            let ago = now.duration_since(*t).as_secs() as usize;
            if ago < 60 {
                buckets[59 - ago] += 1;
            }
        }
        buckets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jevalon_events::SCHEMA_VERSION;

    fn ev(trace: &str, seq: u64, kind: EventKind) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: format!("{trace}-{seq}"),
            ts: "2026-10-07T12:00:00Z".into(),
            trace_id: trace.into(),
            seq,
            source: "test".into(),
            kind,
        }
    }

    fn req(trace: &str, client: &str) -> Event {
        ev(trace, 1, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() })
    }

    fn hook_end(trace: &str, seq: u64, hook: &str, verdict: Verdict) -> Event {
        ev(trace, seq, EventKind::HookEnd { hook: hook.into(), verdict, duration_ms: 3 })
    }

    fn decision(trace: &str, seq: u64, verdict: Verdict, stops_at: &str) -> Event {
        ev(trace, seq, EventKind::DecisionMade { verdict, confidence: 0.8, stops_at: stops_at.into(), route: None })
    }

    #[test]
    fn ingest_orders_by_seq_and_ignores_duplicates() {
        let mut s = Store::new();
        let now = Instant::now();
        assert!(s.ingest(hook_end("t", 3, "is-malicious", Verdict::Allow), now));
        assert!(s.ingest(req("t", "crush"), now));
        assert!(!s.ingest(req("t", "crush"), now));
        let seqs: Vec<u64> = s.trace("t").unwrap().events.iter().map(|(_, e)| e.seq).collect();
        assert_eq!(seqs, vec![1, 3]);
        assert_eq!(s.trace("t").unwrap().client.as_deref(), Some("crush"));
        assert_eq!(s.client("crush").unwrap().requests, 1);
    }

    #[test]
    fn decisions_record_client_and_deciding_hook() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(req("a", "crush"), now);
        s.ingest(hook_end("a", 2, "jev-belay", Verdict::Allow), now);
        s.ingest(decision("a", 3, Verdict::Allow, ""), now);
        s.ingest(req("b", "vscode"), now);
        s.ingest(decision("b", 2, Verdict::Deny, "is-malicious"), now);
        let d: Vec<&Decision> = s.decisions().collect();
        assert_eq!(d[0].trace_id, "b");
        assert_eq!(d[0].hook, "is-malicious");
        assert_eq!(d[0].client, "vscode");
        assert_eq!(d[1].hook, "jev-belay");
        assert_eq!(s.verdicts(), VerdictCounts { allow: 1, deny: 1, abstain: 0 });
        assert_eq!(s.verdicts().pct(Verdict::Deny), 50);
        assert_eq!(s.hook("jev-belay"), Some(VerdictCounts { allow: 1, deny: 0, abstain: 0 }));
    }

    #[test]
    fn decision_without_hooks_or_request_uses_placeholders() {
        let mut s = Store::new();
        s.ingest(decision("x", 1, Verdict::Abstain, ""), Instant::now());
        let d = s.decisions().next().unwrap();
        assert_eq!((d.client.as_str(), d.hook.as_str()), ("?", "-"));
    }

    #[test]
    fn engine_stats_track_calls_failures_and_latency() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(ev("t", 1, EventKind::EngineRequest { engine: "jev".into(), hook: "h".into() }), now);
        s.ingest(
            ev(
                "t",
                2,
                EventKind::EngineResponse { engine: "jev".into(), hook: "h".into(), ok: true, duration_ms: 100 },
            ),
            now,
        );
        s.ingest(ev("t", 3, EventKind::EngineRequest { engine: "jev".into(), hook: "h".into() }), now);
        s.ingest(
            ev(
                "t",
                4,
                EventKind::EngineResponse { engine: "jev".into(), hook: "h".into(), ok: false, duration_ms: 800 },
            ),
            now,
        );
        let e = s.engine("jev").unwrap();
        assert_eq!((e.calls, e.failures, e.last_ms), (2, 1, Some(800)));
        assert_eq!(e.avg_ms(), Some(450.0));
        assert!(s.engine("laya").is_none());
    }

    #[test]
    fn errors_lagged_and_dropped_are_counted() {
        let mut s = Store::new();
        let now = Instant::now();
        s.ingest(ev("t", 1, EventKind::Error { stage: "h".into(), message: "m".into() }), now);
        s.ingest(ev("t", 2, EventKind::Lagged { dropped: 3 }), now);
        s.note_dropped();
        assert_eq!((s.errors(), s.lagged(), s.dropped()), (1, 3, 1));
    }

    #[test]
    fn rate_and_sparkline_use_a_sliding_window() {
        let mut s = Store::new();
        let t0 = Instant::now();
        s.ingest(req("old", "crush"), t0);
        let later = t0 + Duration::from_secs(61);
        for i in 0..10 {
            s.ingest(req(&format!("n{i}"), "crush"), later);
        }
        assert_eq!(s.rate(later), 2.0);
        let spark = s.sparkline(later);
        assert_eq!(spark.len(), 60);
        assert_eq!(spark[59], 10);
        assert_eq!(spark.iter().sum::<u64>(), 10, "la petición de hace 61 s queda fuera");
    }

    #[test]
    fn oldest_trace_is_evicted_beyond_the_cap() {
        let mut s = Store::new();
        let now = Instant::now();
        for i in 0..=MAX_TRACES {
            s.ingest(req(&format!("t{i}"), "crush"), now);
        }
        assert_eq!(s.trace_count(), MAX_TRACES);
        assert!(s.trace("t0").is_none());
        assert!(s.trace(&format!("t{MAX_TRACES}")).is_some());
    }

    #[test]
    fn decisions_are_capped() {
        let mut s = Store::new();
        let now = Instant::now();
        for i in 0..MAX_DECISIONS + 5 {
            s.ingest(decision(&format!("t{i}"), 1, Verdict::Allow, ""), now);
        }
        assert_eq!(s.decisions().count(), MAX_DECISIONS);
        assert_eq!(s.decisions().next().unwrap().trace_id, format!("t{}", MAX_DECISIONS + 4));
    }
}
