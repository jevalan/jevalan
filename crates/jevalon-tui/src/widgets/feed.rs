//! Feed de decisiones recientes, seleccionable y navegable.

use crate::screen::Ctx;
use crate::store::Decision;
use crate::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Widget};

/// Línea de una decisión: `{hh:mm:ss} {verdict:<7} {client:<10} {hook:<16} {confidence:.2}`
pub fn row(d: &Decision) -> Line<'static> {
    let ts_str = if d.ts.len() >= 19 { d.ts[11..19].to_string() } else { "--:--:--".to_string() };

    let verdict_str = match d.verdict {
        jevalon_events::Verdict::Allow => "allow",
        jevalon_events::Verdict::Deny => "deny",
        jevalon_events::Verdict::Abstain => "abstain",
    };
    let verdict_str = format!("{:<7}", verdict_str);

    let client_str = if d.client.len() > 10 { format!("{:.10}", d.client) } else { format!("{:<10}", d.client) };
    let hook_str = if d.hook.len() > 16 { format!("{:.16}", d.hook) } else { format!("{:<16}", d.hook) };

    Line::from(vec![Span::raw(format!("{} {} {} {} {:.2}", ts_str, verdict_str, client_str, hook_str, d.confidence))])
}

/// Dibuja el panel del feed con las decisiones recientes.
pub fn render(ctx: &Ctx, selected: usize, focused: bool, area: Rect, buf: &mut Buffer) {
    if area.height == 0 || area.width == 0 {
        return;
    }

    let decisions: Vec<&Decision> = ctx.store.decisions().collect();

    if decisions.is_empty() {
        return;
    }

    let items: Vec<ListItem> = decisions.iter().map(|d| ListItem::new(row(d))).collect();

    let _state = ListState::default().with_selected(Some(selected));
    let list = if focused { List::new(items).style(theme::accent()) } else { List::new(items) };

    list.render(area, buf);

    // Aplicar highlight invertido si estamos en foco.
    if focused && selected < decisions.len() {
        for x in area.left()..area.right() {
            if let Some(y) = area.top().checked_add(selected as u16)
                && y < area.bottom()
                && buf.area.contains((x, y).into())
            {
                let cell = &mut buf[(x, y)];
                cell.set_style(theme::accent());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Decision;
    use jevalon_events::Verdict;
    use std::time::Instant;

    fn plain(l: Line) -> String {
        l.spans.iter().map(|s| s.content.to_string()).collect()
    }

    fn decision(ts: &str, client: &str) -> Decision {
        Decision {
            trace_id: "t".into(),
            ts: ts.into(),
            at: Instant::now(),
            verdict: Verdict::Allow,
            client: client.into(),
            hook: "jev-belay".into(),
            confidence: 0.876,
        }
    }

    #[test]
    fn row_format() {
        assert_eq!(
            plain(row(&decision("2026-10-07T14:02:11Z", "crush"))),
            "14:02:11 allow   crush      jev-belay        0.88"
        );
        assert!(plain(row(&decision("", "a-very-long-client-name"))).starts_with("--:--:-- allow   a-very-lon "));
    }
}
