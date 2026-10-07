//! Pantalla de traza: línea temporal de eventos.

use crate::fx::FxState;
use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use crate::theme;
use jevalon_events::{EventKind, Verdict};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Row, Table};

pub struct TraceScreen {
    trace_id: String,
    scroll: usize,
    fx: FxState,
    started: bool,
}

impl TraceScreen {
    pub fn new(trace_id: String) -> Self {
        Self { trace_id, scroll: 0, fx: FxState::new(), started: false }
    }
}

pub fn detail(kind: &EventKind) -> String {
    match kind {
        EventKind::RequestReceived { client, endpoint } => {
            format!("client {} · {}", client, endpoint)
        }
        EventKind::HookStart { input_digest, .. } => {
            format!("digest {}", input_digest)
        }
        EventKind::Routed { target, reason } => {
            format!("→ {} ({})", target, reason)
        }
        EventKind::ConfidenceScore { score, .. } => {
            format!("score {:.2}", score)
        }
        EventKind::HookEnd { verdict, duration_ms, .. } => {
            let v = match verdict {
                Verdict::Allow => "allow",
                Verdict::Deny => "deny",
                Verdict::Abstain => "abstain",
            };
            format!("{} · {} ms", v, duration_ms)
        }
        EventKind::EngineRequest { engine, .. } => {
            format!("→ {}", engine)
        }
        EventKind::EngineResponse { engine, ok, duration_ms, .. } => {
            let status = if *ok { "ok" } else { "fallo" };
            format!("{} {} · {} ms", engine, status, duration_ms)
        }
        EventKind::DecisionMade { verdict, confidence, stops_at, route } => {
            let v = match verdict {
                Verdict::Allow => "allow",
                Verdict::Deny => "deny",
                Verdict::Abstain => "abstain",
            };
            let mut s = format!("{} · conf {:.2}", v, confidence);
            if !stops_at.is_empty() {
                s.push_str(&format!(" · para en {}", stops_at));
            }
            if let Some(r) = route {
                s.push_str(&format!(" · ruta {}", r));
            }
            s
        }
        EventKind::Error { stage, message } => {
            format!("{}: {}", stage, message)
        }
        EventKind::Lagged { dropped } => {
            format!("perdidos {}", dropped)
        }
    }
}

fn hook_field(kind: &EventKind) -> &str {
    match kind {
        EventKind::HookStart { hook, .. }
        | EventKind::ConfidenceScore { hook, .. }
        | EventKind::HookEnd { hook, .. }
        | EventKind::EngineRequest { hook, .. }
        | EventKind::EngineResponse { hook, .. } => hook.as_str(),
        EventKind::Error { stage, .. } => stage.as_str(),
        _ => "-",
    }
}

const KEYS: &[KeyHint] = &[KeyHint { key: "↑↓", desc: "desplazar" }, KeyHint { key: "esc", desc: "volver" }];

impl Screen for TraceScreen {
    fn update(&mut self, ctx: &mut Ctx, msg: &Msg) -> Option<Nav> {
        match msg {
            Msg::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Esc => return Some(Nav::Pop),
                KeyCode::Up => {
                    if self.scroll > 0 {
                        self.scroll -= 1;
                    }
                }
                KeyCode::Down => {
                    if let Some(trace) = ctx.store.trace(&self.trace_id) {
                        let max = trace.events.len().saturating_sub(1);
                        if self.scroll < max {
                            self.scroll += 1;
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
        None
    }

    fn draw(&mut self, ctx: &Ctx, f: &mut Frame, area: Rect) {
        let Some(trace) = ctx.store.trace(&self.trace_id) else {
            let msg = "traza descartada (ya no está en memoria) · esc para volver";
            f.render_widget(
                Paragraph::new(msg).style(theme::dim()).alignment(ratatui::layout::Alignment::Center),
                area,
            );
            return;
        };

        let client = trace.client.as_deref().unwrap_or("?");
        let verdict_event = trace.events.iter().rev().find(|(_, e)| matches!(e.kind, EventKind::DecisionMade { .. }));
        let (verdict_text, verdict_style) = match verdict_event {
            Some((_, e)) if matches!(e.kind, EventKind::DecisionMade { .. }) => {
                if let EventKind::DecisionMade { verdict, .. } = e.kind {
                    (format!("{:?}", verdict).to_lowercase(), theme::verdict(verdict))
                } else {
                    unreachable!()
                }
            }
            _ => ("en curso".to_string(), theme::text()),
        };

        let header = Line::from(vec![
            Span::styled(format!("traza {}", self.trace_id), theme::title()),
            Span::styled(" · cliente ", theme::text()),
            Span::styled(client, theme::accent()),
            Span::styled(" · ", theme::text()),
            Span::styled(verdict_text, verdict_style),
        ]);

        // Calculate header + footer + table rows
        let header_height = 1;
        let footer_height = 1;
        let table_area_height = area.height.saturating_sub(header_height + footer_height);

        // Draw header
        f.render_widget(Paragraph::new(header), Rect { x: area.x, y: area.y, width: area.width, height: 1 });

        // Build table rows
        let mut rows = Vec::new();
        let first_at = trace.events.first().map(|(at, _)| *at);

        for (at, event) in trace.events.iter() {
            let seq = format!("{}", event.seq);
            let offset_ms = first_at.map_or(0, |first| at.duration_since(first).as_millis());
            let time = format!("{}ms", offset_ms);
            let kind = event.kind.name();
            let hook = hook_field(&event.kind);
            let detail_str = detail(&event.kind);

            let style = match &event.kind {
                EventKind::Error { .. } => theme::error(),
                EventKind::DecisionMade { verdict, .. } => theme::verdict(*verdict),
                _ => theme::text(),
            };

            rows.push(Row::new(vec![seq, time, kind.to_string(), hook.to_string(), detail_str]).style(style));
        }

        let table = Table::new(
            rows,
            [
                ratatui::layout::Constraint::Length(4),
                ratatui::layout::Constraint::Length(7),
                ratatui::layout::Constraint::Length(17),
                ratatui::layout::Constraint::Length(17),
                ratatui::layout::Constraint::Min(20),
            ],
        )
        .header(Row::new(vec!["seq", "+ms", "tipo", "hook", "detalle"]).style(theme::accent()))
        .block(Block::bordered());

        let table_rect = Rect { x: area.x, y: area.y + header_height, width: area.width, height: table_area_height };

        f.render_widget(table, table_rect);

        // Draw footer
        let mut footer_spans = Vec::new();
        for (i, k) in KEYS.iter().enumerate() {
            if i > 0 {
                footer_spans.push(Span::styled(" · ", theme::dim()));
            }
            footer_spans.push(Span::styled(k.key, theme::accent()));
            footer_spans.push(Span::styled(format!(" {}", k.desc), theme::dim()));
        }
        let footer = Line::from(footer_spans);

        f.render_widget(
            Paragraph::new(footer),
            Rect { x: area.x, y: area.y + area.height.saturating_sub(1), width: area.width, height: 1 },
        );

        if !self.started {
            self.started = true;
            self.fx.on_enter_screen(ctx.fx, area);
        }
        self.fx.process(ctx.fx, ctx.now, f.buffer_mut(), area);
    }

    fn animating(&self) -> bool {
        self.fx.is_running()
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::screen::Ctx;
    use jevalon_events::EventKind;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::time::Instant;

    fn render(s: &mut TraceScreen, ctx: &Ctx) -> String {
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| s.draw(ctx, f, f.area())).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn details_per_kind() {
        let d = EventKind::DecisionMade {
            verdict: Verdict::Deny,
            confidence: 0.912,
            stops_at: "is-malicious".into(),
            route: None,
        };
        assert_eq!(detail(&d), "deny · conf 0.91 · para en is-malicious");
        let r =
            EventKind::EngineResponse { engine: "laya".into(), hook: "jev-belay".into(), ok: false, duration_ms: 800 };
        assert_eq!(detail(&r), "laya fallo · 800 ms");
    }

    #[test]
    fn shows_the_timeline_of_a_trace() {
        let now = Instant::now();
        let mut ctx = Ctx::new(FxMode::Events, now);
        for (offset, e) in crate::fake::trace(&mut crate::fake::Rng::new(5), "t1", "crush", None) {
            ctx.store.ingest(e, now + offset);
        }
        let out = render(&mut TraceScreen::new("t1".into()), &ctx);
        assert!(out.contains("traza t1"));
        assert!(out.contains("cliente crush"));
        assert!(out.contains("REQUEST_RECEIVED"));
        assert!(out.contains("DECISION_MADE"));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn transition_only_animates_in_full() {
        let now = Instant::now();
        for (mode, expected) in [(FxMode::Off, false), (FxMode::Events, false), (FxMode::Full, true)] {
            let mut ctx = Ctx::new(mode, now);
            for (offset, e) in crate::fake::trace(&mut crate::fake::Rng::new(5), "t1", "crush", None) {
                ctx.store.ingest(e, now + offset);
            }
            let mut s = TraceScreen::new("t1".into());
            render(&mut s, &ctx);
            assert_eq!(s.animating(), expected, "modo {mode}");
        }
    }

    #[test]
    fn evicted_trace_shows_a_notice() {
        let ctx = Ctx::new(FxMode::Events, Instant::now());
        let out = render(&mut TraceScreen::new("gone".into()), &ctx);
        assert!(out.contains("traza descartada"));
    }
}
