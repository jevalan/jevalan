//! Pantalla de traza: línea temporal de eventos.

use crate::fx::FxState;
use crate::screen::{Ctx, KeyHint, Msg, Nav, Screen};
use crate::theme;
use jevalon_events::EventKind;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Row, Table};
use serde_json::Value;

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

/// Respuesta de un nodo en una palabra: número con dos decimales, texto, o «—» si el backend falló.
pub fn answer_text(answer: &Value) -> String {
    match answer {
        Value::Null => "—".into(),
        Value::String(t) => t.clone(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |x| format!("{x:.2}")),
        other => other.to_string(),
    }
}

pub fn detail(kind: &EventKind) -> String {
    match kind {
        EventKind::RequestReceived { client, endpoint, flow, backend } => {
            let target = flow.as_deref().or(backend.as_deref()).unwrap_or("-");
            format!("cliente {client} · {endpoint:?} · {target}").to_lowercase()
        }
        EventKind::NodeStart { node_type, backend, model, .. } => format!("{node_type} · {backend}/{model}"),
        EventKind::BackendRequest { backend, questions, .. } => format!("→ {backend} · {questions} preguntas"),
        EventKind::BackendResponse { backend, status, duration_ms, .. } => {
            format!("{backend} · {status} · {duration_ms} ms")
        }
        EventKind::NodeEnd { node, answer, confidence, port, .. } => {
            format!("{node} · {} · conf {confidence:.2} · → {port}", answer_text(answer))
        }
        EventKind::DecisionMade { outcome, path_len, duration_ms, .. } => {
            format!("{outcome} · {path_len} pasos · {duration_ms} ms")
        }
        EventKind::PassthroughDone { backend, model, status, duration_ms } => {
            format!("{backend}/{model} · {status} · {duration_ms} ms")
        }
        EventKind::Backends { backends } => format!("backends: {}", backends.join(", ")),
        EventKind::FlowLoaded { nodes, .. } => format!("{nodes} nodos"),
        EventKind::FlowInvalid { reason, .. } => reason.clone(),
        EventKind::FlowRemoved { .. } => "retirado".into(),
        EventKind::Error { stage, message } => format!("{stage}: {message}"),
        EventKind::Lagged { dropped } => format!("perdidos {dropped}"),
    }
}

/// Columna «nodo»: el nodo, backend o flujo al que se refiere el evento.
fn subject(kind: &EventKind) -> &str {
    match kind {
        EventKind::NodeStart { node, .. } | EventKind::NodeEnd { node, .. } => node,
        EventKind::BackendRequest { backend, .. }
        | EventKind::BackendResponse { backend, .. }
        | EventKind::PassthroughDone { backend, .. } => backend,
        EventKind::DecisionMade { flow, .. }
        | EventKind::FlowLoaded { flow, .. }
        | EventKind::FlowInvalid { flow, .. }
        | EventKind::FlowRemoved { flow } => flow,
        EventKind::Error { stage, .. } => stage,
        EventKind::RequestReceived { .. } | EventKind::Backends { .. } | EventKind::Lagged { .. } => "-",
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
        let (verdict_text, verdict_style) = trace
            .events
            .iter()
            .rev()
            .find_map(|(_, e)| match &e.kind {
                EventKind::DecisionMade { outcome, .. } => Some((outcome.clone(), theme::outcome(outcome))),
                EventKind::PassthroughDone { status, .. } => Some((format!("passthrough {status}"), theme::text())),
                EventKind::Error { .. } => Some(("error".to_string(), theme::error())),
                _ => None,
            })
            .unwrap_or_else(|| ("en curso".to_string(), theme::text()));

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
            let subject = subject(&event.kind);
            let detail_str = detail(&event.kind);

            let style = match &event.kind {
                EventKind::Error { .. } => theme::error(),
                EventKind::DecisionMade { outcome, .. } => theme::outcome(outcome),
                _ => theme::text(),
            };

            rows.push(Row::new(vec![seq, time, kind.to_string(), subject.to_string(), detail_str]).style(style));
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
        .header(Row::new(vec!["seq", "+ms", "tipo", "nodo", "detalle"]).style(theme::accent()))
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
        let end = EventKind::NodeEnd {
            flow: "agent-guard".into(),
            node: "destructive".into(),
            answer: serde_json::json!(0.912),
            confidence: 0.93,
            port: "false".into(),
        };
        assert_eq!(detail(&end), "destructive · 0.91 · conf 0.93 · → false");
        let failed = EventKind::NodeEnd {
            flow: "f".into(),
            node: "kind".into(),
            answer: Value::Null,
            confidence: 0.0,
            port: "error".into(),
        };
        assert_eq!(detail(&failed), "kind · — · conf 0.00 · → error");
        let d = EventKind::DecisionMade { flow: "f".into(), outcome: "deny".into(), path_len: 2, duration_ms: 412 };
        assert_eq!(detail(&d), "deny · 2 pasos · 412 ms");
        let e = EventKind::Error { stage: "backend".into(), message: "destructive: timeout".into() };
        assert_eq!(detail(&e), "backend: destructive: timeout");
        let r = EventKind::BackendResponse {
            backend: "ollama".into(),
            ok: true,
            status: 200,
            duration_ms: 38,
            input_tokens: None,
        };
        assert_eq!(detail(&r), "ollama · 200 · 38 ms");
    }

    #[test]
    fn shows_the_timeline_of_a_trace() {
        let now = Instant::now();
        let mut ctx = Ctx::new(FxMode::Events, now);
        for (offset, e) in crate::fake::trace(&mut crate::fake::Rng::new(5), "t1", "crush", &crate::fake::flows(), None)
        {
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
            for (offset, e) in
                crate::fake::trace(&mut crate::fake::Rng::new(5), "t1", "crush", &crate::fake::flows(), None)
            {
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
