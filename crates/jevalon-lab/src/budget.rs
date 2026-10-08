//! Presupuesto de `record` y `live`: cota previa, confirmación y cuenta corriente.

use jevalon_flow::{Flow, NodeType};
use jevalon_hub::lab::config::Budget;
use std::io::{BufRead, Write};

/// Nodos Jev del camino más largo del flujo: cota superior de las llamadas de una ejecución.
pub fn longest_path(flow: &Flow) -> u64 {
    fn walk(flow: &Flow, at: &str, seen: &mut Vec<String>) -> u64 {
        let Some(node) = flow.nodes.get(at) else { return 0 };
        if seen.iter().any(|s| s == at) {
            return 0;
        }
        seen.push(at.to_string());
        let below = node.out.values().map(|to| walk(flow, to, seen)).max().unwrap_or(0);
        seen.pop();
        below + u64::from(node.ty != NodeType::Rule)
    }
    walk(flow, &flow.start, &mut Vec::new())
}

/// Muestra el mensaje y lee una línea; solo `s`, `si`, `sí`, `y` o `yes` confirman.
pub fn ask(message: &str, input: &mut impl BufRead) -> bool {
    print!("{message}\n¿Continuar? [s/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    input.read_line(&mut line).is_ok() && matches!(line.trim().to_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes")
}

/// Llamadas y coste conocido consumidos hasta ahora.
pub struct Tally {
    budget: Budget,
    pub calls: u64,
    pub cost: f64,
}

impl Tally {
    pub fn new(budget: Budget) -> Self {
        Self { budget, calls: 0, cost: 0.0 }
    }

    /// ¿Ejecutar `next` llamadas más rompería el presupuesto?
    pub fn exhausted(&self, next: u64) -> bool {
        self.calls + next > self.budget.max_calls || self.cost > self.budget.max_cost_usd
    }
}
