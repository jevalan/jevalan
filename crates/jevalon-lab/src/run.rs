//! Ejecución de la matriz de fixtures.

use crate::{Case, FailedAssert, Lab, ResultLine, RunOutcome, write};
use jevalon_daemon::hub::execute::execute;
use jevalon_daemon::hub::transport::{Recordings, Transport, system_one_reply};
use jevalon_hub::capability::Provider;
use jevalon_hub::envelope::parse_request;
use jevalon_hub::lab::assert::assert;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub capability: Option<String>,
    pub fixture: Option<String>,
}

impl Filter {
    fn admits(&self, case: &Case) -> bool {
        self.capability.as_deref().is_none_or(|c| c == case.cap.name)
            && self.fixture.as_deref().is_none_or(|f| f == case.fixture.id)
    }
}

impl Lab {
    /// Reproduce cada fixture con su `replay` o con la cassette del primer target; sin red ni procesos.
    pub async fn offline(&self, filter: &Filter) -> RunOutcome {
        let started = write::Stamp::now();
        let mut results = Vec::new();
        for case in self.cases.iter().filter(|c| filter.admits(c)) {
            results.push(self.offline_case(case).await);
        }
        let failed = results.iter().any(|r| r.skipped.is_none() && !r.passed);
        let report = write::offline_report(&results);
        let (run_dir, write_error) = match write::write_run(self, "offline", &started, &results, &report) {
            Ok(dir) => (Some(dir), None),
            Err(e) => (None, Some(e)),
        };
        RunOutcome { results, failed, report, run_dir, write_error }
    }

    async fn offline_case(&self, case: &Case) -> ResultLine {
        let (cap, fx) = (&case.cap, &case.fixture);
        let is_flow = matches!(cap.provider, Provider::Flow { .. });
        let target = if is_flow { self.order.first().cloned().unwrap_or_default() } else { cap.provider_id.clone() };
        let mut line = ResultLine {
            fixture: fx.id.clone(),
            fixture_version: fx.version,
            capability: cap.name.clone(),
            target: target.clone(),
            repeat: 1,
            source: "replay".into(),
            status: "skipped".into(),
            code: None,
            passed: false,
            failed_asserts: Vec::new(),
            skipped: None,
            elapsed_ms: 0,
            confidence: None,
            input_tokens: None,
            output_tokens: None,
            cost_usd: None,
        };

        // El replay manual manda; la cassette solo completa las claves que faltan.
        let nodes = self.jev_nodes(cap);
        let mut rec = Recordings::new();
        for (key, value) in &fx.replay {
            let reply = match nodes.iter().find(|(n, _)| n == key) {
                Some((_, ty)) => {
                    system_one_reply(key, ty.as_str(), &value["answer"], value["confidence"].as_f64().unwrap_or(0.0))
                }
                None => value.clone(),
            };
            rec.insert(key.clone(), reply);
        }
        match self.cassette(&cap.name, &fx.id, &target) {
            Ok(Some(replies)) => {
                for (key, value) in replies.as_object().into_iter().flatten() {
                    if !rec.contains_key(key) {
                        rec.insert(key.clone(), value.clone());
                        line.source = "cassette".into();
                    }
                }
            }
            Ok(None) => {}
            Err(e) => {
                line.skipped = Some(format!("cassette ilegible: {e}"));
                return line;
            }
        }

        let body = json!({
            "protocol_version": "jev-hub/0.1", "request_id": fx.id,
            "capability": cap.name, "capability_version": cap.version, "input": fx.input,
        });
        let req = match parse_request(body.to_string().as_bytes()) {
            Ok(req) => req,
            Err(e) => {
                line.skipped = Some(e);
                return line;
            }
        };
        let flow = self.config.targets.get(&target).and_then(|t| self.target_flow(cap, t));
        let done = execute(&self.state, &req, Some(cap), flow, &Transport::Replay(Arc::new(rec))).await;
        line.elapsed_ms = done.measure.elapsed_ms;
        if let Some(key) = done.missing {
            line.skipped = Some(format!("falta la grabación de {key}"));
            return line;
        }
        let failures = assert(fx, &done.response);
        line.status = done.response["status"].as_str().unwrap_or("error").to_string();
        line.code = done.response["error"]["code"].as_str().map(String::from);
        line.passed = failures.is_empty();
        line.failed_asserts = failures.into_iter().map(|f| FailedAssert { why: f.why, reason: f.reason }).collect();
        line.confidence = done.measure.confidence;
        line.input_tokens = done.measure.input_tokens;
        line.output_tokens = done.measure.output_tokens;
        line
    }
}
