//! Flujos de decisión sobre System One: modelo, validación y ejecución. Lógica pura.

mod model;
mod run;
mod validate;

pub use model::{Criteria, Defaults, FlowDef, NodeDef, NodeType, OutputDef};
pub use run::{Next, PathStep, Reply, Run, binary_confidence, question, reply_from_response, request_body};
pub use validate::{Flow, FlowError, Node, parse, validate};

pub const DEFAULT_THRESHOLD: f64 = 0.5;
pub const DEFAULT_MIN_CONFIDENCE: f64 = 0.5;
/// Puerto común: el backend falló o devolvió algo inservible.
pub const ERROR: &str = "error";
/// Puerto común: la confianza no alcanzó `min_confidence`.
pub const LOW_CONFIDENCE: &str = "low-confidence";
