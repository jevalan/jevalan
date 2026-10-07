//! Pantalla principal: topología, métricas y feed de decisiones.

use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use crate::theme;
use crate::widgets::topology::TopologyView;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEventKind};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

const KEYS: &[KeyHint] = &[
    KeyHint { key: "tab", desc: "foco topología / feed" },
    KeyHint { key: "←↑↓→ hjkl", desc: "mover la vista (topología)" },
    KeyHint { key: "+ -", desc: "zoom" },
    KeyHint { key: "0", desc: "ajustar a la vista" },
    KeyHint { key: "n N", desc: "nodo siguiente / anterior" },
    KeyHint { key: "↑↓ enter", desc: "elegir decisión y abrir su traza (feed)" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Topology,
    Feed,
}

pub struct Dashboard {
    pub focus: Focus,
    topo_view: TopologyView,
    topo_area: Rect,
}

impl Dashboard {
    pub fn new() -> Self {
        Self { focus: Focus::Topology, topo_view: TopologyView::new(), topo_area: Rect::default() }
    }
}

impl Default for Dashboard {
    fn default() -> Self {
        Self::new()
    }
}

/// Cabecera: fuente, ritmo, modo de efectos y avisos.
pub fn header(ctx: &Ctx) -> Line<'static> {
    let mut spans = vec![
        Span::styled("jevalon", theme::title()),
        Span::styled(
            format!(" · {} · {:.1} req/s · fx:{}", ctx.source, ctx.store.rate(ctx.now), ctx.fx),
            theme::text(),
        ),
    ];
    if ctx.paused {
        spans.push(Span::styled(" · PAUSA", theme::error()));
    }
    if ctx.source_closed {
        spans.push(Span::styled(" · fuente: cerrada", theme::error()));
    }
    if ctx.store.dropped() > 0 {
        spans.push(Span::styled(format!(" · descartados: {}", ctx.store.dropped()), theme::error()));
    }
    Line::from(spans)
}

/// Pie: atajos de la pantalla y los globales imprescindibles.
pub fn footer(keys: &[KeyHint]) -> Line<'static> {
    let mut spans = Vec::new();
    for k in keys.iter().chain(&[KeyHint { key: "?", desc: "ayuda" }, KeyHint { key: "q", desc: "salir" }]) {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", theme::dim()));
        }
        spans.push(Span::styled(k.key, theme::accent()));
        spans.push(Span::styled(format!(" {}", k.desc), theme::dim()));
    }
    Line::from(spans)
}

/// Reparto vertical: cabecera, topología, métricas, feed, pie.
pub fn areas(area: Rect) -> [Rect; 5] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(3),
        Constraint::Length(7),
        Constraint::Length(1),
    ])
    .areas(area)
}

fn panel(title: &str, focused: bool) -> Block<'static> {
    let style = if focused { theme::accent() } else { theme::dim() };
    Block::bordered().border_style(style).title(Span::styled(format!(" {title} "), theme::title()))
}

impl Screen for Dashboard {
    fn update(&mut self, _ctx: &mut Ctx, msg: &Msg) -> Option<Nav> {
        match msg {
            Msg::Key(k) if k.kind == KeyEventKind::Press && k.code == KeyCode::Tab => {
                self.focus = match self.focus {
                    Focus::Topology => Focus::Feed,
                    Focus::Feed => Focus::Topology,
                };
            }
            Msg::Key(_) if self.focus == Focus::Topology => {
                self.topo_view.handle(msg, self.topo_area);
            }
            Msg::Mouse(m) if self.topo_area.contains((m.column, m.row).into()) => {
                self.topo_view.handle(msg, self.topo_area);
            }
            _ => {}
        }
        None
    }

    fn draw(&mut self, ctx: &Ctx, f: &mut Frame, area: Rect) {
        let [head, topo, metrics, feed, foot] = areas(area);
        f.render_widget(Paragraph::new(header(ctx)), head);
        let block = panel("Topología", self.focus == Focus::Topology);
        let inner = block.inner(topo);
        f.render_widget(block, topo);
        self.topo_area = inner;
        self.topo_view.render(&ctx.topo, ctx.now, ctx.fx, inner, f.buffer_mut());
        if !ctx.topo.has_live_packets() && ctx.topo.visible_clients().is_empty() {
            let row = Rect::new(inner.x, inner.y + inner.height / 2, inner.width, 1.min(inner.height));
            f.render_widget(
                Paragraph::new("esperando consultas…").style(theme::dim()).alignment(Alignment::Center),
                row,
            );
        }
        f.render_widget(panel("Métricas", false), metrics);
        f.render_widget(panel("Decisiones", self.focus == Focus::Feed), feed);
        f.render_widget(Paragraph::new(footer(&KEYS[..1])), foot);
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
    use std::time::Instant;

    fn render(d: &mut Dashboard, ctx: &Ctx) -> String {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| d.draw(ctx, f, f.area())).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn header_shows_source_rate_and_warnings() {
        let mut ctx = Ctx::new(FxMode::Full, Instant::now());
        let text = |l: Line| l.spans.iter().map(|s| s.content.to_string()).collect::<String>();
        assert_eq!(text(header(&ctx)), "jevalon · fake · 0.0 req/s · fx:full");
        ctx.paused = true;
        ctx.source_closed = true;
        ctx.store.note_dropped();
        assert_eq!(
            text(header(&ctx)),
            "jevalon · fake · 0.0 req/s · fx:full · PAUSA · fuente: cerrada · descartados: 1"
        );
    }

    #[test]
    fn tab_toggles_focus() {
        let mut d = Dashboard::new();
        let mut ctx = Ctx::new(FxMode::Events, Instant::now());
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(d.focus, Focus::Feed);
        d.update(&mut ctx, &Msg::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));
        assert_eq!(d.focus, Focus::Topology);
    }

    #[test]
    fn recovers_after_the_terminal_grows_back() {
        let mut app = crate::app::App::new(Box::new(Dashboard::new()), FxMode::Events, Instant::now());
        let mut small = Terminal::new(TestBackend::new(40, 10)).unwrap();
        small.draw(|f| app.draw(f)).unwrap();
        assert!(small.backend().to_string().contains("terminal demasiado pequeño"));
        let mut big = Terminal::new(TestBackend::new(80, 24)).unwrap();
        big.draw(|f| app.draw(f)).unwrap();
        assert!(big.backend().to_string().contains("jevalon · fake"));
    }

    #[test]
    fn skeleton_snapshot() {
        let ctx = Ctx::new(FxMode::Events, Instant::now());
        insta::assert_snapshot!(render(&mut Dashboard::new(), &ctx));
    }
}
