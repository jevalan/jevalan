//! Barra de métricas resumen y detalle según la selección.

use crate::screen::Ctx;
use crate::theme;
use crate::topology::NodeId;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Sparkline, Widget};

/// Línea de métricas agregadas: `allow X% · deny Y% · abstain Z% · err N · jev Xms · laya —`
pub fn summary(ctx: &Ctx) -> Line<'static> {
    let v = ctx.store.verdicts();
    let jev = ctx.store.engine("jev");
    let laya = ctx.store.engine("laya");

    let spans = vec![
        Span::styled("allow ", theme::verdict(jevalon_events::Verdict::Allow)),
        Span::raw(format!("{}% ", v.pct(jevalon_events::Verdict::Allow))),
        Span::styled("· deny ", theme::text()),
        Span::styled(
            format!("{}% ", v.pct(jevalon_events::Verdict::Deny)),
            theme::verdict(jevalon_events::Verdict::Deny),
        ),
        Span::styled("· abstain ", theme::text()),
        Span::styled(
            format!("{}% ", v.pct(jevalon_events::Verdict::Abstain)),
            theme::verdict(jevalon_events::Verdict::Abstain),
        ),
        Span::styled("· err ", theme::text()),
        Span::raw(format!("{} ", ctx.store.errors())),
        Span::styled("· jev ", theme::text()),
        Span::raw(match jev.and_then(|e| e.last_ms) {
            Some(ms) => format!("{}ms ", ms),
            None => "— ".into(),
        }),
        Span::styled("· laya ", theme::text()),
        Span::raw(match laya.and_then(|e| e.last_ms) {
            Some(ms) => format!("{}ms", ms),
            None => "—".into(),
        }),
    ];

    Line::from(spans)
}

/// Línea de métricas para un nodo específico.
pub fn detail(ctx: &Ctx, id: &NodeId) -> Line<'static> {
    match id {
        NodeId::Client(name) => {
            let stats = ctx.store.client(name);
            let ago = stats.map(|s| ctx.now.saturating_duration_since(s.last_seen).as_secs()).unwrap_or(0);
            Line::from(vec![
                Span::raw(format!("{} ", name)),
                Span::styled("· ", theme::text()),
                Span::raw(format!("{} peticiones ", stats.map(|s| s.requests).unwrap_or(0))),
                Span::styled("· visto hace ", theme::text()),
                Span::raw(format!("{}s", ago)),
            ])
        }
        NodeId::Hook(name) => {
            let counts = ctx.store.hook(name);
            let c = counts.unwrap_or_default();
            Line::from(vec![
                Span::raw(format!("{} ", name)),
                Span::styled("· allow ", theme::text()),
                Span::raw(format!("{} ", c.allow)),
                Span::styled("· deny ", theme::text()),
                Span::raw(format!("{} ", c.deny)),
                Span::styled("· abstain ", theme::text()),
                Span::raw(format!("{}", c.abstain)),
            ])
        }
        NodeId::Engine(name) => {
            let stats = ctx.store.engine(name);
            let (calls, failures, avg_str) = match stats {
                Some(s) => (s.calls, s.failures, s.avg_ms().map(|a| format!("{:.0}ms", a)).unwrap_or("—".into())),
                None => (0, 0, "—".into()),
            };
            Line::from(vec![
                Span::raw(format!("{} ", name)),
                Span::styled("· ", theme::text()),
                Span::raw(format!("{} llamadas ", calls)),
                Span::styled("· ", theme::text()),
                Span::raw(format!("{} fallos ", failures)),
                Span::styled("· media ", theme::text()),
                Span::raw(avg_str),
            ])
        }
        NodeId::Hub => {
            let count = ctx.store.decisions().count();
            Line::from(vec![
                Span::raw("jevalon "),
                Span::styled("· ", theme::text()),
                Span::raw(format!("{} decisiones", count)),
            ])
        }
        NodeId::Overflow => {
            let n = ctx.topo.overflow();
            Line::from(vec![Span::raw(format!("+{} clientes más", n))])
        }
    }
}

/// Dibuja el panel de métricas: sparkline a la izquierda, detail/summary a la derecha.
pub fn render(ctx: &Ctx, selected: Option<&NodeId>, area: Rect, buf: &mut Buffer) {
    if area.height == 0 || area.width == 0 {
        return;
    }

    // Sparkline a la izquierda: 30 columnas.
    let sparkline_width = 30.min(area.width as usize);
    if sparkline_width > 0 {
        let data = ctx.store.sparkline(ctx.now);
        // Tomar las últimas 30 (o las que quepan).
        let start = data.len().saturating_sub(sparkline_width);
        let sparkline_data: Vec<u64> = data[start..].to_vec();

        let sparkline = Sparkline::default()
            .data(&sparkline_data)
            .style(theme::accent())
            .max(sparkline_data.iter().max().copied().unwrap_or(1));

        let sparkline_area =
            Rect { x: area.x, y: area.y, width: sparkline_width.min(u16::MAX as usize) as u16, height: area.height };
        sparkline.render(sparkline_area, buf);
    }

    // Texto a la derecha.
    let text_area = Rect {
        x: area.x + sparkline_width.min(area.width as usize) as u16,
        y: area.y,
        width: area.width.saturating_sub(sparkline_width.min(area.width as usize) as u16),
        height: area.height,
    };

    if text_area.width > 0 {
        let line = match selected {
            Some(id) => detail(ctx, id),
            None => summary(ctx),
        };
        line.render(text_area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::screen::Ctx;
    use crate::topology::NodeId;
    use jevalon_events::{Event, EventKind, SCHEMA_VERSION, Verdict};
    use std::time::{Duration, Instant};

    fn ev(trace: &str, seq: u64, kind: EventKind) -> Event {
        Event {
            v: SCHEMA_VERSION,
            id: "x".into(),
            ts: String::new(),
            trace_id: trace.into(),
            seq,
            source: "t".into(),
            kind,
        }
    }

    fn plain(l: Line) -> String {
        l.spans.iter().map(|s| s.content.to_string()).collect()
    }

    fn ctx() -> Ctx {
        let now = Instant::now();
        let mut c = Ctx::new(FxMode::Events, now);
        c.store.ingest(ev("a", 1, EventKind::RequestReceived { endpoint: "/".into(), client: "crush".into() }), now);
        c.store.ingest(ev("a", 2, EventKind::EngineRequest { engine: "jev".into(), hook: "is-malicious".into() }), now);
        c.store.ingest(
            ev(
                "a",
                3,
                EventKind::EngineResponse {
                    engine: "jev".into(),
                    hook: "is-malicious".into(),
                    ok: true,
                    duration_ms: 120,
                },
            ),
            now,
        );
        c.store.ingest(
            ev("a", 4, EventKind::HookEnd { hook: "is-malicious".into(), verdict: Verdict::Deny, duration_ms: 3 }),
            now,
        );
        c.store.ingest(
            ev(
                "a",
                5,
                EventKind::DecisionMade {
                    verdict: Verdict::Deny,
                    confidence: 0.9,
                    stops_at: "is-malicious".into(),
                    route: None,
                },
            ),
            now,
        );
        c.now = now + Duration::from_secs(3);
        c
    }

    #[test]
    fn summary_line() {
        assert_eq!(plain(summary(&ctx())), "allow 0% · deny 100% · abstain 0% · err 0 · jev 120ms · laya —");
    }

    #[test]
    fn detail_lines() {
        let c = ctx();
        assert_eq!(plain(detail(&c, &NodeId::Client("crush".into()))), "crush · 1 peticiones · visto hace 3s");
        assert_eq!(
            plain(detail(&c, &NodeId::Hook("is-malicious".into()))),
            "is-malicious · allow 0 · deny 1 · abstain 0"
        );
        assert_eq!(plain(detail(&c, &NodeId::Engine("jev".into()))), "jev · 1 llamadas · 0 fallos · media 120ms");
        assert_eq!(plain(detail(&c, &NodeId::Engine("laya".into()))), "laya · 0 llamadas · 0 fallos · media —");
        assert_eq!(plain(detail(&c, &NodeId::Hub)), "jevalon · 1 decisiones");
    }
}
