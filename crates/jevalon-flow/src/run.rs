use crate::model::{Criteria, NodeType};
use crate::validate::{Flow, Node};
use crate::{ERROR, LOW_CONFIDENCE};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Respuesta de un backend a la pregunta de un nodo.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub answer: Value,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathStep {
    pub node: String,
    pub backend: String,
    pub model: String,
    /// `null` si el backend falló.
    pub answer: Value,
    pub confidence: Option<f64>,
    pub port: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Next<'f> {
    Ask {
        node: &'f str,
        backend: &'f str,
        model: &'f str,
        question: Value,
    },
    /// Un nodo `rule` se evalúa sin preguntar a nadie: ya queda registrado en el camino.
    Ruled(PathStep),
    Outcome {
        outcome: &'f str,
        /// Con las referencias `$input`/`$answer` ya resueltas.
        data: Option<Value>,
    },
    Failed {
        node: String,
        error: String,
        /// Falló una regla (su error puede citar valores de la entrada), no un backend.
        rule: bool,
    },
}

enum Pos {
    At(String),
    Failed(String, String, bool),
}

/// Una ejecución de un flujo. No hace I/O: quien la conduce pregunta al backend.
pub struct Run<'f> {
    flow: &'f Flow,
    input: Value,
    pos: Pos,
    path: Vec<PathStep>,
}

impl<'f> Run<'f> {
    pub fn new(flow: &'f Flow, input: Value) -> Self {
        Self { flow, input, pos: Pos::At(flow.start.clone()), path: Vec::new() }
    }

    // El nombre `next` viene fijado por la interfaz de la tarea; no es un Iterator.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Next<'f> {
        let flow = self.flow;
        if let Pos::At(name) = &self.pos
            && let Some((k, n)) = flow.nodes.get_key_value(name.as_str())
            && n.ty == NodeType::Rule
        {
            let when = n.when.as_deref().unwrap_or("false");
            let (answer, port) = match eval_rule(when, &self.input, &self.path) {
                Ok(b) => (Value::Bool(b), if b { "true" } else { "false" }.to_string()),
                Err(_) if n.out.contains_key(ERROR) => (Value::Null, ERROR.to_string()),
                Err(e) => {
                    self.pos = Pos::Failed(k.clone(), e, true);
                    let step = rule_step(k, Value::Null, ERROR);
                    self.path.push(step.clone());
                    return Next::Ruled(step);
                }
            };
            self.pos = Pos::At(n.out[&port].clone());
            let step = rule_step(k, answer, &port);
            self.path.push(step.clone());
            return Next::Ruled(step);
        }
        match &self.pos {
            Pos::Failed(node, error, rule) => Next::Failed { node: node.clone(), error: error.clone(), rule: *rule },
            Pos::At(name) => match flow.nodes.get_key_value(name.as_str()) {
                Some((k, n)) => Next::Ask { node: k, backend: &n.backend, model: &n.model, question: question(n) },
                None => {
                    let o = &flow.outputs[name.as_str()];
                    Next::Outcome {
                        outcome: &o.outcome,
                        data: o.data.as_ref().map(|d| resolve_refs(d, &self.input, &self.path)),
                    }
                }
            },
        }
    }

    /// Registra la respuesta del nodo actual y avanza. `None` si no había pregunta pendiente.
    pub fn answer(&mut self, result: Result<Reply, String>, duration_ms: u64) -> Option<&PathStep> {
        let Pos::At(current) = &self.pos else { return None };
        let flow = self.flow;
        let (name, node) = flow.nodes.get_key_value(current.as_str())?;
        if node.ty == NodeType::Rule {
            return None;
        }
        let step = |answer: Value, confidence: Option<f64>, port: &str| PathStep {
            node: name.clone(),
            backend: node.backend.clone(),
            model: node.model.clone(),
            answer,
            confidence,
            port: port.into(),
            duration_ms,
        };
        match result.and_then(|r| port_for(node, &r).map(|port| (r, port))) {
            Ok((r, port)) => {
                let port = if r.confidence < node.min_confidence && node.out.contains_key(LOW_CONFIDENCE) {
                    LOW_CONFIDENCE.to_string()
                } else {
                    port
                };
                self.pos = Pos::At(node.out[&port].clone());
                self.path.push(step(r.answer, Some(r.confidence), &port));
            }
            Err(e) => {
                self.pos = match node.out.get(ERROR) {
                    Some(target) => Pos::At(target.clone()),
                    None => Pos::Failed(name.clone(), e, false),
                };
                self.path.push(step(Value::Null, None, ERROR));
            }
        }
        self.path.last()
    }

    pub fn path(&self) -> &[PathStep] {
        &self.path
    }
}

/// Puerto de respuesta para `r`, o un error si la respuesta no encaja con el nodo.
fn port_for(node: &Node, r: &Reply) -> Result<String, String> {
    if !(0.0..=1.0).contains(&r.confidence) {
        return Err(format!("confianza fuera de [0, 1]: {}", r.confidence));
    }
    match node.ty {
        NodeType::Noul => {
            let p = r.answer.as_f64().filter(|p| (0.0..=1.0).contains(p)).ok_or("noul debe ser un número en [0, 1]")?;
            if !node.ranges.is_empty() {
                return pick_range(&node.ranges, p).ok_or_else(|| format!("probabilidad fuera de rango: {p}"));
            }
            Ok(if p >= node.threshold { "true" } else { "false" }.into())
        }
        NodeType::Rule => Err("rule no recibe respuestas".into()),
        NodeType::Choice => {
            let c = r.answer.as_str().ok_or("choice debe ser un texto")?;
            match &node.criteria {
                Some(Criteria::Options(m)) if m.contains_key(c) => Ok(c.into()),
                _ => Err(format!("opción desconocida: {c}")),
            }
        }
        NodeType::Score => {
            let s = r.answer.as_f64().ok_or("score debe ser un número")?;
            pick_range(&node.ranges, s).ok_or_else(|| format!("score fuera de escala: {s}"))
        }
    }
}

/// Puerto del rango que contiene `v`: semiabierto, salvo el último, que también cierra.
fn pick_range(ranges: &[(f64, f64, String)], v: f64) -> Option<String> {
    let last = ranges.len().saturating_sub(1);
    ranges
        .iter()
        .enumerate()
        .find(|(i, (a, b, _))| v >= *a && (v < *b || (*i == last && v <= *b)))
        .map(|(_, (_, _, p))| p.clone())
}

/// Sustituye `"$input<pointer>"` y `"$answer/<nodo>"` (valores exactos) por lo apuntado; `null` si no existe.
pub fn resolve_refs(data: &Value, input: &Value, path: &[PathStep]) -> Value {
    match data {
        Value::String(s) => {
            if let Some(node) = s.strip_prefix("$answer/") {
                path.iter().rev().find(|p| p.node == node).map_or(Value::Null, |p| p.answer.clone())
            } else if let Some(ptr) = s.strip_prefix("$input") {
                input.pointer(ptr).cloned().unwrap_or(Value::Null)
            } else {
                data.clone()
            }
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve_refs(x, input, path)).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), resolve_refs(x, input, path))).collect()),
        _ => data.clone(),
    }
}

fn rule_step(node: &str, answer: Value, port: &str) -> PathStep {
    PathStep {
        node: node.into(),
        backend: crate::RULE_BACKEND.into(),
        model: crate::RULE_BACKEND.into(),
        confidence: Some(1.0),
        answer,
        port: port.into(),
        duration_ms: 0,
    }
}

/// Evalúa una regla con `input` (el estado) y `answers` (nodo → respuesta ya obtenida).
fn eval_rule(when: &str, input: &Value, path: &[PathStep]) -> Result<bool, String> {
    let program = cel::Program::compile(when).map_err(|e| e.to_string())?;
    let answers: Map<String, Value> = path.iter().map(|s| (s.node.clone(), s.answer.clone())).collect();
    let mut ctx = cel::Context::default();
    ctx.add_variable("input", input.clone()).map_err(|e| e.to_string())?;
    ctx.add_variable("answers", Value::Object(answers)).map_err(|e| e.to_string())?;
    match program.execute(&ctx) {
        Ok(cel::Value::Bool(b)) => Ok(b),
        Ok(other) => Err(format!("la regla no devuelve un booleano: {other:?}")),
        Err(e) => Err(e.to_string()),
    }
}

/// Pregunta System One de un nodo: `{type, instructions, criteria?}`.
pub fn question(node: &Node) -> Value {
    let mut q = json!({ "type": node.ty.as_str(), "instructions": node.instructions });
    if let Some(c) = &node.criteria {
        q["criteria"] = serde_json::to_value(c).expect("criteria siempre serializa");
    }
    q
}

/// Cuerpo de `POST /v1/systemone` con una sola pregunta, llamada como el nodo.
pub fn request_body(model: &str, state: &Value, node: &str, question: &Value) -> Value {
    let mut questions = Map::new();
    questions.insert(node.to_string(), question.clone());
    json!({ "model": model, "state": state, "questions": questions })
}

/// Extrae la respuesta de `name` de una respuesta System One completa.
pub fn reply_from_response(name: &str, node: &Node, response: &Value) -> Result<Reply, String> {
    let ty = node.ty.as_str();
    let a = response
        .get("answers")
        .and_then(|a| a.get(name))
        .ok_or_else(|| format!("la respuesta no trae la pregunta {name}"))?;
    if let Some(t) = a.get("type").and_then(Value::as_str)
        && t != ty
    {
        return Err(format!("respuesta de tipo {t}, se esperaba {ty}"));
    }
    let answer = a.get(ty).cloned().ok_or_else(|| format!("falta el campo {ty}"))?;
    let confidence = match a.get("confidence").and_then(Value::as_f64) {
        Some(c) => c,
        None if node.ty == NodeType::Noul => answer.as_f64().map(binary_confidence).ok_or("noul debe ser un número")?,
        None => return Err("falta confidence".into()),
    };
    Ok(Reply { answer, confidence })
}

/// `1 - H(p) / ln 2`: la misma concentración que System One da en choice y score.
pub fn binary_confidence(p: f64) -> f64 {
    let h = |x: f64| if x <= 0.0 { 0.0 } else { -x * x.ln() };
    1.0 - (h(p) + h(1.0 - p)) / std::f64::consts::LN_2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use serde_json::json;

    const BACKENDS: [&str; 2] = ["typesafe", "ollama"];

    fn guard() -> Flow {
        parse("agent-guard", include_str!("../../../flows/agent-guard.yaml"), &BACKENDS, "ollama").unwrap()
    }

    fn ok(answer: Value, confidence: f64) -> Result<Reply, String> {
        Ok(Reply { answer, confidence })
    }

    /// Alimenta el flujo con `replies` en orden y devuelve el final y los puertos recorridos.
    fn drive(flow: &Flow, replies: Vec<Result<Reply, String>>) -> (String, Vec<String>) {
        let mut run = Run::new(flow, json!({}));
        for r in replies {
            assert!(matches!(run.next(), Next::Ask { .. }), "sobran respuestas");
            run.answer(r, 1);
        }
        let end = match run.next() {
            Next::Outcome { outcome, .. } => outcome.to_string(),
            Next::Failed { node, .. } => format!("failed:{node}"),
            Next::Ask { node, .. } => format!("ask:{node}"),
            Next::Ruled(step) => format!("ruled:{}", step.node),
        };
        (end, run.path().iter().map(|s| s.port.clone()).collect())
    }

    #[test]
    fn happy_path_follows_the_answers() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("code-edit"), 0.9)]);
        assert_eq!((end.as_str(), ports), ("allow", vec!["false".to_string(), "code-edit".to_string()]));
    }

    #[test]
    fn noul_at_the_threshold_is_true() {
        let (end, _) = drive(&guard(), vec![ok(json!(0.8), 0.9)]);
        assert_eq!(end, "deny");
    }

    #[test]
    fn low_confidence_takes_its_port_when_wired() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.3)]);
        assert_eq!((end.as_str(), ports[1].as_str()), ("ask-user", "low-confidence"));
    }

    #[test]
    fn low_confidence_is_ignored_when_not_wired() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.1), ok(json!("research"), 0.9)]);
        assert_eq!((end.as_str(), ports[0].as_str()), ("allow", "false"));
    }

    #[test]
    fn backend_error_takes_the_error_port_when_wired() {
        let (end, ports) = drive(&guard(), vec![Err("timeout".into())]);
        assert_eq!((end.as_str(), ports), ("abstain", vec!["error".to_string()]));
    }

    #[test]
    fn backend_error_without_error_port_fails() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), Err("500".into())]);
        assert_eq!(end, "failed:kind");
        assert_eq!(ports.last().map(String::as_str), Some("error"));
    }

    #[test]
    fn score_ranges_are_half_open() {
        let path = |s: f64| drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.9), ok(json!(s), 0.9)]).0;
        assert_eq!(path(1.49), "allow");
        assert_eq!(path(1.5), "ask-user");
    }

    #[test]
    fn score_on_the_top_edge_takes_the_last_range() {
        let (end, ports) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("shell"), 0.9), ok(json!(3.0), 0.9)]);
        assert_eq!((end.as_str(), ports[2].as_str()), ("ask-user", "1.5..3"));
    }

    #[test]
    fn choice_outside_the_criteria_is_an_error() {
        let (end, _) = drive(&guard(), vec![ok(json!(0.1), 0.9), ok(json!("nope"), 0.9)]);
        assert_eq!(end, "failed:kind");
    }

    #[test]
    fn wrong_answer_type_is_an_error() {
        let (end, ports) = drive(&guard(), vec![ok(json!("yes"), 0.9)]);
        assert_eq!((end.as_str(), ports[0].as_str()), ("abstain", "error"));
    }

    #[test]
    fn answer_after_the_end_is_ignored() {
        let flow = guard();
        let mut run = Run::new(&flow, json!({}));
        run.answer(ok(json!(0.9), 0.9), 1);
        assert!(run.answer(ok(json!(0.9), 0.9), 1).is_none());
        assert_eq!(run.path().len(), 1);
    }

    #[test]
    fn path_records_backend_model_and_duration() {
        let flow = guard();
        let mut run = Run::new(&flow, json!({}));
        let step = run.answer(ok(json!(0.1), 0.7), 42).unwrap().clone();
        assert_eq!(
            step,
            PathStep {
                node: "destructive".into(),
                backend: "ollama".into(),
                model: "nimble".into(),
                answer: json!(0.1),
                confidence: Some(0.7),
                port: "false".into(),
                duration_ms: 42,
            }
        );
    }

    #[test]
    fn question_carries_type_instructions_and_criteria() {
        let flow = guard();
        let q = question(&flow.nodes["risk"]);
        assert_eq!(q["type"], "score");
        assert_eq!(q["criteria"], json!(["ninguno", "bajo", "medio", "alto"]));
        assert!(question(&flow.nodes["destructive"]).get("criteria").is_none());
    }

    #[test]
    fn request_body_has_one_named_question() {
        let body = request_body("nimble", &json!("rm -rf /"), "destructive", &json!({"type": "noul"}));
        assert_eq!(
            body,
            json!({"model": "nimble", "state": "rm -rf /", "questions": {"destructive": {"type": "noul"}}})
        );
    }

    #[test]
    fn reply_reads_choice_and_confidence() {
        let flow = guard();
        let resp = json!({"answers": {"kind": {"type": "choice", "choice": "shell", "confidence": 0.9}}});
        assert_eq!(
            reply_from_response("kind", &flow.nodes["kind"], &resp),
            Ok(Reply { answer: json!("shell"), confidence: 0.9 })
        );
    }

    #[test]
    fn reply_without_the_question_is_an_error() {
        let flow = guard();
        assert!(reply_from_response("kind", &flow.nodes["kind"], &json!({"answers": {}})).is_err());
    }

    #[test]
    fn reply_with_another_type_is_an_error() {
        let flow = guard();
        let resp = json!({"answers": {"kind": {"type": "score", "score": 1.0, "confidence": 0.9}}});
        assert!(reply_from_response("kind", &flow.nodes["kind"], &resp).is_err());
    }

    #[test]
    fn noul_without_confidence_gets_it_computed() {
        let flow = guard();
        let resp = json!({"answers": {"destructive": {"type": "noul", "noul": 1.0}}});
        let r = reply_from_response("destructive", &flow.nodes["destructive"], &resp).unwrap();
        assert!((r.confidence - 1.0).abs() < 1e-9);
        assert!(binary_confidence(0.5).abs() < 1e-9);
    }

    #[test]
    fn example_flows_are_valid() {
        guard();
        parse("model-route", include_str!("../../../flows/model-route.yaml"), &BACKENDS, "ollama").unwrap();
    }

    const RULES: &str = r#"
defaults: { backend: ollama, model: nimble }
start: user
nodes:
  user: { type: rule, when: "has(input.from_user) && input.from_user", out: { "true": yes, "false": ask } }
  ask:
    type: noul
    instructions: "¿Sí?"
    out: { "true": yes, "false": check }
  check: { type: rule, when: "answers.ask < 0.1", out: { "true": no, "false": yes, error: no } }
outputs:
  yes: { outcome: yes }
  no: { outcome: no }
"#;

    fn rules() -> Flow {
        parse("rules", RULES, &BACKENDS, "ollama").unwrap()
    }

    #[test]
    fn rule_true_skips_the_backend() {
        let flow = rules();
        let mut run = Run::new(&flow, json!({"from_user": true}));
        let Next::Ruled(step) = run.next() else { panic!("se esperaba una regla") };
        assert_eq!((step.node.as_str(), step.port.as_str(), step.backend.as_str()), ("user", "true", "-"));
        assert_eq!(step.answer, json!(true));
        assert!(matches!(run.next(), Next::Outcome { outcome: "yes", .. }));
    }

    #[test]
    fn rule_false_then_ask_then_rule_on_answers() {
        let flow = rules();
        let mut run = Run::new(&flow, json!({}));
        assert!(matches!(run.next(), Next::Ruled(_)));
        assert!(matches!(run.next(), Next::Ask { node: "ask", .. }));
        run.answer(ok(json!(0.05), 0.9), 1);
        let Next::Ruled(step) = run.next() else { panic!("se esperaba la segunda regla") };
        assert_eq!((step.node.as_str(), step.port.as_str()), ("check", "true"));
        assert!(matches!(run.next(), Next::Outcome { outcome: "no", .. }));
    }

    #[test]
    fn rule_error_takes_its_error_port() {
        let flow = parse("rules", &RULES.replace("answers.ask < 0.1", "answers.ask"), &BACKENDS, "ollama").unwrap();
        let mut run = Run::new(&flow, json!({}));
        run.next();
        run.next();
        run.answer(ok(json!(0.05), 0.9), 1);
        let Next::Ruled(step) = run.next() else { panic!() };
        assert_eq!(step.port, "error");
    }

    #[test]
    fn rule_error_without_error_port_fails() {
        let flow = rules();
        let mut run = Run::new(&flow, json!({"from_user": "sí"}));
        let Next::Ruled(step) = run.next() else { panic!() };
        assert_eq!(step.port, "error");
        assert!(matches!(run.next(), Next::Failed { .. }));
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
  unsure: { outcome: ok, data: { wake: true, why: "$input/reason", missing: "$input/nope" } }
  wake: { outcome: ok }
"#;

    fn outcome_for(p: f64, input: Value) -> (String, Option<Value>) {
        let flow = parse("ranges", RANGES, &BACKENDS, "ollama").unwrap();
        let mut run = Run::new(&flow, input);
        run.next();
        run.answer(ok(json!(p), 0.9), 1);
        match run.next() {
            Next::Outcome { outcome, data } => (outcome.to_string(), data),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn noul_ranges_route_by_probability() {
        assert_eq!(outcome_for(0.1, json!({})).1, Some(json!({"wake": false, "probability": 0.1})));
        assert_eq!(
            outcome_for(0.2, json!({"reason": "r"})).1,
            Some(json!({"wake": true, "why": "r", "missing": null}))
        );
        assert_eq!(outcome_for(1.0, json!({})).1, None);
    }

    #[test]
    fn references_resolve_at_any_depth() {
        let path = vec![PathStep {
            node: "n".into(),
            backend: "b".into(),
            model: "m".into(),
            answer: json!("x"),
            confidence: Some(1.0),
            port: "p".into(),
            duration_ms: 0,
        }];
        let data = json!({"a": ["$answer/n", {"b": "$input/k/0"}], "c": "literal"});
        assert_eq!(resolve_refs(&data, &json!({"k": [7]}), &path), json!({"a": ["x", {"b": 7}], "c": "literal"}));
    }

    #[test]
    fn agent_wakeup_flow_is_valid_and_rules_short_circuit() {
        let flow =
            parse("agent-wakeup", include_str!("../../../flows/agent-wakeup.yaml"), &BACKENDS, "ollama").unwrap();
        let mut run = Run::new(&flow, json!({"waiting_for": "x", "from_user": true, "skipped": 0}));
        assert!(matches!(run.next(), Next::Ruled(_)));
        match run.next() {
            Next::Outcome { data, .. } => assert_eq!(data, Some(json!({"wake": true, "reason": "user-message"}))),
            other => panic!("{other:?}"),
        }
    }
}
