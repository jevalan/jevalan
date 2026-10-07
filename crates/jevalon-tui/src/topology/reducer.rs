use super::model::{CLIENT_GONE, Cue, EngineState, NodeId, Packet, PacketStatus, Topology, progress};
use jevalon_events::{Event, EventKind, Verdict};
use std::time::Instant;

impl Topology {
    /// Aplica un evento nuevo. Misma secuencia de (evento, now) → mismo modelo y mismos `Cue`.
    pub fn reduce(&mut self, e: &Event, now: Instant) -> Vec<Cue> {
        let mut cues = Vec::new();
        match &e.kind {
            EventKind::RequestReceived { client, .. } => {
                if self.clients.insert(client.clone(), now).is_none() {
                    cues.push(Cue::ClientJoined(client.clone()));
                }
                self.refresh_visible();
                self.trace_clients.insert(e.trace_id.clone(), client.clone());
                self.send(e, NodeId::Client(client.clone()), NodeId::Hub, PacketStatus::Ok, now);
            }
            EventKind::HookEnd { hook, verdict: Verdict::Deny, .. } => cues.push(Cue::Denied(hook.clone())),
            EventKind::HookEnd { hook, verdict, .. } => {
                let next = self.hooks.iter().position(|h| h == hook).and_then(|i| self.hooks.get(i + 1)).cloned();
                if let Some(next) = next {
                    let status = if *verdict == Verdict::Abstain { PacketStatus::Abstain } else { PacketStatus::Ok };
                    self.send(e, NodeId::Hook(hook.clone()), NodeId::Hook(next), status, now);
                }
            }
            EventKind::EngineRequest { engine, hook } => {
                self.engine_edges.insert((hook.clone(), engine.clone()));
                self.send(e, NodeId::Hook(hook.clone()), NodeId::Engine(engine.clone()), PacketStatus::Ok, now);
            }
            EventKind::EngineResponse { engine, hook, ok, .. } => {
                let status = if *ok { PacketStatus::Ok } else { PacketStatus::Failed };
                self.send(e, NodeId::Engine(engine.clone()), NodeId::Hook(hook.clone()), status, now);
                let new_state = if *ok { EngineState::Up } else { EngineState::Down };
                let old = self.engines.insert(engine.clone(), new_state);
                if new_state == EngineState::Down && old != Some(EngineState::Down) {
                    cues.push(Cue::EngineDown(engine.clone()));
                }
            }
            EventKind::DecisionMade { verdict, .. } => {
                if let Some(client) = self.trace_clients.remove(&e.trace_id) {
                    let status = match verdict {
                        Verdict::Allow => PacketStatus::Ok,
                        Verdict::Deny => PacketStatus::Denied,
                        Verdict::Abstain => PacketStatus::Abstain,
                    };
                    self.send(e, NodeId::Hub, NodeId::Client(client), status, now);
                }
            }
            EventKind::Error { stage, .. } => cues.push(Cue::Error(stage.clone())),
            EventKind::HookStart { .. }
            | EventKind::Routed { .. }
            | EventKind::ConfidenceScore { .. }
            | EventKind::Lagged { .. } => {}
        }
        cues
    }

    /// Caduca paquetes y despide a los clientes que llevan `CLIENT_GONE` sin hacer nada.
    pub fn tick(&mut self, now: Instant) -> Vec<Cue> {
        self.packets.retain(|p| progress(p, now) < 1.0);
        let gone: Vec<String> = self
            .clients
            .iter()
            .filter(|(_, last)| now.saturating_duration_since(**last) >= CLIENT_GONE)
            .map(|(n, _)| n.clone())
            .collect();
        for name in &gone {
            self.clients.remove(name);
        }
        if !gone.is_empty() {
            self.refresh_visible();
        }
        gone.into_iter().map(Cue::ClientLeft).collect()
    }

    fn send(&mut self, e: &Event, from: NodeId, to: NodeId, status: PacketStatus, now: Instant) {
        self.packets.push(Packet { trace_id: e.trace_id.clone(), from, to, started: now, status });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::{CLIENT_IDLE, ClientState, MAX_VISIBLE_CLIENTS, PACKET_TTL};
    use jevalon_events::SCHEMA_VERSION;
    use std::time::Duration;

    const HOOKS: [&str; 3] = ["is-malicious", "jev-skill-router", "jev-belay"];

    fn topo() -> Topology {
        Topology::new(&HOOKS, &["jev", "laya"])
    }

    fn ev(trace: &str, kind: EventKind) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: "x".into(),
            ts: String::new(),
            trace_id: trace.into(),
            seq: 1,
            source: "test".into(),
            kind,
        }
    }

    fn req(trace: &str, client: &str) -> Event {
        ev(trace, EventKind::RequestReceived { endpoint: "/v1/decide".into(), client: client.into() })
    }

    fn last(t: &Topology) -> &Packet {
        t.packets().last().expect("hay paquete")
    }

    #[test]
    fn request_spawns_client_and_inbound_packet() {
        let mut t = topo();
        let now = Instant::now();
        let cues = t.reduce(&req("a", "crush"), now);
        assert_eq!(cues, vec![Cue::ClientJoined("crush".into())]);
        assert_eq!(t.visible_clients(), ["crush"]);
        assert_eq!((last(&t).from.clone(), last(&t).to.clone()), (NodeId::Client("crush".into()), NodeId::Hub));
        assert!(t.reduce(&req("b", "crush"), now).is_empty(), "un cliente conocido no vuelve a entrar");
    }

    #[test]
    fn hook_end_moves_to_next_hook_or_flags_deny() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Allow, duration_ms: 1 }),
            now,
        );
        assert_eq!(last(&t).to, NodeId::Hook("jev-skill-router".into()));
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "jev-skill-router".into(), verdict: Verdict::Abstain, duration_ms: 1 }),
            now,
        );
        assert_eq!(last(&t).status, PacketStatus::Abstain);
        let before = t.packets().len();
        t.reduce(
            &ev("a", EventKind::HookEnd { hook: "jev-belay".into(), verdict: Verdict::Allow, duration_ms: 1 }),
            now,
        );
        assert_eq!(t.packets().len(), before, "el último hook no tiene siguiente");
        let cues = t.reduce(
            &ev("b", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 1 }),
            now,
        );
        assert_eq!(cues, vec![Cue::Denied("is-malicious".into())]);
        assert_eq!(t.packets().len(), before, "deny no lanza paquete");
    }

    #[test]
    fn engine_round_trip_creates_edge_and_tracks_state() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&ev("a", EventKind::EngineRequest { engine: "laya".into(), hook: "jev-belay".into() }), now);
        assert_eq!(t.engine_edges().collect::<Vec<_>>(), vec![("jev-belay", "laya")]);
        assert_eq!(last(&t).to, NodeId::Engine("laya".into()));
        let fail =
            EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: false, duration_ms: 800 };
        assert_eq!(t.reduce(&ev("a", fail.clone()), now), vec![Cue::EngineDown("laya".into())]);
        assert_eq!(last(&t).status, PacketStatus::Failed);
        assert_eq!(last(&t).to, NodeId::Hook("jev-belay".into()));
        assert!(t.reduce(&ev("b", fail), now).is_empty(), "ya estaba caído");
        let ok =
            EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: true, duration_ms: 90 };
        t.reduce(&ev("c", ok), now);
        assert!(t.engines().any(|(n, s)| n == "laya" && s == EngineState::Up));
    }

    #[test]
    fn decision_returns_to_the_asking_client() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "vscode"), now);
        let d = EventKind::DecisionMade {
            verdict: Verdict::Deny,
            confidence: 0.9,
            stops_at: "is-malicious".into(),
            route: None,
        };
        t.reduce(&ev("a", d.clone()), now);
        assert_eq!((last(&t).from.clone(), last(&t).to.clone()), (NodeId::Hub, NodeId::Client("vscode".into())));
        assert_eq!(last(&t).status, PacketStatus::Denied);
        let before = t.packets().len();
        t.reduce(&ev("unknown", d), now);
        assert_eq!(t.packets().len(), before, "sin cliente conocido no hay paquete de vuelta");
    }

    #[test]
    fn error_is_cued() {
        let mut t = topo();
        let cues =
            t.reduce(&ev("a", EventKind::Error { stage: "jev-belay".into(), message: "m".into() }), Instant::now());
        assert_eq!(cues, vec![Cue::Error("jev-belay".into())]);
    }

    #[test]
    fn packets_expire_after_ttl() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "crush"), now);
        assert!((progress(last(&t), now + PACKET_TTL / 2) - 0.5).abs() < 1e-9);
        t.tick(now + PACKET_TTL / 2);
        assert!(t.has_live_packets());
        t.tick(now + PACKET_TTL);
        assert!(!t.has_live_packets());
    }

    #[test]
    fn idle_clients_grey_out_then_leave() {
        let mut t = topo();
        let now = Instant::now();
        t.reduce(&req("a", "cron"), now);
        assert_eq!(t.client_state("cron", now), Some(ClientState::Active));
        assert_eq!(t.client_state("cron", now + CLIENT_IDLE), Some(ClientState::Idle));
        assert!(t.tick(now + CLIENT_IDLE).is_empty());
        assert_eq!(t.tick(now + CLIENT_GONE), vec![Cue::ClientLeft("cron".into())]);
        assert!(t.visible_clients().is_empty());
        assert_eq!(t.client_state("cron", now + CLIENT_GONE), None);
    }

    #[test]
    fn only_five_most_recent_clients_are_visible() {
        let mut t = topo();
        let t0 = Instant::now();
        for i in 0..7u64 {
            t.reduce(&req(&format!("t{i}"), &format!("c{i}")), t0 + Duration::from_millis(i));
        }
        assert_eq!(t.visible_clients().len(), MAX_VISIBLE_CLIENTS);
        assert_eq!(t.overflow(), 2);
        assert_eq!(t.visible_clients()[0], "c6");
        assert_eq!(t.display(&NodeId::Client("c0".into())), NodeId::Overflow);
        assert_eq!(t.display(&NodeId::Client("c6".into())), NodeId::Client("c6".into()));
        assert_eq!(t.display(&NodeId::Hub), NodeId::Hub);
    }

    #[test]
    fn same_inputs_same_model() {
        let t0 = Instant::now();
        let events = vec![
            req("a", "crush"),
            ev("a", EventKind::EngineRequest { engine: "jev".into(), hook: "is-malicious".into() }),
            ev(
                "a",
                EventKind::EngineResponse {
                    engine: "jev".into(),
                    hook: "is-malicious".into(),
                    ok: false,
                    duration_ms: 800,
                },
            ),
            ev("a", EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 1 }),
            ev(
                "a",
                EventKind::DecisionMade {
                    verdict: Verdict::Deny,
                    confidence: 0.9,
                    stops_at: "is-malicious".into(),
                    route: None,
                },
            ),
        ];
        let run = || {
            let mut t = topo();
            let mut cues = Vec::new();
            for (i, e) in events.iter().enumerate() {
                let now = t0 + Duration::from_millis(100 * i as u64);
                cues.extend(t.reduce(e, now));
                cues.extend(t.tick(now));
            }
            (t, cues)
        };
        assert_eq!(run(), run());
    }
}
