//! Paleta y estilos: la única fuente de colores de la TUI.

use crate::topology::PacketStatus;
use ratatui::style::{Color, Modifier, Style};

pub const ALLOW: Color = Color::Green;
pub const DENY: Color = Color::Red;
pub const ABSTAIN: Color = Color::Yellow;
pub const FAILED: Color = Color::LightRed;
pub const IDLE: Color = Color::DarkGray;
pub const ACCENT: Color = Color::Cyan;
pub const TEXT: Color = Color::Gray;
pub const BACKDROP: Color = Color::Black;

/// Color de un outcome de flujo; los desconocidos toman el acento.
pub fn outcome(o: &str) -> Style {
    match o {
        "allow" | "ok" => Style::new().fg(ALLOW),
        "deny" => Style::new().fg(DENY),
        "error" => Style::new().fg(FAILED),
        "ask-user" => Style::new().fg(ABSTAIN),
        "abstain" => Style::new().fg(ABSTAIN).add_modifier(Modifier::DIM),
        _ => Style::new().fg(ACCENT),
    }
}

/// Color del `status` de una respuesta del hub: `ok`, `abstain` o `error`.
pub fn hub_status(s: &str) -> Style {
    match s {
        "ok" => Style::new().fg(ALLOW),
        "abstain" => Style::new().fg(ABSTAIN),
        "error" => Style::new().fg(FAILED),
        _ => Style::new().fg(ACCENT),
    }
}

/// Etiqueta de un especialista `exec`/`http`, para distinguirlo de los backends de System One.
pub fn provider() -> Style {
    accent()
}

pub fn packet(s: &PacketStatus) -> Style {
    match s {
        PacketStatus::Ok => Style::new().fg(ALLOW),
        PacketStatus::Failed => Style::new().fg(FAILED),
        PacketStatus::Outcome(o) => outcome(o),
        PacketStatus::Hub(s) => hub_status(s),
    }
}

pub fn text() -> Style {
    Style::new().fg(TEXT)
}

pub fn dim() -> Style {
    Style::new().fg(IDLE)
}

pub fn led_off() -> Style {
    Style::new().fg(IDLE)
}

pub fn accent() -> Style {
    Style::new().fg(ACCENT)
}

/// Crónica de latencia bajo cada backend.
pub fn spark() -> Style {
    accent()
}

pub fn title() -> Style {
    accent().add_modifier(Modifier::BOLD)
}

pub fn error() -> Style {
    Style::new().fg(FAILED).add_modifier(Modifier::BOLD)
}
