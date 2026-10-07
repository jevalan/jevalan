//! Paleta y estilos: la única fuente de colores de la TUI.

use crate::topology::PacketStatus;
use jevalon_events::Verdict;
use ratatui::style::{Color, Modifier, Style};

pub const ALLOW: Color = Color::Green;
pub const DENY: Color = Color::Red;
pub const ABSTAIN: Color = Color::Yellow;
pub const FAILED: Color = Color::LightRed;
pub const IDLE: Color = Color::DarkGray;
pub const ACCENT: Color = Color::Cyan;
pub const TEXT: Color = Color::Gray;
pub const BACKDROP: Color = Color::Black;

pub fn verdict(v: Verdict) -> Style {
    Style::new().fg(match v {
        Verdict::Allow => ALLOW,
        Verdict::Deny => DENY,
        Verdict::Abstain => ABSTAIN,
    })
}

pub fn packet(s: PacketStatus) -> Style {
    Style::new().fg(match s {
        PacketStatus::Ok => ALLOW,
        PacketStatus::Failed => FAILED,
        PacketStatus::Denied => DENY,
        PacketStatus::Abstain => ABSTAIN,
    })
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

pub fn title() -> Style {
    accent().add_modifier(Modifier::BOLD)
}

pub fn error() -> Style {
    Style::new().fg(FAILED).add_modifier(Modifier::BOLD)
}
