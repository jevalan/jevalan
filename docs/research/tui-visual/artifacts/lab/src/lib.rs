use jevalan_events::{Event, EventKind, new_event};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};
use serde_json::{Map, Value, json};
use std::io;
use tui_tree_widget::{Tree, TreeItem, TreeState};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    Root,
    Key(String),
    Index(usize),
}

#[derive(Clone, Debug)]
pub struct Fixture {
    pub id: &'static str,
    pub event: Event,
    pub value: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Json,
    Tree,
}

pub struct App {
    fixtures: Vec<Fixture>,
    fixture_index: usize,
    pub mode: Mode,
    tree_state: TreeState<Segment>,
    json_scroll: (u16, u16),
    detail_scroll: u16,
    body_size: (u16, u16),
    detail_height: u16,
    tree_area: Rect,
    should_quit: bool,
}

impl Default for App {
    fn default() -> Self {
        let mut app = Self {
            fixtures: fixtures(),
            fixture_index: 0,
            mode: Mode::Json,
            tree_state: TreeState::default(),
            json_scroll: (0, 0),
            detail_scroll: 0,
            body_size: (0, 0),
            detail_height: 0,
            tree_area: Rect::default(),
            should_quit: false,
        };
        app.reset_tree();
        app
    }
}

impl App {
    pub fn current_fixture(&self) -> &Fixture {
        &self.fixtures[self.fixture_index]
    }

    pub fn selected_path(&self) -> &[Segment] {
        self.tree_state.selected()
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    pub fn select_fixture(&mut self, index: usize) {
        if self.fixtures.is_empty() {
            return;
        }
        self.fixture_index = index % self.fixtures.len();
        self.json_scroll = (0, 0);
        self.detail_scroll = 0;
        self.reset_tree();
    }

    fn reset_tree(&mut self) {
        self.tree_state = TreeState::default();
        let root = vec![Segment::Root];
        self.tree_state.select(root.clone());
        self.tree_state.open(root);
    }

    pub fn handle_key(&mut self, code: crossterm::event::KeyCode) {
        use crossterm::event::KeyCode;
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Tab => {
                self.mode = match self.mode {
                    Mode::Json => Mode::Tree,
                    Mode::Tree => Mode::Json,
                };
            }
            KeyCode::Char(']') => self.select_fixture(self.fixture_index + 1),
            KeyCode::Char('[') => self.select_fixture(self.fixture_index + self.fixtures.len() - 1),
            KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Right if self.mode == Mode::Tree => {
                match code {
                    KeyCode::Up => {
                        self.tree_state.key_up();
                        self.tree_state.scroll_selected_into_view();
                    }
                    KeyCode::Down => {
                        self.tree_state.key_down();
                        self.tree_state.scroll_selected_into_view();
                    }
                    KeyCode::Left => {
                        self.tree_state.key_left();
                        self.tree_state.scroll_selected_into_view();
                    }
                    KeyCode::Right => {
                        self.tree_state.key_right();
                        self.tree_state.scroll_selected_into_view();
                    }
                    _ => {}
                }
                self.detail_scroll = 0;
            }
            KeyCode::Up => self.scroll_json(-1, 0),
            KeyCode::Down => self.scroll_json(1, 0),
            KeyCode::Left => self.scroll_json(0, -1),
            KeyCode::Right => self.scroll_json(0, 1),
            KeyCode::PageUp if self.mode == Mode::Json => self.scroll_json(-(self.body_size.1.max(1) as i32), 0),
            KeyCode::PageDown if self.mode == Mode::Json => self.scroll_json(self.body_size.1.max(1) as i32, 0),
            KeyCode::PageUp => {
                self.detail_scroll = self.detail_scroll.saturating_sub(self.detail_height.max(1));
            }
            KeyCode::PageDown => {
                self.detail_scroll = self.detail_scroll.saturating_add(self.detail_height.max(1));
            }
            _ => {}
        }
    }

    pub fn handle_mouse(&mut self, event: crossterm::event::MouseEvent) {
        use crossterm::event::MouseEventKind;
        if self.mode != Mode::Tree {
            return;
        }
        match event.kind {
            MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                if self.tree_area.contains(Position::new(event.column, event.row))
                    && self.tree_state.click_at(Position::new(event.column, event.row))
                {
                    self.detail_scroll = 0;
                }
            }
            MouseEventKind::ScrollUp if self.tree_area.contains(Position::new(event.column, event.row)) => {
                self.tree_state.key_up();
                self.tree_state.scroll_selected_into_view();
                self.detail_scroll = 0;
            }
            MouseEventKind::ScrollDown if self.tree_area.contains(Position::new(event.column, event.row)) => {
                self.tree_state.key_down();
                self.tree_state.scroll_selected_into_view();
                self.detail_scroll = 0;
            }
            _ => {}
        }
    }

    fn scroll_json(&mut self, vertical: i32, horizontal: i32) {
        let text = pretty_value(&self.current_fixture().value);
        let lines: Vec<_> = text.lines().collect();
        let max_y = max_scroll(lines.len(), self.body_size.1 as usize);
        let max_x = max_horizontal_scroll(&lines, self.body_size.0 as usize);
        self.json_scroll.0 = (i32::from(self.json_scroll.0) + vertical).clamp(0, max_y as i32) as u16;
        self.json_scroll.1 = (i32::from(self.json_scroll.1) + horizontal).clamp(0, max_x as i32) as u16;
    }

    pub fn draw(&mut self, frame: &mut Frame<'_>) {
        let area = frame.area();
        if area.width == 0 || area.height == 0 {
            return;
        }
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Min(1), Constraint::Length(3)])
            .split(area);
        let body = rows[1];
        self.body_size = (body.width.saturating_sub(2), body.height.saturating_sub(2));

        let fixture = self.current_fixture();
        let header = Paragraph::new(vec![
            Line::from(vec![
                Span::styled(format!("{} · synthetic", fixture.id), Style::default().fg(Color::Cyan)),
                Span::raw(format!(
                    " · {} · trace {} · seq {}",
                    fixture.event.kind.name(),
                    fixture.event.trace_id,
                    fixture.event.seq
                )),
            ]),
            Line::from(fixture_context(fixture)),
        ])
        .block(Block::default().borders(Borders::ALL).title("Jevalan visual lab"));
        frame.render_widget(header, rows[0]);

        match self.mode {
            Mode::Json => self.draw_json(frame, body),
            Mode::Tree => self.draw_tree(frame, body),
        }

        let help = Paragraph::new(match self.mode {
            Mode::Json => "Tab árbol/json · ↑↓ scroll · ←→ horizontal · PgUp/PgDn página · [ ] fixture · q salir",
            Mode::Tree => {
                "Tab árbol/json · clic selecciona, otro clic contrae/expande · rueda navega · ↑↓ navegar · ←→ contraer/expandir · [ ] fixture · q salir"
            }
        })
        .block(Block::default().borders(Borders::ALL));
        frame.render_widget(help, rows[2]);

        let lines = pretty_value(&self.current_fixture().value);
        let rows: Vec<_> = lines.lines().collect();
        let max_y = max_scroll(rows.len(), self.body_size.1 as usize);
        let max_x = max_horizontal_scroll(&rows, self.body_size.0 as usize);
        self.json_scroll.0 = self.json_scroll.0.min(max_y as u16);
        self.json_scroll.1 = self.json_scroll.1.min(max_x as u16);
    }

    fn draw_json(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let text = pretty_value(&self.current_fixture().value);
        let paragraph = Paragraph::new(text)
            .block(Block::default().borders(Borders::ALL).title("JSON del evento"))
            .scroll(self.json_scroll);
        frame.render_widget(paragraph, area);
    }

    fn draw_tree(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(56), Constraint::Percentage(44)])
            .split(area);
        self.tree_area = columns[0];
        let items = tree_items(&self.current_fixture().value).unwrap_or_default();
        if let Ok(tree) = Tree::new(&items) {
            frame.render_stateful_widget(
                tree.block(Block::default().borders(Borders::ALL).title("Árbol del mismo Value"))
                    .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
                    .highlight_symbol("» "),
                columns[0],
                &mut self.tree_state,
            );
        }
        let selected = self.tree_state.selected().to_vec();
        let selected_value = value_at_route(&self.current_fixture().value, &selected);
        let detail = selected_value.map(pretty_value).unwrap_or_else(|| "(selección sin valor)".into());
        self.detail_height = columns[1].height.saturating_sub(2);
        let max_y = max_scroll(detail.lines().count(), self.detail_height as usize);
        self.detail_scroll = self.detail_scroll.min(max_y as u16);
        let route = route_label(&selected);
        let paragraph = Paragraph::new(detail)
            .wrap(Wrap { trim: false })
            .scroll((self.detail_scroll, 0))
            .block(Block::default().borders(Borders::ALL).title(format!("Valor · {route}")));
        frame.render_widget(paragraph, columns[1]);
    }
}

pub fn fixtures() -> Vec<Fixture> {
    let f01 = json!({
        "root": {
            "value": "outer-value",
            "l1": {
                "value": null,
                "l2": {
                    "value": false,
                    "l3": {
                        "value": 0,
                        "l4": {
                            "value": "",
                            "l5": {
                                "value": "branch-value",
                                "l6": {
                                    "value": "deep-value",
                                    "items": [
                                        0, 1, 2, 3, 4, 5, 6, 7, 8, 9,
                                        10, 11, 12, 13, 14, 15, 16,
                                        { "value": "objetivo-ñ-42" },
                                        { "value": "otro-value" },
                                        19
                                    ]
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    let f02 = Value::String(format!("ñ漢🙂{}", "x".repeat(297)));
    let signals = Map::from_iter([
        ("destructive".into(), json!(0.2)),
        ("privilege".into(), json!(false)),
        ("repeated".into(), json!({ "value": 1 })),
    ]);

    let event01 = new_event(
        "synthetic-f01",
        1,
        "visual-lab",
        EventKind::NodeEnd {
            flow: "tool-risk-local".into(),
            node: "objetivo".into(),
            answer: f01,
            confidence: 1.0,
            port: "allow".into(),
        },
    );
    let event02 = new_event(
        "synthetic-f02",
        1,
        "visual-lab",
        EventKind::NodeEnd {
            flow: "tool-risk-local".into(),
            node: "instrucciones".into(),
            answer: f02,
            confidence: 1.0,
            port: "allow".into(),
        },
    );
    let event03 = new_event(
        "synthetic-f03",
        1,
        "visual-lab",
        EventKind::NodeAudit { flow: "tool-risk-local".into(), node: "heuristicas".into(), signals, rule: Some(1) },
    );

    vec![fixture_from_event("F01", event01), fixture_from_event("F02", event02), fixture_from_event("F03", event03)]
}

fn fixture_from_event(id: &'static str, event: Event) -> Fixture {
    let value = match &event.kind {
        EventKind::NodeEnd { answer, .. } => answer.clone(),
        EventKind::NodeAudit { signals, rule, .. } => json!({ "signals": signals, "rule": rule }),
        _ => Value::Null,
    };
    Fixture { id, event, value }
}

pub fn pretty_value(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "(JSON no disponible)".into())
}

fn tree_items(value: &Value) -> io::Result<Vec<TreeItem<'static, Segment>>> {
    Ok(vec![tree_item(value, Segment::Root, "respuesta", vec![Segment::Root])?])
}

fn tree_item(
    value: &Value,
    identifier: Segment,
    label: &str,
    route: Vec<Segment>,
) -> io::Result<TreeItem<'static, Segment>> {
    let text = match value {
        Value::Object(map) => format!("{label}: objeto ({})", map.len()),
        Value::Array(items) => format!("{label}: lista ({})", items.len()),
        Value::String(string) => format!("{label}: {}", preview(&json!(string), 56)),
        _ => format!("{label}: {}", value),
    };
    let children = match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, child)| {
                let segment = Segment::Key(key.clone());
                let mut child_route = route.clone();
                child_route.push(segment.clone());
                tree_item(child, segment, key, child_route)
            })
            .collect::<io::Result<Vec<_>>>()?,
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, child)| {
                let segment = Segment::Index(index);
                let mut child_route = route.clone();
                child_route.push(segment.clone());
                tree_item(child, segment, &format!("[{index}]"), child_route)
            })
            .collect::<io::Result<Vec<_>>>()?,
        _ => Vec::new(),
    };
    if children.is_empty() {
        Ok(TreeItem::new_leaf(identifier, Line::from(text)))
    } else {
        TreeItem::new(identifier, Line::from(text), children)
    }
}

fn preview(value: &Value, limit: usize) -> String {
    let text = value.to_string();
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() { format!("{prefix}…") } else { prefix }
}

pub fn value_at_route<'a>(value: &'a Value, route: &[Segment]) -> Option<&'a Value> {
    let mut current = value;
    for segment in route {
        match segment {
            Segment::Root => {}
            Segment::Key(key) => current = current.get(key)?,
            Segment::Index(index) => current = current.get(*index)?,
        }
    }
    Some(current)
}

pub fn route_label(route: &[Segment]) -> String {
    let mut label = String::from("$");
    for segment in route {
        match segment {
            Segment::Root => {}
            Segment::Key(key) => {
                label.push('.');
                label.push_str(key);
            }
            Segment::Index(index) => label.push_str(&format!("[{index}]")),
        }
    }
    label
}

pub fn max_scroll(content_len: usize, viewport_len: usize) -> usize {
    content_len.saturating_sub(viewport_len)
}

pub fn max_horizontal_scroll(lines: &[&str], viewport_width: usize) -> usize {
    lines.iter().map(|line| line.chars().count()).max().unwrap_or_default().saturating_sub(viewport_width)
}

fn fixture_context(fixture: &Fixture) -> String {
    match &fixture.event.kind {
        EventKind::NodeEnd { flow, node, .. } => format!("flow {flow} · node {node} · answer"),
        EventKind::NodeAudit { flow, node, rule, .. } => {
            let rule = rule
                .map(|index| format!("regla almacenada {index} (vista: {})", index + 1))
                .unwrap_or_else(|| "sin regla".into());
            format!("flow {flow} · node {node} · {rule}")
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn duplicate_key_text_has_distinct_full_routes() {
        let value = json!({ "left": { "value": null }, "right": { "value": false } });
        let left = [Segment::Root, Segment::Key("left".into()), Segment::Key("value".into())];
        let right = [Segment::Root, Segment::Key("right".into()), Segment::Key("value".into())];
        assert_ne!(left, right);
        assert_eq!(value_at_route(&value, &left), Some(&Value::Null));
        assert_eq!(value_at_route(&value, &right), Some(&Value::Bool(false)));
        assert_ne!(route_label(&left), route_label(&right));
    }

    #[test]
    fn f01_keeps_null_false_zero_and_empty_string_distinct() {
        let value = &fixtures()[0].value;
        let paths = [
            vec!["root", "l1", "value"],
            vec!["root", "l1", "l2", "value"],
            vec!["root", "l1", "l2", "l3", "value"],
            vec!["root", "l1", "l2", "l3", "l4", "value"],
        ];
        let found: Vec<_> = paths
            .iter()
            .map(|keys| {
                let mut route = vec![Segment::Root];
                route.extend(keys.iter().map(|key| Segment::Key((*key).into())));
                value_at_route(value, &route).unwrap().clone()
            })
            .collect();
        assert_eq!(found, vec![Value::Null, Value::Bool(false), json!(0), json!("")]);
    }

    #[test]
    fn f01_target_uses_the_complete_object_and_array_route() {
        let value = &fixtures()[0].value;
        let route = vec![
            Segment::Root,
            Segment::Key("root".into()),
            Segment::Key("l1".into()),
            Segment::Key("l2".into()),
            Segment::Key("l3".into()),
            Segment::Key("l4".into()),
            Segment::Key("l5".into()),
            Segment::Key("l6".into()),
            Segment::Key("items".into()),
            Segment::Index(17),
            Segment::Key("value".into()),
        ];
        assert_eq!(value_at_route(value, &route), Some(&json!("objetivo-ñ-42")));
        assert_eq!(fixtures()[0].event.kind.name(), "NODE_END");
    }

    #[test]
    fn f02_retains_every_unicode_scalar() {
        let value = &fixtures()[1].value;
        let text = value.as_str().unwrap();
        assert_eq!(text.chars().count(), 300);
        assert!(text.starts_with("ñ漢🙂"));
        assert_eq!(text.chars().last(), Some('x'));
        assert_eq!(text.chars().nth(3), Some('x'));
    }

    #[test]
    fn f03_uses_node_audit_data_and_stored_rule_index() {
        let fixture = &fixtures()[2];
        assert_eq!(fixture.event.kind.name(), "NODE_AUDIT");
        assert_eq!(fixture.value["signals"]["privilege"], false);
        assert_eq!(fixture.value["signals"]["repeated"]["value"], 1);
        assert_eq!(fixture.value["rule"], 1);
        assert!(fixture_context(fixture).contains("vista: 2"));
    }

    #[test]
    fn scroll_bounds_handle_empty_short_and_long_content() {
        assert_eq!(max_scroll(0, 8), 0);
        assert_eq!(max_scroll(4, 8), 0);
        assert_eq!(max_scroll(20, 8), 12);
        assert_eq!(max_horizontal_scroll(&[], 8), 0);
        assert_eq!(max_horizontal_scroll(&["short", "a much longer line"], 8), 10);
    }

    #[test]
    fn fixture_switch_resets_tree_selection_and_scroll() {
        let mut app = App::default();
        app.tree_state.select(vec![Segment::Root, Segment::Key("root".into())]);
        app.json_scroll = (4, 3);
        app.detail_scroll = 2;
        app.select_fixture(1);
        assert_eq!(app.current_fixture().id, "F02");
        assert_eq!(app.selected_path(), &[Segment::Root]);
        assert_eq!(app.json_scroll, (0, 0));
        assert_eq!(app.detail_scroll, 0);
    }

    #[test]
    fn mouse_click_selects_a_rendered_tree_row() {
        use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::default();
        app.set_mode(Mode::Tree);
        terminal.draw(|frame| app.draw(frame)).unwrap();

        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: app.tree_area.x + 2,
            row: app.tree_area.y + 2,
            modifiers: KeyModifiers::NONE,
        });

        assert_eq!(app.selected_path(), &[Segment::Root, Segment::Key("root".into())]);
    }

    #[test]
    fn renders_both_modes_in_tiny_backends_without_panicking() {
        for (width, height) in [(0, 0), (1, 1), (2, 2), (80, 24)] {
            for mode in [Mode::Json, Mode::Tree] {
                let backend = TestBackend::new(width, height);
                let mut terminal = Terminal::new(backend).unwrap();
                let mut app = App::default();
                app.set_mode(mode);
                terminal.draw(|frame| app.draw(frame)).unwrap();
            }
        }
    }
}
