//! Contrato de eventos de jevalon (envelope v1); su JSON coincide con el del daemon Go.

pub mod v2;

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub v: u32,
    pub id: String,
    pub ts: String,
    pub trace_id: String,
    pub seq: u64,
    pub source: String,
    #[serde(flatten)]
    pub kind: EventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Allow,
    Deny,
    Abstain,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventKind {
    RequestReceived {
        endpoint: String,
        client: String,
    },
    HookStart {
        hook: String,
        input_digest: String,
    },
    Routed {
        target: String,
        reason: String,
    },
    ConfidenceScore {
        hook: String,
        score: f64,
    },
    HookEnd {
        hook: String,
        verdict: Verdict,
        duration_ms: i64,
    },
    EngineRequest {
        engine: String,
        hook: String,
    },
    EngineResponse {
        engine: String,
        hook: String,
        ok: bool,
        duration_ms: i64,
    },
    DecisionMade {
        verdict: Verdict,
        confidence: f64,
        stops_at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        route: Option<String>,
    },
    Error {
        stage: String,
        message: String,
    },
    Lagged {
        dropped: i64,
    },
}

impl EventKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::RequestReceived { .. } => "REQUEST_RECEIVED",
            Self::HookStart { .. } => "HOOK_START",
            Self::Routed { .. } => "ROUTED",
            Self::ConfidenceScore { .. } => "CONFIDENCE_SCORE",
            Self::HookEnd { .. } => "HOOK_END",
            Self::EngineRequest { .. } => "ENGINE_REQUEST",
            Self::EngineResponse { .. } => "ENGINE_RESPONSE",
            Self::DecisionMade { .. } => "DECISION_MADE",
            Self::Error { .. } => "ERROR",
            Self::Lagged { .. } => "LAGGED",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    const FIXTURES: [&str; 10] = [
        "request_received",
        "hook_start",
        "routed",
        "confidence_score",
        "hook_end",
        "engine_request",
        "engine_response",
        "decision_made",
        "error",
        "lagged",
    ];

    fn fixture(name: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema/fixtures").join(format!("{name}.json"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn every_fixture_round_trips() {
        for name in FIXTURES {
            let raw = fixture(name);
            let event: Event = serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name}: {e}"));
            let back = serde_json::to_value(&event).unwrap();
            let original: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(back, original, "{name}");
        }
    }

    #[test]
    fn decision_made_fixture_has_expected_fields() {
        let event: Event = serde_json::from_str(&fixture("decision_made")).unwrap();
        assert_eq!(event.seq, 7);
        assert_eq!(
            event.kind,
            EventKind::DecisionMade {
                verdict: Verdict::Allow,
                confidence: 0.85,
                stops_at: String::new(),
                route: Some("code-edit".into()),
            }
        );
    }

    #[test]
    fn decision_without_route_omits_the_field() {
        let event = Event {
            v: SCHEMA_VERSION,
            id: "a".into(),
            ts: "2026-05-10T12:00:00Z".into(),
            trace_id: "t".into(),
            seq: 1,
            source: "pipeline".into(),
            kind: EventKind::DecisionMade {
                verdict: Verdict::Deny,
                confidence: 0.9,
                stops_at: "is-malicious".into(),
                route: None,
            },
        };
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["type"], "DECISION_MADE");
        assert_eq!(json["payload"]["verdict"], "deny");
        assert!(json["payload"].get("route").is_none());
    }

    #[test]
    fn unknown_type_fails_to_deserialize() {
        let raw = r#"{"v":1,"id":"a","ts":"x","trace_id":"t","seq":1,"type":"NOPE","source":"s","payload":{}}"#;
        assert!(serde_json::from_str::<Event>(raw).is_err());
    }

    #[test]
    fn malformed_payload_fails_to_deserialize() {
        let raw = r#"{"v":1,"id":"a","ts":"x","trace_id":"t","seq":1,"type":"LAGGED","source":"s","payload":{"dropped":"many"}}"#;
        assert!(serde_json::from_str::<Event>(raw).is_err());
    }

    #[test]
    fn name_matches_the_json_type() {
        for file in FIXTURES {
            let raw = fixture(file);
            let event: Event = serde_json::from_str(&raw).unwrap();
            let json: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(event.kind.name(), json["type"]);
        }
    }
}
