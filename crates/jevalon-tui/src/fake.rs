//! Generador de trazas ficticias: una parte pura y determinista, y otra con hilo.

use jevalon_events::{Event, EventKind, SCHEMA_VERSION, Verdict};
use std::time::Duration;

pub const HOOKS: [&str; 3] = ["is-malicious", "jev-skill-router", "jev-belay"];
pub const ENGINES: [&str; 2] = ["jev", "laya"];

/// (cliente, peso, segundos activo, segundos callado); callado 0 = siempre activo.
const RHYTHM: [(&str, u64, u64, u64); 8] = [
    ("crush", 6, 1, 0),
    ("vscode", 5, 1, 0),
    ("cli", 3, 40, 40),
    ("ci-bot", 2, 25, 50),
    ("script-a", 2, 20, 45),
    ("script-b", 2, 30, 35),
    ("notebook", 1, 35, 60),
    ("cron", 1, 15, 45),
];

const ROUTES: [&str; 4] = ["code-edit", "search", "shell", "explain"];

/// SplitMix64: determinista y sin dependencias.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniforme en [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Entero uniforme en [lo, hi].
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next_u64() % (hi - lo + 1)
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

pub fn engine_for(hook: &str) -> &'static str {
    if hook == "is-malicious" { "jev" } else { "laya" }
}

/// Clientes activos en el segundo `elapsed` según su ritmo.
pub fn active_clients(elapsed: Duration) -> Vec<&'static str> {
    let s = elapsed.as_secs();
    RHYTHM
        .iter()
        .enumerate()
        .filter(|(i, (_, _, on, off))| *off == 0 || (s + *i as u64 * 7) % (on + off) < *on)
        .map(|(_, (name, ..))| *name)
        .collect()
}

/// Elige un cliente activo, ponderado por su peso.
pub fn pick_client(rng: &mut Rng, elapsed: Duration) -> &'static str {
    let active = active_clients(elapsed);
    let weight = |n: &str| RHYTHM.iter().find(|r| r.0 == n).map_or(1, |r| r.1);
    let total: u64 = active.iter().map(|n| weight(n)).sum();
    let mut roll = rng.range(0, total - 1);
    for name in &active {
        let w = weight(name);
        if roll < w {
            return name;
        }
        roll -= w;
    }
    active[0]
}

/// Motor caído en `elapsed`: jev de 90 a 100 s de cada 180 s; laya de 40 a 48 s de cada 150 s.
pub fn down_engine(elapsed: Duration) -> Option<&'static str> {
    let s = elapsed.as_secs();
    if (90..100).contains(&(s % 180)) {
        Some("jev")
    } else if (40..48).contains(&(s % 150)) {
        Some("laya")
    } else {
        None
    }
}

/// Genera una traza completa; cada evento va con su desfase desde el inicio de la traza.
pub fn trace(rng: &mut Rng, trace_id: &str, client: &str, down: Option<&str>) -> Vec<(Duration, Event)> {
    let mut out = Vec::new();
    let mut seq = 0u64;
    let mut push = |t: u64, kind: EventKind| {
        seq += 1;
        out.push((
            Duration::from_millis(t),
            Event {
                v: SCHEMA_VERSION,
                id: format!("{trace_id}-{seq}"),
                ts: String::new(),
                trace_id: trace_id.to_string(),
                seq,
                source: "fake".into(),
                kind,
            },
        ));
    };

    let mut t = 0u64;
    push(t, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() });
    let deny = rng.chance(0.10);
    let mut final_verdict = Verdict::Allow;
    let mut confidence = 0.0;
    let mut route = None;
    let mut stops_at = String::new();

    for (i, hook) in HOOKS.iter().enumerate() {
        t += rng.range(1, 5);
        let started = t;
        push(t, EventKind::HookStart { hook: (*hook).into(), input_digest: format!("{:016x}", rng.next_u64()) });

        let mut verdict = Verdict::Allow;
        if rng.chance(0.5) {
            let engine = engine_for(hook);
            t += 1;
            push(t, EventKind::EngineRequest { engine: engine.into(), hook: (*hook).into() });
            let ok = down != Some(engine) && !rng.chance(0.05);
            let dur = if ok { rng.range(50, 700) } else { 800 };
            t += dur;
            push(
                t,
                EventKind::EngineResponse { engine: engine.into(), hook: (*hook).into(), ok, duration_ms: dur as i64 },
            );
            if !ok {
                push(t, EventKind::Error { stage: (*hook).into(), message: format!("{engine}: timeout") });
                verdict = Verdict::Abstain;
            }
        }

        let score = if i == 0 && deny { 0.9 + rng.unit() * 0.09 } else { 0.6 + rng.unit() * 0.39 };
        push(t, EventKind::ConfidenceScore { hook: (*hook).into(), score });
        if i == 0 && deny {
            verdict = Verdict::Deny;
        }
        if *hook == "jev-skill-router" {
            let target = ROUTES[rng.range(0, ROUTES.len() as u64 - 1) as usize];
            route = Some(target.to_string());
            push(t, EventKind::Routed { target: target.into(), reason: "keyword".into() });
        }
        t += rng.range(1, 5);
        push(t, EventKind::HookEnd { hook: (*hook).into(), verdict, duration_ms: (t - started) as i64 });

        confidence = score;
        if verdict == Verdict::Deny {
            final_verdict = Verdict::Deny;
            stops_at = (*hook).into();
            break;
        }
        if i == HOOKS.len() - 1 && verdict == Verdict::Abstain {
            final_verdict = Verdict::Abstain;
        }
    }

    t += 1;
    push(t, EventKind::DecisionMade { verdict: final_verdict, confidence, stops_at, route });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(tr: &[(Duration, Event)]) -> Vec<&EventKind> {
        tr.iter().map(|(_, e)| &e.kind).collect()
    }

    #[test]
    fn same_seed_same_trace() {
        let a = trace(&mut Rng::new(42), "t1", "crush", None);
        let b = trace(&mut Rng::new(42), "t1", "crush", None);
        assert_eq!(a, b);
    }

    #[test]
    fn traces_are_well_formed() {
        for seed in 0..500 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            assert!(matches!(k[0], EventKind::RequestReceived { .. }), "seed {seed}");
            assert!(matches!(k[k.len() - 1], EventKind::DecisionMade { .. }), "seed {seed}");
            for (i, (_, e)) in tr.iter().enumerate() {
                assert_eq!(e.seq, i as u64 + 1, "seed {seed}");
                assert_eq!(e.trace_id, "t");
            }
            assert!(tr.windows(2).all(|w| w[0].0 <= w[1].0), "seed {seed}: offsets");
        }
    }

    #[test]
    fn deny_stops_the_pipeline() {
        let mut denies = 0;
        for seed in 0..1000 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            if let EventKind::DecisionMade { verdict: Verdict::Deny, stops_at, .. } = k[k.len() - 1] {
                denies += 1;
                assert_eq!(stops_at, "is-malicious");
                let starts = k.iter().filter(|e| matches!(e, EventKind::HookStart { .. })).count();
                assert_eq!(starts, 1, "seed {seed}");
            }
        }
        assert!((50..=150).contains(&denies), "denies = {denies}");
    }

    #[test]
    fn failed_engine_call_yields_error_and_abstain() {
        let mut failures = 0;
        for seed in 0..1000 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", None);
            let k = kinds(&tr);
            for (i, e) in k.iter().enumerate() {
                if let EventKind::EngineResponse { ok: false, hook, .. } = e {
                    failures += 1;
                    assert!(matches!(k[i + 1], EventKind::Error { stage, .. } if stage == hook));
                    let end = k[i..].iter().find_map(|e| match e {
                        EventKind::HookEnd { hook: h, verdict, .. } if h == hook => Some(*verdict),
                        _ => None,
                    });
                    assert!(matches!(end, Some(Verdict::Abstain | Verdict::Deny)), "seed {seed}");
                }
            }
        }
        assert!(failures > 0);
    }

    #[test]
    fn down_engine_always_fails() {
        for seed in 0..200 {
            let tr = trace(&mut Rng::new(seed), "t", "crush", Some("laya"));
            for (_, e) in &tr {
                if let EventKind::EngineResponse { engine, ok, .. } = &e.kind
                    && engine == "laya"
                {
                    assert!(!ok, "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn client_rhythm_shows_silence_and_crowds() {
        let active: Vec<Vec<&str>> = (0..600u64).map(|s| active_clients(Duration::from_secs(s))).collect();
        assert!(active.iter().all(|a| a.contains(&"crush")));
        assert!(active.iter().any(|a| a.len() > 5), "nunca hay más de 5 activos");
        for name in ["cli", "ci-bot", "script-a", "script-b", "notebook", "cron"] {
            let mut run = 0;
            let mut longest = 0;
            for a in &active {
                run = if a.contains(&name) { 0 } else { run + 1 };
                longest = longest.max(run);
            }
            assert!(longest > 30, "{name} nunca calla más de 30 s");
        }
    }

    #[test]
    fn pick_client_only_returns_active_clients() {
        let mut rng = Rng::new(7);
        for s in 0..300 {
            let at = Duration::from_secs(s);
            assert!(active_clients(at).contains(&pick_client(&mut rng, at)));
        }
    }

    #[test]
    fn engines_go_down_on_schedule() {
        assert_eq!(down_engine(Duration::from_secs(95)), Some("jev"));
        assert_eq!(down_engine(Duration::from_secs(44)), Some("laya"));
        assert_eq!(down_engine(Duration::from_secs(10)), None);
    }
}
