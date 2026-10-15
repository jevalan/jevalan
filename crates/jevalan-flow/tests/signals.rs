//! Señales con nombre: validación (Tarea 2) y ejecución (Tarea 3).

use jevalan_flow::{Flow, FlowError, Signals, parse, parse_signal, parse_with};

const ROOT: &str = "type: rule\nwhen: 'has(input.tool_input.command) && input.tool_input.command.startsWith(\"rm\")'\n";
const BROKEN: &str = "type: rule\nwhen: 'input.nope.x == 1'\n";
const DESTRUCTIVE: &str = "type: noul\ninstructions: \"¿Destruye datos?\"\ncriteria: { \"true\": \"sí\", \"false\": \"no\" }\n";

fn catalog() -> Signals {
    Signals::from([
        ("root".to_string(), parse_signal("root", ROOT).unwrap()),
        ("broken".to_string(), parse_signal("broken", BROKEN).unwrap()),
        ("destructive".to_string(), parse_signal("destructive", DESTRUCTIVE).unwrap()),
    ])
}

const GUARD: &str = r#"
start: guard
nodes:
  guard: { type: rule, when: 'signals.root', out: { "true": deny, "false": allow } }
outputs:
  deny: { outcome: ok, data: { v: deny } }
  allow: { outcome: ok, data: { v: allow } }
"#;

const RISKS: &str = r#"
defaults: { backend: kev, model: kev-latest }
start: risks
nodes:
  risks:
    type: batch
    signals: [destructive]
    route:
      - { when: 'answers.risks.destructive >= 0.85', to: deny }
      - { when: 'answers.risks.destructive >= 0.55 && !signals.root', to: ask }
    else: allow
outputs:
  deny: { outcome: ok, data: { v: deny } }
  ask: { outcome: ok, data: { v: ask } }
  allow: { outcome: ok, data: { v: allow } }
"#;

fn flow(yaml: &str) -> Result<Flow, FlowError> {
    parse_with("f", yaml, &catalog(), &["kev"], "kev")
}

#[test]
fn una_heuristica_se_resuelve_y_queda_en_el_flujo() {
    let f = flow(GUARD).unwrap();
    assert_eq!(f.signals.keys().collect::<Vec<_>>(), ["root"]);
}

#[test]
fn una_aprendida_se_vuelve_pregunta_con_su_nombre() {
    let f = flow(RISKS).unwrap();
    let q = &f.nodes["risks"].questions["destructive"];
    assert_eq!((q.ty.as_str(), q.instructions.as_str()), ("noul", "¿Destruye datos?"));
    assert_eq!(f.signals.keys().collect::<Vec<_>>(), ["root"]);
}

#[test]
fn sin_catalogo_la_senal_es_desconocida() {
    let guard = parse("f", GUARD, &["kev"], "kev").unwrap_err();
    assert_eq!(guard, FlowError::UnknownSignal { node: "guard".into(), signal: "root".into() });
    assert_eq!(guard.to_string(), "guard: señal desconocida \"root\"");
    let risks = parse("f", RISKS, &["kev"], "kev").unwrap_err();
    assert_eq!(risks, FlowError::UnknownSignal { node: "risks".into(), signal: "destructive".into() });
}

#[test]
fn cada_familia_en_su_sitio() {
    // Una heurística no se pregunta…
    let preguntada = RISKS.replace("signals: [destructive]", "signals: [root]");
    assert!(matches!(flow(&preguntada), Err(FlowError::BadCriteria { node, .. }) if node == "risks.root"));
    // …y una aprendida no se lee en CEL.
    let leida = GUARD.replace("signals.root", "signals.destructive");
    assert!(matches!(flow(&leida), Err(FlowError::BadCriteria { node, .. }) if node == "guard"));
}

#[test]
fn signals_solo_vale_para_batch_y_no_pisa_preguntas() {
    let suelto = GUARD.replace("type: rule,", "type: rule, signals: [destructive],");
    assert!(matches!(flow(&suelto), Err(FlowError::BadCriteria { node, .. }) if node == "guard"));
    let doble = RISKS.replace(
        "signals: [destructive]",
        "signals: [destructive]\n    questions:\n      destructive: { type: noul, instructions: x }",
    );
    assert!(matches!(flow(&doble), Err(FlowError::BadCriteria { node, .. }) if node == "risks.destructive"));
}

#[test]
fn una_senal_dice_que_se_pregunta_y_nada_mas() {
    let mal = |name: &str, yaml: &str| match parse_signal(name, yaml) {
        Err(FlowError::BadSignal { reason, .. }) => reason,
        other => panic!("{other:?}"),
    };
    assert!(mal("Root", ROOT).contains("identificador CEL"));
    assert!(mal("root", &format!("{ROOT}backend: kev\n")).contains("solo admite"));
    assert!(mal("root", "type: rule\nwhen: 'answers.x == 1'\n").contains("solo puede leer input"));
    assert!(mal("root", "type: rule\nwhen: 'signals.otra'\n").contains("solo puede leer input"));
    assert!(mal("root", "type: rule\nwhen: '1 +'\n").contains("CEL inválida"));
    assert!(mal("root", "type: rule\n").contains("necesita when"));
    assert!(mal("b", "type: batch\n").contains("no puede ser batch"));
    assert!(mal("d", &format!("{DESTRUCTIVE}when: 'true'\n")).contains("when solo vale"));
}
