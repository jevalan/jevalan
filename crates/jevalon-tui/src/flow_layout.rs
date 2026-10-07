//! Disposición en columnas del grafo de un flujo: una columna por profundidad. Lógica pura.

use jevalon_flow::Flow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlowNodeId {
    Node(String),
    Output(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub col: u16,
    pub row: u16,
}

fn id(flow: &Flow, name: &str) -> FlowNodeId {
    if flow.nodes.contains_key(name) { FlowNodeId::Node(name.into()) } else { FlowNodeId::Output(name.into()) }
}

/// Columna = camino más largo desde `start`, así toda arista va hacia la derecha.
pub fn columns(flow: &Flow) -> Vec<(FlowNodeId, Slot)> {
    fn dfs<'a>(n: &'a str, flow: &'a Flow, seen: &mut BTreeSet<&'a str>, post: &mut Vec<&'a str>) {
        if !seen.insert(n) {
            return;
        }
        if let Some(node) = flow.nodes.get(n) {
            for t in node.out.values() {
                dfs(t, flow, seen, post);
            }
        }
        post.push(n);
    }
    let mut post = Vec::new();
    dfs(&flow.start, flow, &mut BTreeSet::new(), &mut post);
    let topo: Vec<&str> = post.into_iter().rev().collect();

    let mut depth: BTreeMap<&str, u16> = BTreeMap::new();
    depth.insert(flow.start.as_str(), 0);
    for n in &topo {
        let d = depth[n];
        if let Some(node) = flow.nodes.get(*n) {
            for t in node.out.values() {
                let e = depth.entry(t.as_str()).or_insert(0);
                *e = (*e).max(d + 1);
            }
        }
    }

    let mut rows: BTreeMap<u16, u16> = BTreeMap::new();
    topo.iter()
        .map(|n| {
            let col = depth[n];
            let row = rows.entry(col).or_insert(0);
            let slot = Slot { col, row: *row };
            *row += 1;
            (id(flow, n), slot)
        })
        .collect()
}

/// Aristas `(origen, puerto, destino)` en orden estable.
pub fn edges(flow: &Flow) -> Vec<(FlowNodeId, String, FlowNodeId)> {
    flow.nodes
        .iter()
        .flat_map(|(name, node)| {
            node.out.iter().map(move |(port, target)| (FlowNodeId::Node(name.clone()), port.clone(), id(flow, target)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Flow {
        jevalon_flow::parse(
            "agent-guard",
            include_str!("../../../flows/agent-guard.yaml"),
            &["typesafe", "ollama"],
            "ollama",
        )
        .unwrap()
    }

    fn slot_of(cols: &[(FlowNodeId, Slot)], id: &FlowNodeId) -> Slot {
        cols.iter().find(|(n, _)| n == id).map(|(_, s)| *s).unwrap_or_else(|| panic!("{id:?} sin colocar"))
    }

    #[test]
    fn start_is_in_column_zero_and_depth_is_the_longest_path() {
        let cols = columns(&guard());
        assert_eq!(slot_of(&cols, &FlowNodeId::Node("destructive".into())), Slot { col: 0, row: 0 });
        assert_eq!(slot_of(&cols, &FlowNodeId::Node("risk".into())).col, 2);
        // allow cuelga de kind (1) y de risk (2): manda el camino más largo.
        assert_eq!(slot_of(&cols, &FlowNodeId::Output("allow".into())).col, 3);
    }

    #[test]
    fn every_edge_goes_right() {
        let flow = guard();
        let cols = columns(&flow);
        for (from, port, to) in edges(&flow) {
            assert!(slot_of(&cols, &from).col < slot_of(&cols, &to).col, "{from:?} -{port}-> {to:?}");
        }
    }

    #[test]
    fn no_two_items_share_a_slot() {
        let cols = columns(&guard());
        let slots: BTreeSet<(u16, u16)> = cols.iter().map(|(_, s)| (s.col, s.row)).collect();
        assert_eq!(slots.len(), cols.len());
    }

    #[test]
    fn edges_name_their_port() {
        let e = edges(&guard());
        assert!(e.contains(&(
            FlowNodeId::Node("destructive".into()),
            "true".into(),
            FlowNodeId::Output("deny".into())
        )));
        assert_eq!(e.len(), 3 + 4 + 2);
    }

    #[test]
    fn layout_is_deterministic() {
        assert_eq!(columns(&guard()), columns(&guard()));
    }
}
