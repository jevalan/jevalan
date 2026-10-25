# Jev Decision Hub — Plan de implementación

> **Estado real (2026-10-10):** las 9 tareas están hechas y verificadas con la suite del workspace. Las casillas de
> este documento **nunca se marcaron** durante la ejecución (0 de 29), así que no las uses como estado: la evidencia
> está en el código — `src/crates/jevalan-hub/` y `src/crates/jevalan-daemon/src/hub/` — y en sus tests.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `POST /v1/hub` implementa la envoltura `jev-hub/0.1`: enruta por capacidad (`tool.risk` → Toolgate por `exec`, `agent.wakeup` → flujo nativo), valida entradas y decisiones con JSON Schema, nunca convierte `abstain`/`error` en decisión, y la TUI muestra capacidades y proveedores en vivo.

**Architecture:** Un crate puro nuevo, `jevalan-hub` (envoltura, registro de capacidades, clasificación de respuestas, validación con JSON Schema y CEL). `jevalan-flow` gana el nodo `rule` (CEL), `noul` con rangos y referencias `$input`/`$answer`. El daemon carga `config/capabilities/` como carga `config/flows/`, invoca proveedores `flow`/`exec`/`http` y emite eventos nuevos; la TUI los pinta.

**Tech Stack:** Rust 1.89 (edition 2024), crates existentes + `cel` 0.15, `jsonschema` 0.58 (sin default features).

**Spec:** `docs/superpowers/specs/2026-10-08-decision-hub-design.md` — léela antes de cualquier tarea. Contrato de referencia: `E:/workspace/personal/jev/jev-awesome/docs/hub-contract.md`.

## Reparto por modelo

| Tarea | Modelo |
|---|---|
| 1–4 | **Haiku 4.5** (lógica pura; código y tests en el plan) |
| 5–9 | **Sonnet 5.5** (daemon, procesos, TUI, demo; el plan da interfaces, comportamiento y tests) |

Sin revisión entre tareas; una revisión del branch al final.

## Antes de empezar

- Worktree `E:/workspace/personal/jevalan-rust-tui`, rama `rust-tui`, árbol limpio.
- **Disco:** `df -h /e`; si hay menos de 3 GB libres, para y avisa. No borres nada.
- **Windows:** en Git Bash, cargo con el PATH recortado **solo para ese comando**:
  `PATH="$(dirname "$(command -v cargo)"):/c/Windows/System32:/c/Windows" cargo test`. Nunca lo exportes.
- Si el usuario tiene la demo abierta (`jevalan.exe`) y bloquea el enlazado del binario, **no la mates**: usa `cargo test --workspace --exclude jevalan` y dilo en el informe.
- Prefiere las herramientas Write/Edit a los heredocs.

## Global Constraints

- `rust-version = "1.89"`, `edition = "2024"`. No subas versiones.
- Dependencias nuevas permitidas: `cel = "0.15"` y `jsonschema = { version = "0.58", default-features = false }`. **Prohibido** `cel-interpreter` (entra en pánico con expresiones mal formadas). Ninguna otra.
- `rustfmt.toml`: `max_width = 120`, `use_small_heuristics = "Max"`.
- Cada tarea termina con `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test` en verde.
- `jevalan-flow` y `jevalan-hub` son puros: sin `tokio`, `reqwest`, `axum`, `ratatui`, ni `Instant::now()`.
- Nunca se emiten en eventos ni logs: `state`, `input`, `decision`, `instructions`, `command`, `env`, `url`, claves.
- Identificadores en inglés; comentarios escasos en español de registro fino. Commits en español fino y ceremonioso, terminados con `Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>` o `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- `src/sdk-ts/` queda fuera del alcance.

## Review Focus

1. **Un especialista `exec` que no termina o escupe megas** → se mata al agotar el plazo y se corta en 1 MiB; el daemon sigue respondiendo. Test: Tarea 5, `exec_deadline_kills_the_process`, `exec_stdout_is_capped`.
2. **El consumidor recibe `abstain` o `error`** → nunca hay campo `decision` en la respuesta. Test: Tarea 5, `abstain_and_error_never_carry_a_decision`.
3. **Un YAML de capacidad con una expresión CEL rota o un `$file` con `..`** → capacidad inválida, el daemon no se cae. Test: Tarea 4, `broken_cel_is_invalid_not_a_panic`, `file_ref_cannot_escape`.
4. **`exec` desactivado por defecto** → `provider_disabled` hasta `hub.allow_exec: true`. Test: Tarea 5, `exec_is_disabled_by_default`.
5. **El proceso `exec` no ve el entorno del daemon** (ni `TYPESAFE_API_KEY` si no está en `env`, ni `JEVALAN_TOKEN`). Test: Tarea 5, `exec_env_is_not_inherited`.

---

## Task 1: Nodo `rule` con CEL — Haiku 4.5

**Files:**
- Modify: `src/crates/jevalan-flow/Cargo.toml`, `src/model.rs`, `src/validate.rs`, `src/run.rs`, `src/lib.rs`
- Modify (llamadores): `src/crates/jevalan-daemon/src/decide.rs`, `src/crates/jevalan-tui/src/fake.rs`

**Interfaces:**
- Produces: `NodeType::Rule`; `NodeDef.when: Option<String>`; `Node.when: Option<String>`; `FlowError::BadExpression { node, reason }`; `Run::new(flow: &Flow, input: serde_json::Value)`; `Run::next(&mut self) -> Next<'f>`; `Next::Ruled(PathStep)`; `pub const RULE_BACKEND: &str = "-"`.

- [ ] **Step 1: Dependencia.** En `src/crates/jevalan-flow/Cargo.toml`, bajo `[dependencies]`, añade `cel = "0.15"`.

- [ ] **Step 2: Modelo.** En `src/model.rs`:
  - Añade `Rule` a `NodeType` y `Self::Rule => "rule"` en `as_str`.
  - En `NodeDef`, cambia `pub instructions: String,` por:
    ```rust
    #[serde(default)]
    pub instructions: String,
    /// Solo `rule`: expresión CEL que devuelve un booleano.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    ```

- [ ] **Step 3: Tests de validación primero.** Añade al módulo de tests de `src/validate.rs`:
  ```rust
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
  ```
  Nota: `ok`/`err` usan `parse("agent-guard", …, &BACKENDS, "ollama")`, ya definidos en ese módulo. `ask` sigue siendo alcanzable por `false` en todos los casos salvo `rule_must_wire_true_and_false`, donde debe saltar `MissingPort` antes de comprobar alcanzabilidad (la validación de nodos va antes que `check_graph`).

- [ ] **Step 4: Ejecuta** `cargo test -p jevalan-flow` → FAIL (no compila).

- [ ] **Step 5: Implementa la validación** en `src/validate.rs`:
  - En `Node`, tras `instructions`, añade:
    ```rust
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    ```
  - En `FlowError`, añade la variante `BadExpression { node: String, reason: String },` y en `Display`: `Self::BadExpression { node, reason } => write!(f, "{node}: expresión CEL inválida: {reason}"),`.
  - En `fn node(...)`, **al principio** (después de declarar `bad`), añade la rama de `rule`:
    ```rust
    if d.when.is_some() && d.ty != NodeType::Rule {
        return Err(bad("when solo vale para rule"));
    }
    if d.ty == NodeType::Rule {
        let when = d.when.clone().ok_or_else(|| bad("rule necesita when"))?;
        if let Err(e) = cel::Program::compile(&when) {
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
    ```
  - Extrae a una función el bloque existente que recorre `d.out` y comprueba `MissingPort`, para reutilizarlo; `allow_low_confidence` es `false` para `rule` y `true` para el resto:
    ```rust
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
    ```
    y sustituye el bloque original por `check_ports(name, d, def, &answer_ports, true)?;`.
  - En el `match (d.ty, &d.criteria)` añade el brazo inalcanzable `(NodeType::Rule, _) => unreachable!("rule se valida antes"),`.
  - En el `Ok(Node { … })` final añade `when: None,`.
  - En `src/lib.rs` añade `pub const RULE_BACKEND: &str = "-";` con el comentario `/// Backend y modelo simbólicos de un nodo rule: no consulta a nadie.`.

- [ ] **Step 6: Ejecuta** `cargo test -p jevalan-flow` → los tests de validación pasan (los de `run.rs` aún compilan contra la API vieja).

- [ ] **Step 7: Tests de ejecución.** En el módulo de tests de `src/run.rs`, cambia **todas** las llamadas `Run::new(&flow)` / `Run::new(flow)` por `Run::new(&flow, json!({}))` (o `Run::new(flow, json!({}))`), y añade:
  ```rust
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
  ```
  (`"sí" && …` hace que la expresión no devuelva booleano: error de evaluación.)

- [ ] **Step 8: Implementa** en `src/run.rs`:
  - `Run` gana el campo `input: Value`; `pub fn new(flow: &'f Flow, input: Value) -> Self`.
  - `Next` gana `Ruled(PathStep)`.
  - `next` pasa a `pub fn next(&mut self) -> Next<'f>`. Si la posición actual es un nodo `rule`, se evalúa, se registra el paso, se avanza y se devuelve `Next::Ruled(step)`:
    ```rust
    pub fn next(&mut self) -> Next<'f> {
        let flow = self.flow;
        if let Pos::At(name) = &self.pos
            && let Some((k, n)) = flow.nodes.get_key_value(name.as_str())
            && n.ty == NodeType::Rule
        {
            let when = n.when.as_deref().unwrap_or("false");
            let (answer, port) = match eval_rule(when, &self.input, &self.path) {
                Ok(b) => (Value::Bool(b), if b { "true" } else { "false" }.to_string()),
                Err(e) => match n.out.get(ERROR) {
                    Some(_) => (Value::Null, ERROR.to_string()),
                    None => {
                        self.pos = Pos::Failed(k.clone(), e);
                        let step = rule_step(k, Value::Null, ERROR);
                        self.path.push(step.clone());
                        return Next::Ruled(step);
                    }
                },
            };
            self.pos = Pos::At(n.out[&port].clone());
            let step = rule_step(k, answer, &port);
            self.path.push(step.clone());
            return Next::Ruled(step);
        }
        match &self.pos {
            Pos::Failed(node, error) => Next::Failed { node: node.clone(), error: error.clone() },
            Pos::At(name) => match flow.nodes.get_key_value(name.as_str()) {
                Some((k, n)) => Next::Ask { node: k, backend: &n.backend, model: &n.model, question: question(n) },
                None => {
                    let o = &flow.outputs[name.as_str()];
                    Next::Outcome { outcome: &o.outcome, data: o.data.as_ref() }
                }
            },
        }
    }
    ```
  - Funciones auxiliares (fuera del `impl`):
    ```rust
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
    ```
  - `answer()` no cambia; con un nodo `rule` en la posición actual devuelve `None` (no hay pregunta pendiente): añade al principio de `answer`, tras obtener `node`, `if node.ty == NodeType::Rule { return None; }`.
  - En `port_for`, añade el brazo `NodeType::Rule => Err("rule no recibe respuestas".into()),`.
  - En `question`, nada (nunca se llama para `rule`).

- [ ] **Step 9: Llamadores.**
  - `src/crates/jevalan-daemon/src/decide.rs`: `Run::new(flow)` → `Run::new(flow, input.clone())`, y añade el brazo antes de `Next::Outcome`:
    ```rust
    Next::Ruled(step) => {
        tracer.emit(EventKind::NodeStart {
            flow: name.into(),
            node: step.node.clone(),
            node_type: "rule".into(),
            backend: step.backend.clone(),
            model: step.model.clone(),
        });
        tracer.emit(EventKind::NodeEnd {
            flow: name.into(),
            node: step.node,
            answer: step.answer,
            confidence: step.confidence.unwrap_or(1.0),
            port: step.port,
        });
    }
    ```
  - `src/crates/jevalan-tui/src/fake.rs` (función `decide`): `Run::new(flow)` → `Run::new(flow, serde_json::Value::Null)`, y el brazo:
    ```rust
    Next::Ruled(step) => {
        t += 1;
        let start = EventKind::NodeStart {
            flow: name.into(),
            node: step.node.clone(),
            node_type: "rule".into(),
            backend: step.backend.clone(),
            model: step.model.clone(),
        };
        out.push(t, start);
        let end = EventKind::NodeEnd {
            flow: name.into(),
            node: step.node,
            answer: step.answer,
            confidence: step.confidence.unwrap_or(1.0),
            port: step.port,
        };
        out.push(t, end);
    }
    ```
  - Si otros `match` sobre `NodeType` dejan de ser exhaustivos (por ejemplo `random_reply` en `fake.rs` o la pantalla de flujo), añade `NodeType::Rule` donde corresponda: en `random_reply` es inalcanzable (`unreachable!("las reglas no piden respuesta")`); en el dibujo, trátalo como cualquier otro tipo (su `as_str` es `"rule"`).

- [ ] **Step 10:** `cargo fmt`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (workspace) en verde. Commit:
  ```bash
  git add crates Cargo.lock
  git commit -m "Dotar a los flujos de reglas deterministas escritas en CEL

  Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
  ```

---

## Task 2: `noul` con rangos, referencias en salidas y flujo `agent-wakeup` — Haiku 4.5

**Files:**
- Modify: `src/crates/jevalan-flow/src/validate.rs`, `src/run.rs`, `src/lib.rs`
- Modify (llamadores): `src/crates/jevalan-daemon/src/decide.rs`, `src/crates/jevalan-tui/src/fake.rs` (si usan `data`)
- Create: `config/flows/agent-wakeup.yaml`

**Interfaces:**
- Produces: `Next::Outcome { outcome: &'f str, data: Option<Value> }` (ahora **propio**, con referencias resueltas); `pub fn resolve_refs(data: &Value, input: &Value, path: &[PathStep]) -> Value`; `FlowError::BadReference { node: String, reference: String }`.

- [ ] **Step 1: Tests de validación** (módulo de tests de `validate.rs`):
  ```rust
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
      let f = parse("ranges", RANGES, &BACKENDS, "ollama").unwrap();
      assert_eq!(f.nodes["worth"].ranges.len(), 3);
  }

  #[test]
  fn noul_ranges_must_cover_zero_one() {
      let y = RANGES.replace(r#""0.5..1": wake"#, r#""0.5..0.9": wake"#);
      assert!(matches!(parse("ranges", &y, &BACKENDS, "ollama").unwrap_err(), FlowError::BadRanges { .. }));
  }

  #[test]
  fn noul_ranges_and_threshold_do_not_mix() {
      let y = RANGES.replace(r#"instructions: "¿Vale la pena?""#, "instructions: \"x\"\n      threshold: 0.3");
      assert!(matches!(parse("ranges", &y, &BACKENDS, "ollama").unwrap_err(), FlowError::BadCriteria { .. }));
  }

  #[test]
  fn answer_reference_must_name_a_node() {
      let y = RANGES.replace("$answer/worth", "$answer/nobody");
      assert!(matches!(parse("ranges", &y, &BACKENDS, "ollama").unwrap_err(), FlowError::BadReference { .. }));
  }
  ```

- [ ] **Step 2:** `cargo test -p jevalan-flow` → FAIL.

- [ ] **Step 3: Implementa la validación.**
  - Generaliza `score_ranges(name, out, levels)` a `ranges(name, out, top: f64)` (mismo cuerpo, con `let top = top;` en vez de `(levels - 1) as f64`, y el mensaje `deben cubrir 0..{top}`). La llamada de `score` pasa `(l.len() - 1) as f64`.
  - En el brazo `noul` del `match`: si alguna clave de `d.out` (distinta de `error`/`low-confidence`) contiene `".."`, es modo rangos:
    ```rust
    (NodeType::Noul, None) if d.out.keys().any(|p| p.contains("..")) => {
        if d.threshold.is_some() {
            return Err(bad("un noul con rangos no admite threshold"));
        }
        ranges = ranges_for(name, &d.out, 1.0)?;
        ranges.iter().map(|(_, _, p)| p.clone()).collect()
    }
    ```
    colocado **antes** del brazo `(NodeType::Noul, None) => vec!["true".into(), "false".into()]`.
  - Añade `FlowError::BadReference { node: String, reference: String }` con `Display`: `"{node}: referencia desconocida {reference:?}"` (para salidas, `node` es el nombre de la salida).
  - Tras construir `nodes` en `validate`, recorre las salidas y comprueba sus referencias:
    ```rust
    for (out_name, o) in &def.outputs {
        if let Some(data) = &o.data {
            check_refs(out_name, data, &nodes)?;
        }
    }
    ```
    ```rust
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
    ```

- [ ] **Step 4: Tests de ejecución** (módulo de tests de `run.rs`):
  ```rust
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
      assert_eq!(outcome_for(0.2, json!({"reason": "r"})).1, Some(json!({"wake": true, "why": "r", "missing": null})));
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
  ```

- [ ] **Step 5: Implementa** en `src/run.rs`:
  - En `port_for`, rama `Noul`: si `node.ranges` no está vacío, usa la misma búsqueda de rango que `Score` sobre `p` (valor en `[0, 1]`); si está vacío, el `threshold` de siempre. Extrae la búsqueda a `fn pick_range(ranges: &[(f64, f64, String)], v: f64) -> Option<String>` y úsala en ambas ramas.
  - `Next::Outcome { outcome: &'f str, data: Option<Value> }` y en `next`:
    `Next::Outcome { outcome: &o.outcome, data: o.data.as_ref().map(|d| resolve_refs(d, &self.input, &self.path)) }`.
  - ```rust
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
    ```
    (`"$input"` a secas apunta a todo el input: `pointer("")` devuelve la raíz.)
  - Exporta `resolve_refs` en `src/lib.rs`.
  - Llamadores: en `decide.rs`, `if let Some(data) = data { reply["data"] = data; }` (ya no hace falta `.clone()`). Ajusta `fake.rs` si usa `data`.

- [ ] **Step 6: Flujo** `config/flows/agent-wakeup.yaml`, exactamente el de la sección 6.1 de la spec (cópialo de allí). Test en `run.rs`:
  ```rust
  #[test]
  fn agent_wakeup_flow_is_valid_and_rules_short_circuit() {
      let flow = parse("agent-wakeup", include_str!("../../../config/flows/agent-wakeup.yaml"), &BACKENDS, "ollama").unwrap();
      let mut run = Run::new(&flow, json!({"waiting_for": "x", "from_user": true, "skipped": 0}));
      assert!(matches!(run.next(), Next::Ruled(_)));
      match run.next() {
          Next::Outcome { data, .. } => assert_eq!(data, Some(json!({"wake": true, "reason": "user-message"}))),
          other => panic!("{other:?}"),
      }
  }
  ```

- [ ] **Step 7:** fmt, clippy, tests del workspace en verde. Commit:
  ```bash
  git add crates flows Cargo.lock
  git commit -m "Conceder al noul varios umbrales y a las salidas memoria de lo acontecido

  Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
  ```

---

## Task 3: Eventos del hub — Haiku 4.5

**Files:**
- Modify: `src/crates/jevalan-events/src/v2.rs`
- Create: `config/schema/fixtures/v2/{hub_request,hub_response,capability_loaded,capability_invalid,capability_removed}.json`
- Modify (exhaustividad): los `match` sobre `EventKind` en `src/crates/jevalan-tui` que dejen de compilar.

**Interfaces:**
- Produces: `EventKind::HubRequest { capability, capability_version, provider, client }`, `EventKind::HubResponse { capability, provider, status, code: Option<String>, elapsed_ms: u64 }`, `EventKind::CapabilityLoaded { capability, version, provider, provider_type }`, `EventKind::CapabilityInvalid { capability, reason }`, `EventKind::CapabilityRemoved { capability }` (todos los campos `String` salvo los indicados).

- [ ] **Step 1: Fixtures** (una línea cada uno):
  - `hub_request.json`: `{"v":2,"id":"h1-1","ts":"2026-10-08T12:00:00Z","trace_id":"h1","seq":1,"source":"daemon","type":"HUB_REQUEST","payload":{"capability":"agent.wakeup","capability_version":"1","provider":"jevalan-flow","client":"crush"}}`
  - `hub_response.json`: `{"v":2,"id":"h1-9","ts":"2026-10-08T12:00:00Z","trace_id":"h1","seq":9,"source":"daemon","type":"HUB_RESPONSE","payload":{"capability":"tool.risk","provider":"toolgate","status":"error","code":"deadline_exceeded","elapsed_ms":5001}}`
  - `capability_loaded.json`: `{"v":2,"id":"capability:tool.risk:1-1","ts":"2026-10-08T12:00:00Z","trace_id":"capability:tool.risk:1","seq":1,"source":"daemon","type":"CAPABILITY_LOADED","payload":{"capability":"tool.risk","version":"1","provider":"toolgate","provider_type":"exec"}}`
  - `capability_invalid.json`: `{"v":2,"id":"capability:x.y:invalid:1-1","ts":"2026-10-08T12:00:00Z","trace_id":"capability:x.y:invalid:1","seq":1,"source":"daemon","type":"CAPABILITY_INVALID","payload":{"capability":"x.y","reason":"falta version"}}`
  - `capability_removed.json`: `{"v":2,"id":"capability:x.y:removed:1-1","ts":"2026-10-08T12:00:00Z","trace_id":"capability:x.y:removed:1","seq":1,"source":"daemon","type":"CAPABILITY_REMOVED","payload":{"capability":"x.y"}}`

- [ ] **Step 2:** Añade los cinco nombres a la lista `FIXTURES` de los tests de `v2.rs` (ajusta el tamaño del array). `cargo test -p jevalan-events` → FAIL.

- [ ] **Step 3: Variantes** en `EventKind` (antes de `Error`):
  ```rust
  HubRequest {
      capability: String,
      capability_version: String,
      provider: String,
      client: String,
  },
  HubResponse {
      capability: String,
      provider: String,
      /// `ok`, `abstain` o `error`.
      status: String,
      #[serde(default, skip_serializing_if = "Option::is_none")]
      code: Option<String>,
      elapsed_ms: u64,
  },
  CapabilityLoaded {
      capability: String,
      version: String,
      provider: String,
      /// `flow`, `exec` o `http`.
      provider_type: String,
  },
  CapabilityInvalid {
      capability: String,
      reason: String,
  },
  CapabilityRemoved {
      capability: String,
  },
  ```
  y en `name()`: `"HUB_REQUEST"`, `"HUB_RESPONSE"`, `"CAPABILITY_LOADED"`, `"CAPABILITY_INVALID"`, `"CAPABILITY_REMOVED"`.

- [ ] **Step 4: Exhaustividad.** `cargo build --workspace` y en cada `match` que falle de la TUI añade las variantes nuevas al brazo que no hace nada; en `screens/trace.rs` (`detail`), textos: `HubRequest` → `"{capability} v{capability_version} → {provider}"`, `HubResponse` → `"{status}{code} · {elapsed_ms} ms"` (con ` code` si lo hay), `CapabilityLoaded` → `"{capability} v{version} ({provider_type}: {provider})"`, `CapabilityInvalid` → `"{capability}: {reason}"`, `CapabilityRemoved` → `"{capability}"`. No cambies comportamiento: la Tarea 8 las usará de verdad.

- [ ] **Step 5:** fmt, clippy, tests en verde. Commit:
  ```bash
  git add crates schema
  git commit -m "Incorporar al contrato los eventos del hub y de sus capacidades

  Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
  ```

---

## Task 4: Crate puro `jevalan-hub` — Haiku 4.5

**Files:**
- Create: `src/crates/jevalan-hub/Cargo.toml`, `src/lib.rs`, `src/envelope.rs`, `src/capability.rs`, `src/classify.rs`
- Create: `config/capabilities/agent.wakeup.yaml`, `config/capabilities/tool.risk.yaml`, `config/capabilities/schemas/*.json`

**Interfaces (las usan las Tareas 5–8):**
- `PROTOCOL: &str = "jev-hub/0.1"`.
- `envelope::{HubRequest, Constraints, parse_request(body: &[u8]) -> Result<HubRequest, String>, effective_deadline(requested: Option<u64>, default: u64) -> u64}`.
- `classify::{Status, ErrorCode, classify(response: Value, abstain_when: Option<&str>, error_when: Option<&str>) -> Status, from_flow(outcome: &str, data: Option<Value>) -> Status, response_body(req: &HubRequest, status: &Status, provider_id: &str, provider_version: &str, trace: Value) -> Value}`.
- `capability::{Capability, Provider, CapError, parse_capability(name: &str, yaml: &str, base_dir: &Path, flow_exists: &dyn Fn(&str) -> bool) -> Result<Capability, CapError>, valid_capability_name(&str) -> bool}`; `Capability::check_input(&self, &Value) -> Result<(), String>`, `Capability::check_decision(&self, &Value) -> Result<(), String>`, `Capability::summary(&self) -> Value` (para `/v1/hub/capabilities`, sin `command`/`env`/`url`).

- [ ] **Step 1: `Cargo.toml`**
  ```toml
  [package]
  name = "jevalan-hub"
  version = "0.1.0"
  edition.workspace = true
  rust-version.workspace = true

  [dependencies]
  serde.workspace = true
  serde_json.workspace = true
  serde_yaml = "0.9"
  cel = "0.15"
  jsonschema = { version = "0.58", default-features = false }
  ```

- [ ] **Step 2: `src/lib.rs`**
  ```rust
  //! Hub de decisiones `jev-hub/0.1`: envoltura, registro de capacidades y clasificación. Lógica pura.

  pub mod capability;
  pub mod classify;
  pub mod envelope;

  pub const PROTOCOL: &str = "jev-hub/0.1";
  ```

- [ ] **Step 3: `src/envelope.rs`** (con tests al final):
  ```rust
  use crate::PROTOCOL;
  use serde::Deserialize;
  use serde_json::Value;

  #[derive(Debug, Clone, PartialEq, Deserialize)]
  pub struct HubRequest {
      pub protocol_version: String,
      pub request_id: String,
      pub capability: String,
      pub capability_version: String,
      pub input: Value,
      #[serde(default)]
      pub constraints: Constraints,
  }

  #[derive(Debug, Clone, Default, PartialEq, Deserialize)]
  pub struct Constraints {
      pub deadline_ms: Option<u64>,
      pub max_cost_usd: Option<f64>,
  }

  /// Envoltura legible y en la versión del protocolo; si no, el motivo (será un 400).
  pub fn parse_request(body: &[u8]) -> Result<HubRequest, String> {
      let req: HubRequest = serde_json::from_slice(body).map_err(|e| format!("envoltura inválida: {e}"))?;
      if req.protocol_version != PROTOCOL {
          return Err(format!("protocol_version debe ser {PROTOCOL}"));
      }
      if req.request_id.is_empty() || req.request_id.chars().count() > 128 {
          return Err("request_id debe tener entre 1 y 128 caracteres".into());
      }
      Ok(req)
  }

  /// El plazo pedido nunca amplía el de la capacidad.
  pub fn effective_deadline(requested: Option<u64>, default: u64) -> u64 {
      requested.map_or(default, |r| r.min(default))
  }

  #[cfg(test)]
  mod tests {
      use super::*;

      const OK: &str = r#"{"protocol_version":"jev-hub/0.1","request_id":"r1","capability":"a.b","capability_version":"1","input":{}}"#;

      #[test]
      fn parses_a_minimal_request() {
          let r = parse_request(OK.as_bytes()).unwrap();
          assert_eq!((r.capability.as_str(), r.constraints.deadline_ms), ("a.b", None));
      }

      #[test]
      fn rejects_other_protocols_and_bad_ids() {
          assert!(parse_request(OK.replace("0.1", "9.9").as_bytes()).is_err());
          assert!(parse_request(OK.replace("\"r1\"", "\"\"").as_bytes()).is_err());
          assert!(parse_request(OK.replace("r1", &"x".repeat(129)).as_bytes()).is_err());
          assert!(parse_request(b"not json").is_err());
      }

      #[test]
      fn deadline_never_grows() {
          assert_eq!(effective_deadline(Some(800), 3000), 800);
          assert_eq!(effective_deadline(Some(9000), 3000), 3000);
          assert_eq!(effective_deadline(None, 3000), 3000);
      }
  }
  ```

- [ ] **Step 4: `src/classify.rs`**
  ```rust
  use crate::PROTOCOL;
  use crate::envelope::HubRequest;
  use serde_json::{Value, json};

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum ErrorCode {
      UnknownCapability,
      VersionMismatch,
      InvalidInput,
      DeadlineExceeded,
      ProviderFailed,
      ProviderDisabled,
      InvalidDecision,
  }

  impl ErrorCode {
      pub fn as_str(self) -> &'static str {
          match self {
              Self::UnknownCapability => "unknown_capability",
              Self::VersionMismatch => "version_mismatch",
              Self::InvalidInput => "invalid_input",
              Self::DeadlineExceeded => "deadline_exceeded",
              Self::ProviderFailed => "provider_failed",
              Self::ProviderDisabled => "provider_disabled",
              Self::InvalidDecision => "invalid_decision",
          }
      }

      pub fn retryable(self) -> bool {
          matches!(self, Self::DeadlineExceeded | Self::ProviderFailed)
      }
  }

  #[derive(Debug, Clone, PartialEq)]
  pub enum Status {
      Ok(Value),
      Abstain(Option<String>),
      Error { code: ErrorCode, message: String },
  }

  impl Status {
      pub fn as_str(&self) -> &'static str {
          match self {
              Self::Ok(_) => "ok",
              Self::Abstain(_) => "abstain",
              Self::Error { .. } => "error",
          }
      }

      pub fn error(code: ErrorCode, message: impl Into<String>) -> Self {
          Self::Error { code, message: message.into() }
      }
  }

  /// Respuesta de un proveedor `exec`/`http`. `error_when` manda sobre `abstain_when`; una expresión que no
  /// puede evaluarse (p. ej. falta el campo) cuenta como falsa.
  pub fn classify(response: Value, abstain_when: Option<&str>, error_when: Option<&str>) -> Status {
      if error_when.is_some_and(|e| holds(e, &response)) {
          return Status::error(ErrorCode::ProviderFailed, "el especialista informó de un fallo");
      }
      let reason = || response.get("reason").and_then(Value::as_str).map(String::from);
      match abstain_when {
          Some(e) if holds(e, &response) => Status::Abstain(reason()),
          Some(_) => Status::Ok(response),
          None if response.get("status").and_then(Value::as_str) == Some("abstain") => Status::Abstain(reason()),
          None => Status::Ok(response),
      }
  }

  /// Proveedor `flow`: `outcome: abstain` se abstiene; lo demás es una decisión con el `data` de la salida.
  pub fn from_flow(outcome: &str, data: Option<Value>) -> Status {
      if outcome == "abstain" {
          Status::Abstain(data.as_ref().and_then(|d| d.get("reason")).and_then(Value::as_str).map(String::from))
      } else {
          Status::Ok(data.unwrap_or_else(|| json!({})))
      }
  }

  fn holds(expr: &str, response: &Value) -> bool {
      let Ok(program) = cel::Program::compile(expr) else { return false };
      let mut ctx = cel::Context::default();
      if ctx.add_variable("response", response.clone()).is_err() {
          return false;
      }
      matches!(program.execute(&ctx), Ok(cel::Value::Bool(true)))
  }

  /// Cuerpo de la respuesta `jev-hub/0.1`. `abstain` y `error` nunca llevan `decision`.
  pub fn response_body(req: &HubRequest, status: &Status, provider_id: &str, provider_version: &str, trace: Value) -> Value {
      let mut body = json!({
          "protocol_version": PROTOCOL,
          "request_id": req.request_id,
          "status": status.as_str(),
          "capability": req.capability,
          "capability_version": req.capability_version,
          "provider": { "id": provider_id, "version": provider_version },
          "trace": trace,
      });
      match status {
          Status::Ok(decision) => body["decision"] = decision.clone(),
          Status::Abstain(reason) => body["abstain"] = json!({ "reason": reason }),
          Status::Error { code, message } => {
              body["error"] = json!({ "code": code.as_str(), "retryable": code.retryable(), "message": message })
          }
      }
      body
  }

  #[cfg(test)]
  mod tests {
      use super::*;
      use crate::envelope::parse_request;

      const TG_ABSTAIN: &str = "response.source == 'no-opinion'";
      const TG_ERROR: &str = "response.source == 'fail-mode'";

      #[test]
      fn toolgate_shapes_map_to_statuses() {
          let allow = json!({"verdict": "allow", "reason": "ok", "source": "model"});
          assert_eq!(classify(allow.clone(), Some(TG_ABSTAIN), Some(TG_ERROR)), Status::Ok(allow));
          let none = json!({"verdict": "passthrough", "reason": "n/a", "source": "no-opinion"});
          assert_eq!(classify(none, Some(TG_ABSTAIN), Some(TG_ERROR)), Status::Abstain(Some("n/a".into())));
          let fail = json!({"verdict": "ask", "reason": "down", "source": "fail-mode"});
          assert!(matches!(classify(fail, Some(TG_ABSTAIN), Some(TG_ERROR)), Status::Error { code: ErrorCode::ProviderFailed, .. }));
      }

      #[test]
      fn missing_field_counts_as_false() {
          let r = json!({"verdict": "allow"});
          assert_eq!(classify(r.clone(), Some(TG_ABSTAIN), Some(TG_ERROR)), Status::Ok(r));
      }

      #[test]
      fn default_abstain_convention() {
          assert_eq!(classify(json!({"status": "abstain", "reason": "r"}), None, None), Status::Abstain(Some("r".into())));
      }

      #[test]
      fn flow_outcomes() {
          assert_eq!(from_flow("ok", Some(json!({"wake": true}))), Status::Ok(json!({"wake": true})));
          assert_eq!(from_flow("abstain", None), Status::Abstain(None));
      }

      #[test]
      fn abstain_and_error_never_carry_a_decision() {
          let req = parse_request(br#"{"protocol_version":"jev-hub/0.1","request_id":"r","capability":"a.b","capability_version":"1","input":{}}"#).unwrap();
          for s in [Status::Abstain(None), Status::error(ErrorCode::DeadlineExceeded, "x")] {
              let body = response_body(&req, &s, "p", "1", json!({}));
              assert!(body.get("decision").is_none(), "{body}");
          }
          let body = response_body(&req, &Status::error(ErrorCode::DeadlineExceeded, "x"), "p", "1", json!({}));
          assert_eq!((body["error"]["code"].as_str(), body["error"]["retryable"].as_bool()), (Some("deadline_exceeded"), Some(true)));
      }
  }
  ```

- [ ] **Step 5: `src/capability.rs`** — tests primero (al final del fichero), luego la implementación:
  ```rust
  #[cfg(test)]
  mod tests {
      use super::*;
      use serde_json::json;
      use std::path::PathBuf;

      fn dir() -> PathBuf {
          Path::new(env!("CARGO_MANIFEST_DIR")).join("../../capabilities")
      }

      fn load(name: &str, yaml: &str) -> Result<Capability, CapError> {
          parse_capability(name, yaml, &dir(), &|f| f == "agent-wakeup")
      }

      #[test]
      fn example_capabilities_load() {
          for name in ["agent.wakeup", "tool.risk"] {
              let yaml = std::fs::read_to_string(dir().join(format!("{name}.yaml"))).unwrap();
              load(name, &yaml).unwrap_or_else(|e| panic!("{name}: {e}"));
          }
      }

      #[test]
      fn names_need_a_dot() {
          assert!(valid_capability_name("tool.risk"));
          assert!(valid_capability_name("a-b.c-d.e"));
          assert!(!valid_capability_name("tool"));
          assert!(!valid_capability_name("Tool.Risk"));
          assert!(!valid_capability_name("tool..risk"));
      }

      const EXEC: &str = r#"
  version: "1"
  input_schema: { type: object, required: [tool_name] }
  decision_schema: { type: object, required: [verdict] }
  provider:
    id: toolgate
    exec: { command: ["toolgate", "decide"], env: [TYPESAFE_API_KEY] }
    abstain_when: "response.source == 'no-opinion'"
  defaults: { deadline_ms: 5000 }
  "#;

      #[test]
      fn exec_provider_parses_and_validates_payloads() {
          let c = load("tool.risk", EXEC).unwrap();
          assert!(matches!(&c.provider, Provider::Exec { command, env } if command[0] == "toolgate" && env == &["TYPESAFE_API_KEY"]));
          assert!(c.check_input(&json!({"tool_name": "Bash"})).is_ok());
          assert!(c.check_input(&json!({})).is_err());
          assert!(c.check_decision(&json!({})).is_err());
      }

      #[test]
      fn summary_hides_command_and_env() {
          let s = load("tool.risk", EXEC).unwrap().summary().to_string();
          assert!(!s.contains("toolgate\", \"decide") && !s.contains("TYPESAFE_API_KEY"), "{s}");
          assert!(s.contains("\"exec\""));
      }

      #[test]
      fn broken_cel_is_invalid_not_a_panic() {
          let y = EXEC.replace("response.source == 'no-opinion'", "response. &&");
          assert!(matches!(load("tool.risk", &y), Err(CapError::BadExpression(_))));
      }

      #[test]
      fn file_ref_cannot_escape() {
          let y = EXEC.replace("{ type: object, required: [tool_name] }", "{ $file: \"../Cargo.toml\" }");
          assert!(matches!(load("tool.risk", &y), Err(CapError::BadFile(_))));
      }

      #[test]
      fn exactly_one_provider_kind() {
          let both = EXEC.replace("abstain_when", "flow: agent-wakeup\n    abstain_when");
          assert!(matches!(load("tool.risk", &both), Err(CapError::BadProvider(_))));
      }

      #[test]
      fn unknown_flow_is_invalid() {
          let y = EXEC.replace(r#"exec: { command: ["toolgate", "decide"], env: [TYPESAFE_API_KEY] }"#, "flow: nope");
          assert!(matches!(load("tool.risk", &y), Err(CapError::BadProvider(_))));
      }

      #[test]
      fn bad_schema_is_invalid() {
          let y = EXEC.replace("{ type: object, required: [verdict] }", "{ type: 42 }");
          assert!(matches!(load("tool.risk", &y), Err(CapError::BadSchema(_))));
      }

      #[test]
      fn http_url_must_be_http() {
          let y = EXEC.replace(r#"exec: { command: ["toolgate", "decide"], env: [TYPESAFE_API_KEY] }"#, r#"http: { url: "ftp://x" }"#);
          assert!(matches!(load("tool.risk", &y), Err(CapError::BadProvider(_))));
      }
  }
  ```
  Implementación:
  ```rust
  use serde::Deserialize;
  use serde_json::{Value, json};
  use std::fmt;
  use std::path::{Component, Path};
  use std::sync::Arc;

  #[derive(Debug, Deserialize)]
  #[serde(deny_unknown_fields)]
  struct CapabilityDef {
      version: String,
      #[serde(default)]
      description: String,
      input_schema: Value,
      decision_schema: Value,
      provider: ProviderDef,
      defaults: DefaultsDef,
  }

  #[derive(Debug, Deserialize)]
  #[serde(deny_unknown_fields)]
  struct DefaultsDef {
      deadline_ms: u64,
  }

  #[derive(Debug, Deserialize)]
  #[serde(deny_unknown_fields)]
  struct ProviderDef {
      id: String,
      #[serde(default)]
      version: Option<String>,
      #[serde(default)]
      flow: Option<String>,
      #[serde(default)]
      exec: Option<ExecDef>,
      #[serde(default)]
      http: Option<HttpDef>,
      #[serde(default)]
      abstain_when: Option<String>,
      #[serde(default)]
      error_when: Option<String>,
  }

  #[derive(Debug, Deserialize)]
  #[serde(deny_unknown_fields)]
  struct ExecDef {
      command: Vec<String>,
      #[serde(default)]
      env: Vec<String>,
  }

  #[derive(Debug, Deserialize)]
  #[serde(deny_unknown_fields)]
  struct HttpDef {
      url: String,
  }

  #[derive(Debug, Clone, PartialEq)]
  pub enum Provider {
      Flow { flow: String },
      Exec { command: Vec<String>, env: Vec<String> },
      Http { url: String },
  }

  impl Provider {
      pub fn kind(&self) -> &'static str {
          match self {
              Self::Flow { .. } => "flow",
              Self::Exec { .. } => "exec",
              Self::Http { .. } => "http",
          }
      }
  }

  /// Capacidad validada. Los validadores JSON Schema se comparten entre clones.
  #[derive(Clone)]
  pub struct Capability {
      pub name: String,
      pub version: String,
      pub description: String,
      pub provider_id: String,
      pub provider_version: Option<String>,
      pub provider: Provider,
      pub abstain_when: Option<String>,
      pub error_when: Option<String>,
      pub deadline_ms: u64,
      pub input_schema: Value,
      pub decision_schema: Value,
      input: Arc<jsonschema::Validator>,
      decision: Arc<jsonschema::Validator>,
  }

  impl fmt::Debug for Capability {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          write!(f, "Capability({} v{} → {})", self.name, self.version, self.provider_id)
      }
  }

  impl Capability {
      pub fn check_input(&self, v: &Value) -> Result<(), String> {
          first_error(&self.input, v)
      }

      pub fn check_decision(&self, v: &Value) -> Result<(), String> {
          first_error(&self.decision, v)
      }

      /// Lo que `/v1/hub/capabilities` publica: nunca comando, entorno ni URL.
      pub fn summary(&self) -> Value {
          json!({
              "version": self.version,
              "description": self.description,
              "provider": { "id": self.provider_id, "type": self.provider.kind() },
              "input_schema": self.input_schema,
              "decision_schema": self.decision_schema,
              "defaults": { "deadline_ms": self.deadline_ms },
          })
      }
  }

  fn first_error(v: &jsonschema::Validator, value: &Value) -> Result<(), String> {
      match v.iter_errors(value).next() {
          Some(e) => Err(e.to_string()),
          None => Ok(()),
      }
  }

  #[derive(Debug, Clone, PartialEq)]
  pub enum CapError {
      Yaml(String),
      BadName(String),
      BadSchema(String),
      BadFile(String),
      BadProvider(String),
      BadExpression(String),
  }

  impl fmt::Display for CapError {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          match self {
              Self::Yaml(e) => write!(f, "YAML inválido: {e}"),
              Self::BadName(n) => write!(f, "nombre de capacidad inválido: {n:?}"),
              Self::BadSchema(e) => write!(f, "esquema inválido: {e}"),
              Self::BadFile(e) => write!(f, "$file inválido: {e}"),
              Self::BadProvider(e) => write!(f, "proveedor inválido: {e}"),
              Self::BadExpression(e) => write!(f, "expresión CEL inválida: {e}"),
          }
      }
  }

  impl std::error::Error for CapError {}

  pub fn valid_capability_name(s: &str) -> bool {
      let parts: Vec<&str> = s.split('.').collect();
      parts.len() >= 2
          && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
  }

  pub fn parse_capability(
      name: &str,
      yaml: &str,
      base_dir: &Path,
      flow_exists: &dyn Fn(&str) -> bool,
  ) -> Result<Capability, CapError> {
      if !valid_capability_name(name) {
          return Err(CapError::BadName(name.into()));
      }
      let def: CapabilityDef = serde_yaml::from_str(yaml).map_err(|e| CapError::Yaml(e.to_string()))?;
      if def.version.is_empty() || def.provider.id.is_empty() {
          return Err(CapError::BadProvider("version y provider.id son obligatorios".into()));
      }
      let input_schema = resolve_file(def.input_schema, base_dir)?;
      let decision_schema = resolve_file(def.decision_schema, base_dir)?;
      let input = jsonschema::validator_for(&input_schema).map_err(|e| CapError::BadSchema(e.to_string()))?;
      let decision = jsonschema::validator_for(&decision_schema).map_err(|e| CapError::BadSchema(e.to_string()))?;
      for expr in [&def.provider.abstain_when, &def.provider.error_when].into_iter().flatten() {
          cel::Program::compile(expr).map_err(|e| CapError::BadExpression(e.to_string()))?;
      }
      let p = def.provider;
      let provider = match (p.flow, p.exec, p.http) {
          (Some(flow), None, None) if flow_exists(&flow) => Provider::Flow { flow },
          (Some(flow), None, None) => return Err(CapError::BadProvider(format!("flujo desconocido: {flow}"))),
          (None, Some(e), None) if !e.command.is_empty() => Provider::Exec { command: e.command, env: e.env },
          (None, Some(_), None) => return Err(CapError::BadProvider("exec.command está vacío".into())),
          (None, None, Some(h)) if h.url.starts_with("http://") || h.url.starts_with("https://") => {
              Provider::Http { url: h.url }
          }
          (None, None, Some(_)) => return Err(CapError::BadProvider("http.url debe ser http(s)".into())),
          _ => return Err(CapError::BadProvider("declara exactamente uno de flow, exec o http".into())),
      };
      Ok(Capability {
          name: name.into(),
          version: def.version,
          description: def.description,
          provider_id: p.id,
          provider_version: p.version,
          provider,
          abstain_when: p.abstain_when,
          error_when: p.error_when,
          deadline_ms: def.defaults.deadline_ms,
          input_schema,
          decision_schema,
          input: Arc::new(input),
          decision: Arc::new(decision),
      })
  }

  /// `{ $file: "ruta" }` → el JSON de ese fichero, relativo a `base_dir` y sin salir de él.
  fn resolve_file(v: Value, base_dir: &Path) -> Result<Value, CapError> {
      let Some(rel) = v.as_object().filter(|o| o.len() == 1).and_then(|o| o.get("$file")).and_then(Value::as_str) else {
          return Ok(v);
      };
      let path = Path::new(rel);
      if path.components().any(|c| !matches!(c, Component::Normal(_))) {
          return Err(CapError::BadFile(format!("{rel}: debe ser relativa y sin '..'")));
      }
      let text = std::fs::read_to_string(base_dir.join(path)).map_err(|e| CapError::BadFile(format!("{rel}: {e}")))?;
      serde_json::from_str(&text).map_err(|e| CapError::BadFile(format!("{rel}: {e}")))
  }
  ```
  (Si la API de `jsonschema` 0.58 difiere en `iter_errors`/`validator_for`, adapta lo mínimo; `validator_for` y `is_valid` ya están comprobados en esa versión.)

- [ ] **Step 6: Capacidades de ejemplo.**
  - `config/capabilities/schemas/agent.wakeup.input.json`:
    ```json
    {"type":"object","required":["waiting_for","skipped"],"properties":{"waiting_for":{"type":"string"},"event":{},"observation":{},"from_user":{"type":"boolean"},"skipped":{"type":"integer","minimum":0},"max_skips":{"type":"integer","minimum":1}},"additionalProperties":false}
    ```
  - `config/capabilities/schemas/agent.wakeup.decision.json`:
    ```json
    {"type":"object","required":["wake","reason"],"properties":{"wake":{"type":"boolean"},"reason":{"enum":["judged","unsure","error","skip-limit","nothing-to-judge","user-message"]},"probability":{"type":"number","minimum":0,"maximum":1}},"additionalProperties":false}
    ```
  - `config/capabilities/schemas/tool.risk.input.json`:
    ```json
    {"type":"object","required":["tool_name","tool_input"],"properties":{"tool_name":{"type":"string"},"tool_input":{},"cwd":{"type":"string"},"session_id":{"type":"string"},"tool_use_id":{"type":"string"}},"additionalProperties":false}
    ```
  - `config/capabilities/schemas/tool.risk.decision.json`:
    ```json
    {"type":"object","required":["verdict","reason","source"],"properties":{"verdict":{"enum":["allow","ask","deny"]},"reason":{"type":"string"},"source":{"type":"string"},"probabilities":{"type":"object"}}}
    ```
  - `config/capabilities/agent.wakeup.yaml`:
    ```yaml
    version: "1"
    description: "¿Merece la pena despertar a un agente dormido? (Wakegate como flujo)"
    input_schema: { $file: "schemas/agent.wakeup.input.json" }
    decision_schema: { $file: "schemas/agent.wakeup.decision.json" }
    provider: { id: jevalan-flow, flow: agent-wakeup }
    defaults: { deadline_ms: 3000 }
    ```
  - `config/capabilities/tool.risk.yaml`:
    ```yaml
    version: "1"
    description: "Riesgo de una llamada a herramienta (Toolgate)"
    input_schema: { $file: "schemas/tool.risk.input.json" }
    decision_schema: { $file: "schemas/tool.risk.decision.json" }
    provider:
      id: toolgate
      exec: { command: ["toolgate", "decide"], env: [TYPESAFE_API_KEY] }
      abstain_when: "response.source == 'no-opinion'"
      error_when: "response.source == 'fail-mode'"
    defaults: { deadline_ms: 5000 }
    ```

- [ ] **Step 7:** `cargo test -p jevalan-hub`, luego fmt, clippy y tests del workspace. Commit:
  ```bash
  git add src/crates/jevalan-hub capabilities Cargo.lock
  git commit -m "Erigir el crate del hub: envoltura, capacidades y clasificación sin mácula

  Co-Authored-By: Claude Haiku 4.5 <noreply@anthropic.com>"
  ```

---

## Task 5: Daemon — proveedores y `POST /v1/hub` — Sonnet 5.5

**Files:** `src/crates/jevalan-daemon/{Cargo.toml, src/lib.rs, src/config.rs, src/hub/mod.rs, src/hub/provider.rs, src/hub/route.rs}`, `tests/hub.rs` (+ helpers en `tests/common/mod.rs`). Lee la spec §3–§4 y §7.

**Interfaces:**
- Consumes: `jevalan_hub::*` (Tarea 4), `jevalan_flow::{Run, Next, resolve_refs}` (Tareas 1–2), `jevalan_events::v2::EventKind::{HubRequest, HubResponse}` (Tarea 3), el `decide` existente (reutiliza su bucle de ejecución extrayéndolo a una función compartida que devuelva `(outcome, data, path)` o fallo).
- Produces: `config::Hub { capabilities_dir: PathBuf, allow_exec: bool }` en `Config` (`hub.capabilities_dir`, `hub.allow_exec`, env `JEVALAN_CAPABILITIES_DIR`, `JEVALAN_ALLOW_EXEC`); `AppState` gana `capabilities: Arc<CapRegistry>` (registro mínimo en memoria, `RwLock<BTreeMap<String, Capability>>` + inválidas; la Tarea 6 añade carga desde disco, recarga y reenvío); rutas `POST /v1/hub` y `GET /v1/hub/capabilities`.

**Comportamiento** (spec §4.2–4.4): body ≤ 64 KiB; `parse_request` falla → 400 `{"error"}`; si no, siempre 200 con `response_body`. Orden: capacidad (inexistente o inválida → `unknown_capability`), versión, `check_input`, plazo efectivo, proveedor bajo `tokio::time::timeout`, clasificación, `check_decision`. `trace = { trace_id, elapsed_ms, cost: "not_measured", path? }`. Eventos: `HUB_REQUEST` al empezar (`client` de `X-Jevalan-Client` o `"unknown"`), los del proveedor, `HUB_RESPONSE` al final; nunca `input` ni `decision`.

**Proveedores:**
- `flow`: ejecuta el flujo con `input` como estado, emitiendo los mismos `NODE_*`/`BACKEND_*` que `decide` en la misma traza; `jevalan_hub::classify::from_flow(outcome, data)`; fallo sin `error` → `provider_failed`.
- `exec`: si `!cfg.hub.allow_exec` → `provider_disabled` sin lanzar nada. `tokio::process::Command::new(&command[0]).args(&command[1..])`, `env_clear()`, y solo `PATH`, `SystemRoot` (si existe) y los nombres de `env` presentes en el entorno del daemon (incluido `.env` cargado); `stdin(piped)`, `stdout(piped)`, `stderr(piped)`, `kill_on_drop(true)`. Escribe `input` y cierra stdin. Lee stdout hasta 1 MiB (más → `provider_failed` y mata el proceso). Plazo → `deadline_exceeded` (proceso muerto). Exit ≠ 0 o JSON inválido → `provider_failed` con stderr recortado a 2 KiB en `message`. Éxito → `classify(response, abstain_when, error_when)`. Emite `BACKEND_REQUEST/RESPONSE` con `backend = provider_id`, `model = "-"`.
- `http`: `POST` JSON con el cliente existente y el plazo; 2xx + JSON → `classify`; resto → `provider_failed`. Mismos eventos.

**Especialista de prueba para `exec`:** añade al crate un binario `src/bin/fake_specialist.rs` (Cargo lo detecta solo; nómbralo `fake-specialist` con `[[bin]]` si hace falta) que lee el JSON de stdin y, según `input.mode`, responde: `allow` → `{"verdict":"allow","reason":"ok","source":"model"}`, `none` → `{"verdict":"passthrough","reason":"n/a","source":"no-opinion"}`, `fail` → `{"verdict":"ask","reason":"down","source":"fail-mode"}`, `sleep` → duerme 10 s, `flood` → escribe 2 MiB, `garbage` → `no json`, `exit` → sale con 3 y escribe en stderr, `env` → `{"verdict":"allow","reason":<valores de TYPESAFE_API_KEY y JEVALAN_TOKEN o "none">,"source":"model"}`. Localízalo en los tests con `env!("CARGO_BIN_EXE_fake-specialist")`. Para estos tests el `input_schema` de la capacidad de prueba debe admitir `mode`.

**Tests** (`tests/hub.rs`):
1. `agent_wakeup_decides_through_its_flow` (mock System One de la demo, `fail_rate` 0) y `agent_wakeup_reasons` (las siete razones: `from_user`, sin evento/observación, `skipped >= max_skips`, y por la `noul` los tres rangos + backend caído → `error`).
2. `tool_risk_ok_abstain_error` (allow → ok; none → abstain sin `decision`; fail → error `provider_failed`).
3. `exec_is_disabled_by_default`.
4. `exec_deadline_kills_the_process` (sleep con plazo 300 ms → `deadline_exceeded` en < 2 s).
5. `exec_stdout_is_capped` (flood → `provider_failed`).
6. `exec_garbage_and_exit_code_fail`.
7. `exec_env_is_not_inherited` (con `TYPESAFE_API_KEY` y `JEVALAN_TOKEN` definidos en el proceso del test y `env: []` → el especialista ve `none`; con `env: [TYPESAFE_API_KEY]` ve su valor y sigue sin ver `JEVALAN_TOKEN`).
8. `envelope_errors` (protocolo erróneo → 400; capacidad desconocida, versión, input inválido → 200 con su `code`); `request_id_is_echoed`.
9. `invalid_decision_is_an_error` (especialista que responde `{"verdict":"maybe",…}`).
10. `abstain_and_error_never_carry_a_decision` (de punta a punta).
11. `deadline_never_grows` (constraints 10 000 con default 300 → corta a ~300).
12. `provider_swap_is_transparent` (criterio 6: la misma capacidad servida por `exec` y luego por `http` — levanta un servidor axum de prueba que responde lo mismo — y el consumidor recibe la misma forma).
13. `capabilities_endpoint_hides_command_env_url`.
14. `hub_events_never_contain_input_or_decision` (por WebSocket: `HUB_REQUEST`, `HUB_RESPONSE`, y ninguna línea contiene un marcador puesto en el `input`).

Commit: `Abrir la ventanilla del hub y tratar con los especialistas como es debido` + `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.

---

## Task 6: Daemon — registro desde disco, recarga, reenvío y `serve` — Sonnet 5.5

**Files:** `src/crates/jevalan-daemon/src/hub/registry.rs`, `src/ws.rs`, `src/lib.rs`, `src/flows.rs` (aviso al registro cuando cambian flujos), tests.

**Comportamiento:**
- Carga `capabilities_dir/*.yaml` con `parse_capability(name, yaml, dir, &|f| flows.get(f).is_some())`, misma mecánica que `flows.rs` (versión por carga, no-op si el contenido no cambia, recarga con `notify`, inválida conserva la anterior y emite `CAPABILITY_INVALID`, borrado → `CAPABILITY_REMOVED`). `trace_id = capability:<nombre>:<versión>`.
- Cuando cambia el conjunto de flujos, revalida las capacidades `flow`: si su flujo desaparece → inválida (`CAPABILITY_INVALID`); si vuelve → se recarga.
- `/events`: tras `BACKENDS` y los `FLOW_LOADED`, reenvía un `CAPABILITY_LOADED` por capacidad válida.
- `serve` imprime `capacidad cargada: <nombre> v<version> (<tipo>: <proveedor>)` / `capacidad inválida: <nombre>: <motivo>`; aviso si `capabilities_dir` no existe; si hay capacidades `exec` y `allow_exec` es false, una línea `aviso: <nombre> usa exec y hub.allow_exec está desactivado`.
- `config.example.yaml` y `docs/local-development.md`: sección `hub`.

**Tests:** `capability_files_load_and_replay_on_connect`; `invalid_reload_keeps_the_previous_capability`; `deleted_capability_stops_serving` (→ `unknown_capability`); `removing_its_flow_invalidates_a_capability`; recarga por sondeo (sin `sleep` fijos).

Commit: `Custodiar el registro de capacidades con la misma diligencia que los flujos` + Sonnet.

---

## Task 7: Especialista simulado y demo — Sonnet 5.5

**Files:** `src/crates/jevalan/src/main.rs` (subcomando oculto `mock-specialist`), `src/live.rs`, `src/crates/jevalan-daemon/src/mock.rs` y `src/simulate.rs`, tests de CLI y de demo.

**Comportamiento (spec §6.3, §8):**
- `jevalan mock-specialist tool.risk [--fail]` (oculto en `--help`): lee un `PreToolUse` por stdin y responde con la forma de Toolgate: `tool_input` con `rm -rf` o `curl … | sh` → `deny`; `tool_name == "Bash"` → `ask`; resto → `allow`; 5 % `no-opinion` (semilla por `tool_use_id` o contenido, determinista); `--fail` → siempre `fail-mode`. Salida JSON en una línea; exit 0.
- `--demo`: la config de demo registra `agent.wakeup` (flujo de `config/flows/`) y `tool.risk` con `exec: [<ruta del propio binario>, "mock-specialist", "tool.risk"]` (usa `std::env::current_exe()`), `allow_exec: true` solo en la demo, y `capabilities_dir` apuntando a un directorio temporal generado para la demo (no toca `config/capabilities/` del repo). La tecla `x` también puede «apagar» `toolgate`: el interruptor de la demo para ese proveedor añade `--fail`.
- Simulador: ~30 % de las peticiones van a `/v1/hub` (mitad `agent.wakeup` con entradas variadas — `from_user`, sin evento, `skipped` alto, eventos normales —, mitad `tool.risk` con comandos variados), con `request_id` único.

**Tests:** `mock_specialist_shapes` (CLI: allow, ask, deny, `--fail`); `demo_serves_both_capabilities` (daemon de demo: ambas capacidades responden `ok`/`abstain` y nunca `provider_disabled`); el simulador produce `HUB_RESPONSE`.

Commit: `Proveer a la demostración de un especialista de pega y de peticiones al hub` + Sonnet.

---

## Task 8: TUI — capacidades y proveedores — Sonnet 5.5

**Files:** `src/crates/jevalan-tui/src/{topology/model.rs, topology/reducer.rs, topology/layout.rs, widgets/topology.rs, store.rs, app.rs, screens/dashboard.rs, screens/capability.rs (nuevo), screens/trace.rs, widgets/feed.rs, theme.rs, fake.rs}`.

**Comportamiento (spec §8):**
- Estado: `CAPABILITY_LOADED`/`INVALID`/`REMOVED` se aplican como estado (igual que `FLOW_LOADED`, también con la misma `(trace_id, seq)` y reinicio en `Connected`). `Ctx` gana el mapa de capacidades (nombre → versión, proveedor, tipo, flujo si lo hay).
- Topología: puertos = capacidades + flujos que no sirven a ninguna capacidad + `passthrough`. `HUB_REQUEST` → paquete cliente → puerto de la capacidad; `BACKEND_*` de un proveedor `exec`/`http` → paquete puerto → chip del proveedor; `HUB_RESPONSE` → paquete de vuelta con el color del `status` (`theme::hub_status(&str)`: `ok` = ALLOW, `abstain` = ABSTAIN, `error` = FAILED) y LED del puerto con ese color. Los chips de proveedores `exec`/`http` se distinguen: muesca a la derecha (`◗`) y etiqueta del `id`; el conteo de fallos y la tecla `x` funcionan igual.
- `enter` en un puerto de capacidad: proveedor `flow` → `FlowScreen` del flujo; `exec`/`http` → nueva `CapabilityScreen`: versión, descripción, proveedor (id y tipo) y tabla con los últimos 20 `HUB_RESPONSE` de esa capacidad (`hora · status · code · ms`).
- Store: decisiones del hub en el feed: `hora · cliente · capacidad · status · ms` (coloreado por `status`); métricas cuentan `ok/abstain/error` del hub junto a los outcomes.
- Generador falso: emite `CAPABILITY_LOADED` para `agent.wakeup` y `tool.risk` y trazas de hub con la misma secuencia que el daemon.

**Tests:** reducer (`hub_request_and_response_move_packets`, `capability_events_are_state`, `exec_provider_gets_its_own_chip_style`); app (`capability_loaded_is_idempotent`, `connected_resyncs_capabilities`); `CapabilityScreen` snapshot; feed con filas de hub; snapshots del dashboard regenerados y revisados a ojo (los puertos `agent.wakeup` y `tool.risk`, el chip `toolgate`).

Commit: `Mostrar en la TUI las capacidades del hub y a sus especialistas` + Sonnet.

---

## Task 9: Documentación y verificación final — Sonnet 5.5

- `docs/local-development.md`: sección «Decision hub»: qué es una capacidad, `config/capabilities/*.yaml`, `hub.allow_exec`, ejemplos `curl` de `/v1/hub` para `agent.wakeup` (con y sin `from_user`) y `tool.risk`, `/v1/hub/capabilities`, cómo instalar Toolgate (`npm i -g @riskaverse/toolgate`, Node 20+) y que la demo usa un especialista simulado; enlace a la spec y al contrato.
- `config.example.yaml`: bloque `hub`.
- Verificación: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; humo con `jevalan serve --config config.example.yaml` y `JEVALAN_ALLOW_EXEC=1`: `/v1/hub/capabilities`, `agent.wakeup` con `from_user: true` (→ `ok`, `user-message`, sin llamar a ningún backend) y `tool.risk` (si `toolgate` no está instalado → `provider_failed`, nunca un panic). Mata los procesos al terminar.
- Commit: `Documentar con esmero el hub de decisiones` + Sonnet.
