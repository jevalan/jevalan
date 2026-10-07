//! Topología animada: modelo, reducer y layout. Lógica pura, sin ratatui.

mod layout;
mod model;
mod reducer;

pub use layout::{Placed, layout};
pub use model::{
    CLIENT_GONE, CLIENT_IDLE, ClientState, Cue, EngineState, MAX_VISIBLE_CLIENTS, NodeId, PACKET_TTL, Packet,
    PacketStatus, Topology, progress,
};
