mod common;

use common::{TempDir, scripted_backend, start_with_flows_and};
use serde_json::{Value, json};

/// El flujo local de `tool.risk`, tal cual se sirve: cuatro riesgos en un `batch` y reglas `route`.
const LOCAL: &str = include_str!("../../../flows/tool-risk-local.yaml");

/// POST con cuerpo JSON; devuelve el estado y la respuesta ya leída.
async fn post(daemon: &str, ruta: &str, cuerpo: Value) -> (u16, Value) {
    let respuesta = reqwest::Client::new().post(format!("{daemon}{ruta}")).json(&cuerpo).send().await.unwrap();
    let estado = respuesta.status().as_u16();
    (estado, respuesta.json().await.unwrap())
}

#[tokio::test]
async fn validate_accepts_a_good_flow_and_names_the_error_of_a_broken_one() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (estado, bueno) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": LOCAL })).await;
    assert_eq!(estado, 200);
    assert_eq!(bueno["ok"], true);
    assert_eq!(bueno["flow"]["name"], "tool-risk-local");
    assert_eq!(bueno["flow"]["nodes"]["risks"]["questions"].as_object().unwrap().len(), 4);

    // Una expresión CEL cortada: el error ha de ser el del parser, y ha de nombrar la regla.
    let roto = LOCAL.replace("answers.risks.destructive >= 0.85", "answers.risks.destructive >");
    let (estado, malo) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": &roto })).await;
    assert_eq!(estado, 200);
    assert_eq!(malo["ok"], false);
    assert!(malo["error"].as_str().unwrap().contains("risks.route"), "{}", malo["error"]);
    assert!(malo.get("flow").is_none());
}

#[tokio::test]
async fn validate_never_touches_the_registry() {
    let (backend, _guion) = scripted_backend().await;
    let dir = TempDir::with(&[]);
    let daemon = start_with_flows_and(&backend, &["kev"], &dir).await;

    let (_, bueno) =
        post(&daemon, "/v1/flows/validate", json!({ "flow": "tool-risk-local", "yaml": LOCAL })).await;
    assert_eq!(bueno["ok"], true);

    // El flujo es válido, y aun así no se publica: el registro sigue vacío y nada emite FLOW_LOADED.
    let listado: Value = reqwest::get(format!("{daemon}/v1/flows")).await.unwrap().json().await.unwrap();
    assert!(listado["flows"].as_object().unwrap().is_empty(), "{listado}");
    assert!(listado["invalid"].as_object().unwrap().is_empty(), "{listado}");
}
