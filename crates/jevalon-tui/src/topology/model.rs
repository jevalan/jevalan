use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::time::{Duration, Instant};

pub const PACKET_TTL: Duration = Duration::from_millis(600);
pub const CLIENT_IDLE: Duration = Duration::from_secs(10);
pub const CLIENT_GONE: Duration = Duration::from_secs(30);
pub const MAX_VISIBLE_CLIENTS: usize = 5;
pub const MAX_OPEN_TRACES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeId {
    Client(String),
    Overflow,
    Hub,
    Port(String),
    Backend(String),
}

/// Puerto fijo del tráfico que no pasa por ningún flujo.
pub const PASSTHROUGH: &str = "passthrough";
/// Fallos consecutivos de un backend para darlo por caído.
pub const DOWN_AFTER: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PacketStatus {
    Ok,
    Failed,
    Outcome(String),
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
pub enum BackendState {
    Up,
    Down,
}

/// Algo digno de mención para la capa de efectos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    ClientJoined(String),
    ClientLeft(String),
    Denied(String),
    BackendDown(String),
    Error(String),
}

/// Progreso de un paquete en [0, 1]; se calcula, no se almacena.
pub fn progress(p: &Packet, now: Instant) -> f64 {
    (now.saturating_duration_since(p.started).as_secs_f64() / PACKET_TTL.as_secs_f64()).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Topology {
    pub(super) ports: Vec<String>,
    /// Cliente → última actividad.
    pub(super) clients: BTreeMap<String, Instant>,
    pub(super) visible: Vec<String>,
    pub(super) backends: BTreeMap<String, BackendState>,
    /// Fallos consecutivos por backend.
    pub(super) failures: HashMap<String, u32>,
    /// Pares (puerto, backend) vistos en algún BACKEND_REQUEST.
    pub(super) port_backend_edges: BTreeSet<(String, String)>,
    /// trace_id → (cliente, puerto), para devolver la decisión a quien preguntó. Acotado por `MAX_OPEN_TRACES`.
    pub(super) trace_routes: HashMap<String, (String, String)>,
    /// Orden de llegada de las trazas; puede contener ids ya cerrados.
    pub(super) route_order: VecDeque<String>,
    pub(super) packets: Vec<Packet>,
    /// Color del último resultado de cada puerto; el LED lo conserva hasta el siguiente.
    pub(super) last_status: BTreeMap<String, PacketStatus>,
}

impl Default for Topology {
    fn default() -> Self {
        Self::new()
    }
}

impl Topology {
    pub fn new() -> Self {
        Self {
            ports: vec![PASSTHROUGH.to_string()],
            clients: BTreeMap::new(),
            visible: Vec::new(),
            backends: BTreeMap::new(),
            failures: HashMap::new(),
            port_backend_edges: BTreeSet::new(),
            trace_routes: HashMap::new(),
            route_order: VecDeque::new(),
            packets: Vec::new(),
            last_status: BTreeMap::new(),
        }
    }

    /// Puertos: los flujos por orden alfabético y `passthrough` al final.
    pub fn ports(&self) -> &[String] {
        &self.ports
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

    pub fn backends(&self) -> impl Iterator<Item = (&str, BackendState)> {
        self.backends.iter().map(|(n, s)| (n.as_str(), *s))
    }

    pub fn port_backend_edges(&self) -> impl Iterator<Item = (&str, &str)> {
        self.port_backend_edges.iter().map(|(p, b)| (p.as_str(), b.as_str()))
    }

    /// Último resultado visto en el puerto, si lo hubo.
    pub fn port_status(&self, port: &str) -> Option<&PacketStatus> {
        self.last_status.get(port)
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

    /// Añade el puerto de un flujo si no estaba, conservando `passthrough` al final.
    pub(super) fn add_port(&mut self, name: &str) {
        if name != PASSTHROUGH && !self.ports.iter().any(|p| p == name) {
            self.ports.push(name.to_string());
            self.ports.sort_by(|a, b| (a == PASSTHROUGH).cmp(&(b == PASSTHROUGH)).then(a.cmp(b)));
        }
    }

    pub(super) fn refresh_visible(&mut self) {
        let mut all: Vec<(&String, &Instant)> = self.clients.iter().collect();
        all.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        self.visible = all.into_iter().take(MAX_VISIBLE_CLIENTS).map(|(n, _)| n.clone()).collect();
    }
}
