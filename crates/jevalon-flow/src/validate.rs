use crate::model::{Criteria, FlowDef, NodeDef, NodeType, OutputDef};
use crate::{DEFAULT_MIN_CONFIDENCE, DEFAULT_THRESHOLD, ERROR, LOW_CONFIDENCE};

/// Nombre reservado: el TUI lo usa como puerto fijo del tráfico sin flujo.
const PASSTHROUGH: &str = "passthrough";
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Flujo validado, con los valores por defecto ya aplicados.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub name: String,
    pub description: String,
    pub start: String,
    pub nodes: BTreeMap<String, Node>,
    pub outputs: BTreeMap<String, OutputDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(rename = "type")]
    pub ty: NodeType,
    #[serde(default)]
    pub instructions: String,
    /// Solo `rule`: expresión CEL ya compilada como texto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    pub criteria: Option<Criteria>,
    pub threshold: f64,
    pub backend: String,
    pub model: String,
    pub min_confidence: f64,
    /// Puerto → destino (nodo o salida).
    pub out: BTreeMap<String, String>,
    /// Solo `score`: rangos ordenados `(desde, hasta, puerto)`.
    pub ranges: Vec<(f64, f64, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowError {
    Yaml(String),
    BadName(String),
    NameClash(String),
    UnknownStart(String),
    UnknownTarget { node: String, port: String, target: String },
    MissingPort { node: String, port: String },
    UnknownPort { node: String, port: String },
    BadCriteria { node: String, reason: String },
    BadExpression { node: String, reason: String },
    BadRanges { node: String, reason: String },
    OutOfRange { node: String, field: &'static str },
    BadReference { node: String, reference: String },
    UnknownBackend { node: String, backend: String },
    MissingModel(String),
    Cycle(String),
    Unreachable(String),
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml(e) => write!(f, "YAML inválido: {e}"),
            Self::BadName(n) => write!(f, "nombre de flujo inválido: {n:?} (usa [a-z0-9-])"),
            Self::NameClash(n) => write!(f, "{n:?} es a la vez nodo y salida"),
            Self::UnknownStart(n) => write!(f, "start apunta a {n:?}, que no existe"),
            Self::UnknownTarget { node, port, target } => write!(f, "{node}.{port} apunta a {target:?}, que no existe"),
            Self::MissingPort { node, port } => write!(f, "{node} no cablea el puerto {port:?}"),
            Self::UnknownPort { node, port } => write!(f, "{node} cablea un puerto desconocido: {port:?}"),
            Self::BadCriteria { node, reason } => write!(f, "{node}: {reason}"),
            Self::BadExpression { node, reason } => write!(f, "{node}: expresión CEL inválida: {reason}"),
            Self::BadRanges { node, reason } => write!(f, "{node}: rangos inválidos: {reason}"),
            Self::OutOfRange { node, field } => write!(f, "{node}: {field} debe estar en [0, 1]"),
            Self::BadReference { node, reference } => write!(f, "{node}: referencia desconocida {reference:?}"),
            Self::UnknownBackend { node, backend } => write!(f, "{node}: backend desconocido {backend:?}"),
            Self::MissingModel(n) => write!(f, "{n}: sin modelo (decláralo en el nodo o en defaults)"),
            Self::Cycle(n) => write!(f, "ciclo en el nodo {n}"),
            Self::Unreachable(n) => write!(f, "el nodo {n} no es alcanzable desde start"),
        }
    }
}

impl std::error::Error for FlowError {}

pub fn parse(name: &str, yaml: &str, backends: &[&str], default_backend: &str) -> Result<Flow, FlowError> {
    let def: FlowDef = serde_yaml::from_str(yaml).map_err(|e| FlowError::Yaml(e.to_string()))?;
    validate(name, def, backends, default_backend)
}

pub fn validate(name: &str, def: FlowDef, backends: &[&str], default_backend: &str) -> Result<Flow, FlowError> {
    // `passthrough` es el puerto fijo del TUI; ningún flujo puede reclamarlo.
    if !valid_name(name) || name == PASSTHROUGH {
        return Err(FlowError::BadName(name.into()));
    }
    if let Some(n) = def.nodes.keys().find(|n| def.outputs.contains_key(*n)) {
        return Err(FlowError::NameClash(n.clone()));
    }
    if !def.nodes.contains_key(&def.start) && !def.outputs.contains_key(&def.start) {
        return Err(FlowError::UnknownStart(def.start.clone()));
    }
    let mut nodes = BTreeMap::new();
    for (n, d) in &def.nodes {
        nodes.insert(n.clone(), node(n, d, &def, backends, default_backend)?);
    }
    for (out_name, o) in &def.outputs {
        if let Some(data) = &o.data {
            check_refs(out_name, data, &nodes)?;
        }
    }
    check_graph(&def.start, &nodes)?;
    Ok(Flow { name: name.into(), description: def.description, start: def.start, nodes, outputs: def.outputs })
}

fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn node(name: &str, d: &NodeDef, def: &FlowDef, backends: &[&str], default_backend: &str) -> Result<Node, FlowError> {
    let bad = |reason: &str| FlowError::BadCriteria { node: name.into(), reason: reason.into() };
    if d.when.is_some() && d.ty != NodeType::Rule {
        return Err(bad("when solo vale para rule"));
    }
    if d.ty == NodeType::Rule {
        let when = d.when.clone().ok_or_else(|| bad("rule necesita when"))?;
        if let Err(e) = crate::program::compiled(&when) {
            return Err(FlowError::BadExpression { node: name.into(), reason: e.to_string() });
        }
        if d.criteria.is_some() || d.threshold.is_some() || d.backend.is_some() || d.model.is_some() {
            return Err(bad("rule solo admite when y out"));
        }
        check_ports(name, d, def, &["true".to_string(), "false".to_string()], false)?;
        return Ok(Node {
            ty: NodeType::Rule,
            instructions: String::new(),
            when: Some(when),
            criteria: None,
            threshold: DEFAULT_THRESHOLD,
            backend: crate::RULE_BACKEND.into(),
            model: crate::RULE_BACKEND.into(),
            min_confidence: 0.0,
            out: d.out.clone(),
            ranges: Vec::new(),
        });
    }
    let backend =
        d.backend.clone().or_else(|| def.defaults.backend.clone()).unwrap_or_else(|| default_backend.to_string());
    if !backends.contains(&backend.as_str()) {
        return Err(FlowError::UnknownBackend { node: name.into(), backend });
    }
    let model =
        d.model.clone().or_else(|| def.defaults.model.clone()).ok_or_else(|| FlowError::MissingModel(name.into()))?;
    if d.threshold.is_some() && d.ty != NodeType::Noul {
        return Err(bad("threshold solo vale para noul"));
    }
    let threshold = d.threshold.unwrap_or(DEFAULT_THRESHOLD);
    let min_confidence = d.min_confidence.or(def.defaults.min_confidence).unwrap_or(DEFAULT_MIN_CONFIDENCE);
    for (field, v) in [("threshold", threshold), ("min_confidence", min_confidence)] {
        if !(0.0..=1.0).contains(&v) {
            return Err(FlowError::OutOfRange { node: name.into(), field });
        }
    }

    let mut ranges = Vec::new();
    let answer_ports: Vec<String> = match (d.ty, &d.criteria) {
        // Los criterios `true`/`false` conviven con salidas por rangos: solo viajan a System One.
        (NodeType::Noul, c)
            if c.as_ref()
                .is_none_or(|c| matches!(c, Criteria::Options(m) if m.keys().all(|k| k == "true" || k == "false")))
                && d.out.keys().any(|p| p.contains("..")) =>
        {
            if d.threshold.is_some() {
                return Err(bad("un noul con rangos no admite threshold"));
            }
            ranges = ranges_for(name, &d.out, 1.0)?;
            ranges.iter().map(|(_, _, p)| p.clone()).collect()
        }
        (NodeType::Noul, None) => vec!["true".into(), "false".into()],
        (NodeType::Noul, Some(Criteria::Options(m))) if m.keys().all(|k| k == "true" || k == "false") => {
            vec!["true".into(), "false".into()]
        }
        (NodeType::Noul, _) => return Err(bad("noul solo admite criteria con claves \"true\" y \"false\"")),
        (NodeType::Choice, Some(Criteria::Options(m))) if m.keys().any(|k| k == ERROR || k == LOW_CONFIDENCE) => {
            return Err(bad("las opciones no pueden llamarse error ni low-confidence"));
        }
        (NodeType::Choice, Some(Criteria::Options(m))) if (2..=255).contains(&m.len()) => m.keys().cloned().collect(),
        (NodeType::Choice, _) => return Err(bad("choice necesita entre 2 y 255 opciones")),
        (NodeType::Score, Some(Criteria::Levels(l))) if (2..=26).contains(&l.len()) => {
            ranges = ranges_for(name, &d.out, (l.len() - 1) as f64)?;
            ranges.iter().map(|(_, _, p)| p.clone()).collect()
        }
        (NodeType::Score, _) => return Err(bad("score necesita entre 2 y 26 niveles")),
        (NodeType::Rule, _) => unreachable!("rule se valida antes"),
    };

    check_ports(name, d, def, &answer_ports, true)?;

    Ok(Node {
        ty: d.ty,
        instructions: d.instructions.clone(),
        when: None,
        criteria: d.criteria.clone(),
        threshold,
        backend,
        model,
        min_confidence,
        out: d.out.clone(),
        ranges,
    })
}

/// Puertos de `d`: solo los de respuesta, `error` y `low-confidence` (si `allow_low_confidence`), y cada destino existe.
fn check_ports(
    name: &str,
    d: &NodeDef,
    def: &FlowDef,
    answer_ports: &[String],
    allow_low_confidence: bool,
) -> Result<(), FlowError> {
    for (port, target) in &d.out {
        let common = port == ERROR || (allow_low_confidence && port == LOW_CONFIDENCE);
        if !common && !answer_ports.contains(port) {
            return Err(FlowError::UnknownPort { node: name.into(), port: port.clone() });
        }
        if !def.nodes.contains_key(target) && !def.outputs.contains_key(target) {
            return Err(FlowError::UnknownTarget { node: name.into(), port: port.clone(), target: target.clone() });
        }
    }
    if let Some(port) = answer_ports.iter().find(|p| !d.out.contains_key(*p)) {
        return Err(FlowError::MissingPort { node: name.into(), port: port.clone() });
    }
    Ok(())
}

/// Rangos `a..b` de un score o un noul: semiabiertos, ordenados, contiguos y cubriendo `[0, top]`.
fn ranges_for(name: &str, out: &BTreeMap<String, String>, top: f64) -> Result<Vec<(f64, f64, String)>, FlowError> {
    let bad = |reason: String| FlowError::BadRanges { node: name.into(), reason };
    let mut ranges = Vec::new();
    for port in out.keys().filter(|p| *p != ERROR && *p != LOW_CONFIDENCE) {
        let parsed = port
            .split_once("..")
            .and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)));
        let Some((a, b)) = parsed else {
            return Err(FlowError::UnknownPort { node: name.into(), port: port.clone() });
        };
        if a >= b {
            return Err(bad(format!("{port}: el inicio debe ser menor que el final")));
        }
        ranges.push((a, b, port.clone()));
    }
    ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
    match (ranges.first(), ranges.last()) {
        (Some(first), Some(last)) if first.0 == 0.0 && last.1 == top => {}
        _ => return Err(bad(format!("deben cubrir 0..{top}"))),
    }
    for w in ranges.windows(2) {
        if w[0].1 != w[1].0 {
            return Err(bad(format!("hueco o solape entre {} y {}", w[0].2, w[1].2)));
        }
    }
    Ok(ranges)
}

/// Las referencias `$answer/<nodo>` de una salida deben nombrar un nodo existente.
fn check_refs(output: &str, v: &serde_json::Value, nodes: &BTreeMap<String, Node>) -> Result<(), FlowError> {
    match v {
        serde_json::Value::String(s) => match s.strip_prefix("$answer/") {
            Some(n) if !nodes.contains_key(n) => {
                Err(FlowError::BadReference { node: output.into(), reference: s.clone() })
            }
            _ => Ok(()),
        },
        serde_json::Value::Array(a) => a.iter().try_for_each(|x| check_refs(output, x, nodes)),
        serde_json::Value::Object(m) => m.values().try_for_each(|x| check_refs(output, x, nodes)),
        _ => Ok(()),
    }
}

/// Sin ciclos y con todos los nodos alcanzables desde `start`.
fn check_graph(start: &str, nodes: &BTreeMap<String, Node>) -> Result<(), FlowError> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Visiting,
        Done,
    }
    fn visit<'a>(
        n: &'a str,
        nodes: &'a BTreeMap<String, Node>,
        marks: &mut BTreeMap<&'a str, Mark>,
    ) -> Result<(), FlowError> {
        match marks.get(n) {
            Some(Mark::Done) => return Ok(()),
            Some(Mark::Visiting) => return Err(FlowError::Cycle(n.to_string())),
            None => {}
        }
        let Some(node) = nodes.get(n) else { return Ok(()) };
        marks.insert(n, Mark::Visiting);
        for t in node.out.values() {
            visit(t, nodes, marks)?;
        }
        marks.insert(n, Mark::Done);
        Ok(())
    }
    let mut marks = BTreeMap::new();
    visit(start, nodes, &mut marks)?;
    match nodes.keys().find(|n| !marks.contains_key(n.as_str())) {
        Some(n) => Err(FlowError::Unreachable(n.clone())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKENDS: [&str; 2] = ["typesafe", "ollama"];

    const BASE: &str = r#"
defaults: { backend: ollama, model: nimble }
start: destructive
nodes:
  destructive:
    type: noul
    instructions: "¿Destructivo?"
    threshold: 0.8
    out: { "true": deny, "false": kind, error: abstain }
  kind:
    type: choice
    backend: typesafe
    model: jev-latest
    instructions: "¿Tipo?"
    criteria: { code-edit: "Editar", shell: "Comandos", research: ~ }
    out: { code-edit: allow, shell: risk, research: allow, low-confidence: ask }
  risk:
    type: score
    instructions: "¿Riesgo?"
    criteria: ["ninguno", "bajo", "medio", "alto"]
    out: { "0..1.5": allow, "1.5..3": ask }
outputs:
  allow: { outcome: allow }
  deny: { outcome: deny, data: { reason: destructivo } }
  ask: { outcome: ask-user }
  abstain: { outcome: abstain }
"#;

    fn ok(yaml: &str) -> Flow {
        parse("agent-guard", yaml, &BACKENDS, "ollama").unwrap_or_else(|e| panic!("{e}"))
    }

    fn err(yaml: &str) -> FlowError {
        parse("agent-guard", yaml, &BACKENDS, "ollama").expect_err("debía ser inválido")
    }

    fn with(from: &str, to: &str) -> String {
        assert!(BASE.contains(from), "el texto base no contiene {from:?}");
        BASE.replace(from, to)
    }

    #[test]
    fn base_flow_is_valid_and_applies_defaults() {
        let f = ok(BASE);
        assert_eq!(f.name, "agent-guard");
        assert_eq!(f.start, "destructive");
        let d = &f.nodes["destructive"];
        assert_eq!((d.backend.as_str(), d.model.as_str(), d.threshold), ("ollama", "nimble", 0.8));
        assert_eq!(d.min_confidence, DEFAULT_MIN_CONFIDENCE);
        let k = &f.nodes["kind"];
        assert_eq!((k.backend.as_str(), k.model.as_str()), ("typesafe", "jev-latest"));
        assert_eq!(k.threshold, DEFAULT_THRESHOLD);
        let r = &f.nodes["risk"];
        assert_eq!(r.ranges, vec![(0.0, 1.5, "0..1.5".to_string()), (1.5, 3.0, "1.5..3".to_string())]);
    }

    #[test]
    fn default_backend_applies_when_nothing_is_declared() {
        let f = ok(&with("defaults: { backend: ollama, model: nimble }", "defaults: { model: nimble }"));
        assert_eq!(f.nodes["destructive"].backend, "ollama");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        assert!(matches!(err(&with("threshold: 0.8", "treshold: 0.8")), FlowError::Yaml(_)));
    }

    #[test]
    fn bad_flow_name() {
        assert!(matches!(parse("Agent Guard", BASE, &BACKENDS, "ollama").unwrap_err(), FlowError::BadName(_)));
    }

    #[test]
    fn passthrough_is_a_reserved_name() {
        assert!(matches!(parse("passthrough", BASE, &BACKENDS, "ollama").unwrap_err(), FlowError::BadName(_)));
    }

    #[test]
    fn choice_options_cannot_shadow_common_ports() {
        let e = err(&with("research: ~", "error: ~").replace("research: allow", "error: allow"));
        assert!(matches!(e, FlowError::BadCriteria { .. }));
    }

    #[test]
    fn unknown_start() {
        assert!(matches!(err(&with("start: destructive", "start: nope")), FlowError::UnknownStart(_)));
    }

    #[test]
    fn unknown_target() {
        assert!(matches!(err(&with("research: allow", "research: nowhere")), FlowError::UnknownTarget { .. }));
    }

    #[test]
    fn cycle() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""1.5..3": destructive"#)), FlowError::Cycle(_)));
    }

    #[test]
    fn missing_answer_port() {
        let e = err(&with("research: allow, ", ""));
        assert_eq!(e, FlowError::MissingPort { node: "kind".into(), port: "research".into() });
    }

    #[test]
    fn unknown_port() {
        assert!(matches!(err(&with("error: abstain", "maybe: abstain")), FlowError::UnknownPort { .. }));
    }

    #[test]
    fn score_ranges_with_a_gap() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""2..3": ask"#)), FlowError::BadRanges { .. }));
    }

    #[test]
    fn score_ranges_not_reaching_the_top() {
        assert!(matches!(err(&with(r#""1.5..3": ask"#, r#""1.5..2": ask"#)), FlowError::BadRanges { .. }));
    }

    #[test]
    fn choice_with_one_option() {
        let e = err(&with(
            r#"criteria: { code-edit: "Editar", shell: "Comandos", research: ~ }"#,
            r#"criteria: { code-edit: "Editar" }"#,
        ));
        assert!(matches!(e, FlowError::BadCriteria { .. }));
    }

    #[test]
    fn score_with_one_level() {
        assert!(matches!(
            err(&with(r#"criteria: ["ninguno", "bajo", "medio", "alto"]"#, r#"criteria: ["ninguno"]"#)),
            FlowError::BadCriteria { .. }
        ));
    }

    #[test]
    fn threshold_out_of_range() {
        assert!(matches!(err(&with("threshold: 0.8", "threshold: 1.8")), FlowError::OutOfRange { .. }));
    }

    #[test]
    fn threshold_on_a_choice_is_rejected() {
        assert!(matches!(
            err(&with("instructions: \"¿Tipo?\"", "instructions: \"¿Tipo?\"\n    threshold: 0.5")),
            FlowError::BadCriteria { .. }
        ));
    }

    #[test]
    fn unknown_backend() {
        assert!(matches!(err(&with("backend: typesafe", "backend: openai")), FlowError::UnknownBackend { .. }));
    }

    #[test]
    fn missing_model() {
        assert!(matches!(
            err(&with("defaults: { backend: ollama, model: nimble }", "defaults: { backend: ollama }")),
            FlowError::MissingModel(_)
        ));
    }

    #[test]
    fn unreachable_node() {
        let orphan =
            "  orphan:\n    type: noul\n    instructions: x\n    out: { \"true\": allow, \"false\": allow }\noutputs:";
        assert_eq!(err(&with("outputs:", orphan)), FlowError::Unreachable("orphan".into()));
    }

    #[test]
    fn node_and_output_names_clash() {
        let clash = "outputs:\n  risk: { outcome: x }";
        assert!(matches!(err(&with("outputs:", clash)), FlowError::NameClash(_)));
    }

    #[test]
    fn flow_round_trips_through_json() {
        let f = ok(BASE);
        let back: Flow = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn definition_without_instructions_deserializes() {
        let f = ok(BASE);
        let mut json = serde_json::to_value(&f).unwrap();
        for node in json["nodes"].as_object_mut().unwrap().values_mut() {
            node.as_object_mut().unwrap().remove("instructions");
        }
        let back: Flow = serde_json::from_value(json).unwrap();
        assert!(back.nodes.values().all(|n| n.instructions.is_empty()));
        assert_eq!(back.start, f.start);
    }

    const RULES: &str = r#"
defaults: { backend: ollama, model: nimble }
start: user
nodes:
  user: { type: rule, when: "has(input.from_user) && input.from_user", out: { "true": yes, "false": ask } }
  ask:
    type: noul
    instructions: "¿Sí?"
    out: { "true": yes, "false": no }
outputs:
  yes: { outcome: ok }
  no: { outcome: ok }
"#;

    #[test]
    fn rule_node_is_valid_and_needs_no_backend() {
        let f = ok(RULES);
        let r = &f.nodes["user"];
        assert_eq!(r.ty, NodeType::Rule);
        assert_eq!(r.when.as_deref(), Some("has(input.from_user) && input.from_user"));
        assert_eq!((r.backend.as_str(), r.model.as_str()), (crate::RULE_BACKEND, crate::RULE_BACKEND));
    }

    #[test]
    fn rule_without_when_is_invalid() {
        let y = RULES.replace(r#"when: "has(input.from_user) && input.from_user", "#, "");
        assert!(matches!(err(&y), FlowError::BadCriteria { .. }));
    }

    #[test]
    fn broken_cel_is_invalid_not_a_panic() {
        let y = RULES.replace("has(input.from_user) && input.from_user", "input. &&");
        assert!(matches!(err(&y), FlowError::BadExpression { .. }));
    }

    #[test]
    fn when_on_a_noul_is_invalid() {
        let y = RULES.replace(r#"instructions: "¿Sí?""#, "instructions: \"¿Sí?\"\n    when: \"true\"");
        assert!(matches!(err(&y), FlowError::BadCriteria { .. }));
    }

    #[test]
    fn rule_must_wire_true_and_false() {
        let y = RULES.replace(r#", "false": ask"#, "");
        assert!(matches!(err(&y), FlowError::MissingPort { .. }));
    }

    const RANGES: &str = r#"
defaults: { backend: ollama, model: nimble }
start: worth
nodes:
  worth:
    type: noul
    instructions: "¿Vale la pena?"
    out: { "0..0.2": sleep, "0.2..0.5": unsure, "0.5..1": wake }
outputs:
  sleep: { outcome: ok, data: { wake: false, probability: "$answer/worth" } }
  unsure: { outcome: ok, data: { wake: true, why: "$input/reason" } }
  wake: { outcome: ok }
"#;

    #[test]
    fn noul_accepts_ranges_over_zero_one() {
        let f = ok(RANGES);
        assert_eq!(f.nodes["worth"].ranges.len(), 3);
    }

    #[test]
    fn noul_ranges_accept_true_false_criteria_but_nothing_else() {
        let with = |c: &str| {
            RANGES.replace(r#"instructions: "¿Vale la pena?""#, &format!("instructions: \"x\"\n    criteria: {c}"))
        };
        assert_eq!(ok(&with(r#"{ "true": "Sí", "false": "No" }"#)).nodes["worth"].ranges.len(), 3);
        assert!(matches!(err(&with(r#"{ quizá: "Tal vez" }"#)), FlowError::BadCriteria { .. }));
    }

    #[test]
    fn noul_ranges_must_cover_zero_one() {
        let y = RANGES.replace(r#""0.5..1": wake"#, r#""0.5..0.9": wake"#);
        assert!(matches!(err(&y), FlowError::BadRanges { .. }));
    }

    #[test]
    fn noul_ranges_and_threshold_do_not_mix() {
        let y = RANGES.replace(r#"instructions: "¿Vale la pena?""#, "instructions: \"x\"\n    threshold: 0.3");
        assert!(matches!(err(&y), FlowError::BadCriteria { .. }));
    }

    #[test]
    fn answer_reference_must_name_a_node() {
        let y = RANGES.replace("$answer/worth", "$answer/nobody");
        assert!(matches!(err(&y), FlowError::BadReference { .. }));
    }
}
