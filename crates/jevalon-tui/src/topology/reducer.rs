use super::model::{
    BackendState, CLIENT_GONE, Cue, DOWN_AFTER, MAX_OPEN_TRACES, NodeId, PASSTHROUGH, Packet, PacketStatus, Topology,
    progress,
};
use jevalon_events::{Endpoint, Event, EventKind};
use serde_json::Value;
use std::time::Instant;

impl Topology {
    /// Aplica un evento nuevo. Misma secuencia de (evento, now) → mismo modelo y mismos `Cue`.
    pub fn reduce(&mut self, e: &Event, now: Instant) -> Vec<Cue> {
        let mut cues = Vec::new();
        match &e.kind {
            EventKind::RequestReceived { client, endpoint, flow, backend } => {
                if self.clients.insert(client.clone(), now).is_none() {
                    cues.push(Cue::ClientJoined(client.clone()));
                }
                self.refresh_visible();
                let port = match (endpoint, flow) {
                    (Endpoint::Decide, Some(flow)) => flow.clone(),
                    _ => PASSTHROUGH.to_string(),
                };
                self.open_trace(&e.trace_id, client, port);
                if let Some(backend) = backend {
                    self.ensure_backend(backend);
                }
                self.send(e, NodeId::Client(client.clone()), NodeId::Hub, PacketStatus::Ok, now);
            }
            EventKind::BackendRequest { backend, .. } => {
                self.ensure_backend(backend);
                if let Some(port) = self.trace_port(&e.trace_id) {
                    self.port_backend_edges.insert((port.clone(), backend.clone()));
                    self.send(e, NodeId::Port(port), NodeId::Backend(backend.clone()), PacketStatus::Ok, now);
                }
            }
            EventKind::BackendResponse { backend, ok, .. } => {
                if let Some(port) = self.trace_port(&e.trace_id) {
                    let status = if *ok { PacketStatus::Ok } else { PacketStatus::Failed };
                    self.send(e, NodeId::Backend(backend.clone()), NodeId::Port(port), status, now);
                }
                self.ensure_backend(backend);
                if *ok {
                    self.failures.remove(backend);
                    self.backends.insert(backend.clone(), BackendState::Up);
                } else {
                    let fails = self.failures.entry(backend.clone()).or_default();
                    *fails += 1;
                    if *fails >= DOWN_AFTER
                        && self.backends.insert(backend.clone(), BackendState::Down) != Some(BackendState::Down)
                    {
                        cues.push(Cue::BackendDown(backend.clone()));
                    }
                }
            }
            EventKind::DecisionMade { flow, outcome, .. } => {
                if outcome == "deny" {
                    cues.push(Cue::Denied(flow.clone()));
                }
                self.last_status.insert(flow.clone(), PacketStatus::Outcome(outcome.clone()));
                self.finish(e, PacketStatus::Outcome(outcome.clone()), now);
            }
            EventKind::PassthroughDone { status, .. } => {
                let status = if (200..300).contains(status) { PacketStatus::Ok } else { PacketStatus::Failed };
                self.last_status.insert(PASSTHROUGH.to_string(), status.clone());
                self.finish(e, status, now);
            }
            EventKind::Error { stage, .. } => {
                cues.push(Cue::Error(stage.clone()));
                if let Some(port) = self.trace_port(&e.trace_id) {
                    self.last_status.insert(port, PacketStatus::Failed);
                }
                self.finish(e, PacketStatus::Failed, now);
            }
            EventKind::Backends { backends } => backends.iter().for_each(|b| self.ensure_backend(b)),
            EventKind::FlowLoaded { flow, definition, .. } => {
                self.add_port(flow);
                let nodes = definition.get("nodes").and_then(Value::as_object);
                for backend in nodes.into_iter().flat_map(|n| n.values()).filter_map(|n| n["backend"].as_str()) {
                    self.ensure_backend(backend);
                }
            }
            EventKind::FlowRemoved { flow } => {
                self.ports.retain(|p| p != flow || p == PASSTHROUGH);
                if flow != PASSTHROUGH {
                    self.last_status.remove(flow);
                }
            }
            EventKind::NodeStart { .. }
            | EventKind::NodeEnd { .. }
            | EventKind::FlowInvalid { .. }
            | EventKind::Lagged { .. }
            | EventKind::HubRequest { .. }
            | EventKind::HubResponse { .. }
            | EventKind::CapabilityLoaded { .. }
            | EventKind::CapabilityInvalid { .. }
            | EventKind::CapabilityRemoved { .. } => {}
        }
        cues
    }

    /// Olvida los puertos de flujo; `passthrough` es fijo.
    pub fn clear_flow_ports(&mut self) {
        self.ports.retain(|p| p == PASSTHROUGH);
        self.last_status.retain(|p, _| p == PASSTHROUGH);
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

    fn ensure_backend(&mut self, name: &str) {
        self.backends.entry(name.to_string()).or_insert(BackendState::Up);
    }

    /// Registra la traza; si ya hay `MAX_OPEN_TRACES`, expulsa las más antiguas.
    fn open_trace(&mut self, trace_id: &str, client: &str, port: String) {
        if !self.trace_routes.contains_key(trace_id) {
            while self.trace_routes.len() >= MAX_OPEN_TRACES {
                let Some(old) = self.route_order.pop_front() else { break };
                self.trace_routes.remove(&old);
            }
            // ponytail: las trazas cerradas dejan su id en el orden; se purga en bloque, no en cada cierre
            if self.route_order.len() >= 2 * MAX_OPEN_TRACES {
                self.route_order.retain(|id| self.trace_routes.contains_key(id));
            }
            self.route_order.push_back(trace_id.to_string());
        }
        self.trace_routes.insert(trace_id.to_string(), (client.to_string(), port));
    }

    fn trace_port(&self, trace_id: &str) -> Option<String> {
        self.trace_routes.get(trace_id).map(|(_, port)| port.clone())
    }

    /// Cierra la traza: devuelve el resultado al cliente que preguntó, si se le conoce.
    fn finish(&mut self, e: &Event, status: PacketStatus, now: Instant) {
        if let Some((client, _)) = self.trace_routes.remove(&e.trace_id) {
            self.send(e, NodeId::Hub, NodeId::Client(client), status, now);
        }
    }

    fn send(&mut self, e: &Event, from: NodeId, to: NodeId, status: PacketStatus, now: Instant) {
        self.packets.push(Packet { trace_id: e.trace_id.clone(), from, to, started: now, status });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::{CLIENT_IDLE, ClientState, MAX_OPEN_TRACES, MAX_VISIBLE_CLIENTS, PACKET_TTL};
    use jevalon_events::SCHEMA_VERSION;
    use serde_json::json;
    use std::time::Duration;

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
        let kind = EventKind::RequestReceived {
            client: client.into(),
            endpoint: Endpoint::Decide,
            flow: Some("agent-guard".into()),
            backend: None,
        };
        ev(trace, kind)
    }

    fn backend_req(trace: &str, backend: &str) -> Event {
        ev(trace, EventKind::BackendRequest { backend: backend.into(), model: "m".into(), questions: 1 })
    }

    fn backend_resp(trace: &str, backend: &str, ok: bool) -> Event {
        let kind = EventKind::BackendResponse {
            backend: backend.into(),
            ok,
            status: if ok { 200 } else { 0 },
            duration_ms: 50,
            input_tokens: None,
        };
        ev(trace, kind)
    }

    fn decision(trace: &str, outcome: &str) -> Event {
        let kind = EventKind::DecisionMade {
            flow: "agent-guard".into(),
            outcome: outcome.into(),
            path_len: 1,
            duration_ms: 10,
        };
        ev(trace, kind)
    }

    fn loaded(flow: &str, backends: &[&str]) -> Event {
        let nodes: serde_json::Map<String, Value> =
            backends.iter().enumerate().map(|(i, b)| (format!("n{i}"), json!({ "backend": b }))).collect();
        let kind = EventKind::FlowLoaded {
            flow: flow.into(),
            nodes: backends.len() as u32,
            definition: json!({ "nodes": nodes }),
        };
        ev(&format!("flow:{flow}:1"), kind)
    }

    fn last(t: &Topology) -> &Packet {
        t.packets().last().expect("hay paquete")
    }

    fn route(p: &Packet) -> (NodeId, NodeId) {
        (p.from.clone(), p.to.clone())
    }

    #[test]
    fn backends_event_adds_chips() {
        let mut t = Topology::new();
        let kind = EventKind::Backends { backends: vec!["ollama".into(), "typesafe".into()] };
        assert!(t.reduce(&ev("backends:1", kind.clone()), Instant::now()).is_empty());
        let names: Vec<_> = t.backends().collect();
        assert_eq!(names, [("ollama", BackendState::Up), ("typesafe", BackendState::Up)]);
        t.reduce(&backend_resp("t", "ollama", false), Instant::now());
        t.reduce(&ev("backends:1", kind), Instant::now());
        assert_eq!(t.backends().count(), 2, "repetirlo no duplica");
    }

    #[test]
    fn request_spawns_client_and_inbound_packet() {
        let mut t = Topology::new();
        let now = Instant::now();
        let cues = t.reduce(&req("a", "crush"), now);
        assert_eq!(cues, vec![Cue::ClientJoined("crush".into())]);
        assert_eq!(t.visible_clients(), ["crush"]);
        assert_eq!(route(last(&t)), (NodeId::Client("crush".into()), NodeId::Hub));
        assert!(t.reduce(&req("b", "crush"), now).is_empty(), "un cliente conocido no vuelve a entrar");
    }

    #[test]
    fn request_then_backend_then_decision_moves_packets() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&loaded("agent-guard", &["typesafe"]), now);
        t.reduce(&req("a", "vscode"), now);
        t.reduce(&backend_req("a", "typesafe"), now);
        assert_eq!(route(last(&t)), (NodeId::Port("agent-guard".into()), NodeId::Backend("typesafe".into())));
        assert_eq!(t.port_backend_edges().collect::<Vec<_>>(), vec![("agent-guard", "typesafe")]);
        t.reduce(&backend_resp("a", "typesafe", true), now);
        assert_eq!(route(last(&t)), (NodeId::Backend("typesafe".into()), NodeId::Port("agent-guard".into())));
        assert_eq!(last(&t).status, PacketStatus::Ok);
        t.reduce(&decision("a", "allow"), now);
        assert_eq!(route(last(&t)), (NodeId::Hub, NodeId::Client("vscode".into())));
        assert_eq!(last(&t).status, PacketStatus::Outcome("allow".into()));
        let before = t.packets().len();
        t.reduce(&decision("a", "allow"), now);
        assert_eq!(t.packets().len(), before, "la traza ya está olvidada");
    }

    #[test]
    fn port_keeps_last_outcome() {
        let mut t = Topology::new();
        let now = Instant::now();
        assert_eq!(t.port_status("agent-guard"), None);
        t.reduce(&req("a", "crush"), now);
        t.reduce(&decision("a", "allow"), now);
        t.tick(now + PACKET_TTL * 2);
        assert_eq!(t.port_status("agent-guard"), Some(&PacketStatus::Outcome("allow".into())));
        t.reduce(&req("b", "crush"), now);
        t.reduce(&ev("b", EventKind::Error { stage: "backend".into(), message: "x".into() }), now);
        assert_eq!(t.port_status("agent-guard"), Some(&PacketStatus::Failed));
    }

    #[test]
    fn passthrough_port_keeps_last_status() {
        let mut t = Topology::new();
        let now = Instant::now();
        let r = EventKind::RequestReceived {
            client: "crush".into(),
            endpoint: Endpoint::Systemone,
            flow: None,
            backend: Some("ollama".into()),
        };
        let done =
            |status| EventKind::PassthroughDone { backend: "ollama".into(), model: "m".into(), status, duration_ms: 3 };
        t.reduce(&ev("p", r.clone()), now);
        t.reduce(&ev("p", done(200)), now);
        assert_eq!(t.port_status(PASSTHROUGH), Some(&PacketStatus::Ok));
        t.reduce(&ev("q", r), now);
        t.reduce(&ev("q", done(502)), now);
        assert_eq!(t.port_status(PASSTHROUGH), Some(&PacketStatus::Failed));
    }

    #[test]
    fn last_status_cleared_with_port() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&loaded("agent-guard", &[]), now);
        t.reduce(&req("a", "crush"), now);
        t.reduce(&decision("a", "deny"), now);
        t.reduce(&ev("f", EventKind::FlowRemoved { flow: "agent-guard".into() }), now);
        assert_eq!(t.port_status("agent-guard"), None);
        t.reduce(&decision("z", "allow"), now);
        t.clear_flow_ports();
        assert_eq!(t.port_status("agent-guard"), None);
    }

    #[test]
    fn passthrough_uses_its_port() {
        let mut t = Topology::new();
        let now = Instant::now();
        let r = EventKind::RequestReceived {
            client: "crush".into(),
            endpoint: Endpoint::Systemone,
            flow: None,
            backend: Some("ollama".into()),
        };
        t.reduce(&ev("p", r), now);
        assert!(t.backends().any(|(n, _)| n == "ollama"));
        t.reduce(&backend_req("p", "ollama"), now);
        assert_eq!(route(last(&t)), (NodeId::Port(PASSTHROUGH.into()), NodeId::Backend("ollama".into())));
        t.reduce(&backend_resp("p", "ollama", true), now);
        let done =
            EventKind::PassthroughDone { backend: "ollama".into(), model: "m".into(), status: 200, duration_ms: 9 };
        t.reduce(&ev("p", done), now);
        assert_eq!(route(last(&t)), (NodeId::Hub, NodeId::Client("crush".into())));
        assert_eq!(last(&t).status, PacketStatus::Ok);
    }

    #[test]
    fn three_failures_bring_a_backend_down_and_ok_brings_it_up() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&req("a", "c"), now);
        t.reduce(&backend_req("a", "ollama"), now);
        assert!(t.reduce(&backend_resp("a", "ollama", false), now).is_empty());
        assert_eq!(last(&t).status, PacketStatus::Failed);
        assert!(t.reduce(&backend_resp("a", "ollama", false), now).is_empty());
        assert_eq!(t.reduce(&backend_resp("a", "ollama", false), now), vec![Cue::BackendDown("ollama".into())]);
        assert!(t.reduce(&backend_resp("a", "ollama", false), now).is_empty(), "ya estaba caído");
        assert!(t.backends().any(|(n, s)| n == "ollama" && s == BackendState::Down));
        t.reduce(&backend_resp("a", "ollama", true), now);
        assert!(t.backends().any(|(n, s)| n == "ollama" && s == BackendState::Up));
        assert!(t.reduce(&backend_resp("a", "ollama", false), now).is_empty(), "el contador se reinició");
    }

    #[test]
    fn flow_loaded_adds_port_and_backends() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&loaded("model-route", &["ollama"]), now);
        t.reduce(&loaded("agent-guard", &["typesafe", "ollama"]), now);
        assert_eq!(t.ports(), ["agent-guard", "model-route", PASSTHROUGH]);
        let names: Vec<&str> = t.backends().map(|(n, _)| n).collect();
        assert_eq!(names, ["ollama", "typesafe"]);
        t.reduce(&loaded("agent-guard", &["typesafe"]), now);
        assert_eq!(t.ports().len(), 3, "recargar no duplica el puerto");
    }

    #[test]
    fn flow_removed_drops_the_port() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&loaded("agent-guard", &[]), now);
        t.reduce(&ev("r", EventKind::FlowRemoved { flow: "agent-guard".into() }), now);
        assert_eq!(t.ports(), [PASSTHROUGH]);
        t.reduce(&ev("r", EventKind::FlowRemoved { flow: PASSTHROUGH.into() }), now);
        assert_eq!(t.ports(), [PASSTHROUGH], "passthrough es fijo");
    }

    #[test]
    fn clear_flow_ports_keeps_passthrough() {
        let mut t = Topology::new();
        t.reduce(&loaded("agent-guard", &[]), Instant::now());
        t.clear_flow_ports();
        assert_eq!(t.ports(), [PASSTHROUGH]);
    }

    #[test]
    fn deny_outcome_cues_denied() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&req("a", "c"), now);
        assert_eq!(t.reduce(&decision("a", "deny"), now), vec![Cue::Denied("agent-guard".into())]);
        assert_eq!(last(&t).status, PacketStatus::Outcome("deny".into()));
        assert!(t.reduce(&decision("b", "allow"), now).is_empty());
    }

    #[test]
    fn error_is_cued_and_closes_the_trace() {
        let mut t = Topology::new();
        let now = Instant::now();
        t.reduce(&req("a", "c"), now);
        let cues = t.reduce(&ev("a", EventKind::Error { stage: "backend".into(), message: "m".into() }), now);
        assert_eq!(cues, vec![Cue::Error("backend".into())]);
        assert_eq!(route(last(&t)), (NodeId::Hub, NodeId::Client("c".into())));
        assert_eq!(last(&t).status, PacketStatus::Failed);
        let before = t.packets().len();
        t.reduce(&ev("zz", EventKind::Error { stage: "x".into(), message: "m".into() }), now);
        assert_eq!(t.packets().len(), before, "sin traza conocida no hay paquete");
    }

    #[test]
    fn packets_expire_after_ttl() {
        let mut t = Topology::new();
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
        let mut t = Topology::new();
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
        let mut t = Topology::new();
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
    fn open_traces_are_bounded() {
        let mut t = Topology::new();
        let now = Instant::now();
        for i in 0..MAX_OPEN_TRACES + 10 {
            t.reduce(&req(&format!("t{i}"), "crush"), now);
        }
        assert!(t.trace_routes.len() <= MAX_OPEN_TRACES);
        assert!(!t.trace_routes.contains_key("t0"), "la traza más antigua se expulsa");
        assert!(t.trace_routes.contains_key(&format!("t{}", MAX_OPEN_TRACES + 9)));
    }

    #[test]
    fn same_inputs_same_model() {
        let t0 = Instant::now();
        let events = vec![
            loaded("agent-guard", &["typesafe"]),
            req("a", "crush"),
            backend_req("a", "typesafe"),
            backend_resp("a", "typesafe", false),
            decision("a", "deny"),
        ];
        let run = || {
            let mut t = Topology::new();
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
