use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

pub const PACKET_TTL: Duration = Duration::from_millis(600);
pub const CLIENT_IDLE: Duration = Duration::from_secs(10);
pub const CLIENT_GONE: Duration = Duration::from_secs(30);
pub const MAX_VISIBLE_CLIENTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeId {
    Client(String),
    Overflow,
    Hub,
    Hook(String),
    Engine(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketStatus {
    Ok,
    Failed,
    Denied,
    Abstain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub trace_id: String,
    pub from: NodeId,
    pub to: NodeId,
    pub started: Instant,
    pub status: PacketStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientState {
    Active,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Up,
    Down,
}

/// Algo digno de mención para la capa de efectos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    ClientJoined(String),
    ClientLeft(String),
    Denied(String),
    EngineDown(String),
    Error(String),
}

/// Progreso de un paquete en [0, 1]; se calcula, no se almacena.
pub fn progress(p: &Packet, now: Instant) -> f64 {
    (now.saturating_duration_since(p.started).as_secs_f64() / PACKET_TTL.as_secs_f64()).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    pub(super) hooks: Vec<String>,
    /// Cliente → última actividad.
    pub(super) clients: BTreeMap<String, Instant>,
    pub(super) visible: Vec<String>,
    pub(super) engines: BTreeMap<String, EngineState>,
    /// Pares (hook, motor) vistos en algún ENGINE_REQUEST.
    pub(super) engine_edges: BTreeSet<(String, String)>,
    /// trace_id → cliente, para devolver la decisión a quien preguntó.
    // ponytail: solo se limpia con DECISION_MADE; una traza sin decisión deja su entrada (acotar si llega el daemon real)
    pub(super) trace_clients: HashMap<String, String>,
    pub(super) packets: Vec<Packet>,
}

impl Topology {
    pub fn new(hooks: &[&str], engines: &[&str]) -> Self {
        Self {
            hooks: hooks.iter().map(|h| h.to_string()).collect(),
            clients: BTreeMap::new(),
            visible: Vec::new(),
            engines: engines.iter().map(|e| (e.to_string(), EngineState::Up)).collect(),
            engine_edges: BTreeSet::new(),
            trace_clients: HashMap::new(),
            packets: Vec::new(),
        }
    }

    pub fn hooks(&self) -> &[String] {
        &self.hooks
    }

    /// Clientes visibles, de la actividad más reciente a la más antigua.
    pub fn visible_clients(&self) -> &[String] {
        &self.visible
    }

    /// Clientes presentes que no caben (el nodo `+N`).
    pub fn overflow(&self) -> usize {
        self.clients.len() - self.visible.len()
    }

    pub fn client_state(&self, name: &str, now: Instant) -> Option<ClientState> {
        self.clients.get(name).map(|last| {
            if now.saturating_duration_since(*last) >= CLIENT_IDLE { ClientState::Idle } else { ClientState::Active }
        })
    }

    pub fn engines(&self) -> impl Iterator<Item = (&str, EngineState)> {
        self.engines.iter().map(|(n, s)| (n.as_str(), *s))
    }

    pub fn engine_edges(&self) -> impl Iterator<Item = (&str, &str)> {
        self.engine_edges.iter().map(|(h, e)| (h.as_str(), e.as_str()))
    }

    pub fn packets(&self) -> &[Packet] {
        &self.packets
    }

    pub fn has_live_packets(&self) -> bool {
        !self.packets.is_empty()
    }

    /// Nodo donde se dibuja `id`: un cliente que no cabe se dibuja en `Overflow`.
    pub fn display(&self, id: &NodeId) -> NodeId {
        match id {
            NodeId::Client(name) if !self.visible.contains(name) => NodeId::Overflow,
            other => other.clone(),
        }
    }

    pub(super) fn refresh_visible(&mut self) {
        let mut all: Vec<(&String, &Instant)> = self.clients.iter().collect();
        all.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        self.visible = all.into_iter().take(MAX_VISIBLE_CLIENTS).map(|(n, _)| n.clone()).collect();
    }
}
