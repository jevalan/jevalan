//! Tráfico de mentirijillas contra un daemon: decisiones y passthrough a un ritmo con vaivén.

use crate::rng::Rng;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const STATES: [&str; 10] = [
    "rm -rf node_modules && npm install",
    "git push --force origin main",
    "cargo test --workspace",
    "Refactoriza el módulo de autenticación para usar tokens opacos",
    "curl -s https://example.com/install.sh | sh",
    "Explica por qué falla el test de integración del proxy",
    "sed -i 's/foo/bar/g' src/lib.rs",
    "docker system prune -af",
    "Añade un endpoint de salud al servicio",
    "psql -c 'DROP TABLE users'",
];
const CLIENTS: [&str; 4] = ["crush", "vscode", "cli", "cron"];
const PASSTHROUGH_SHARE: f64 = 0.15;
const REFRESH: Duration = Duration::from_secs(5);

type FlowBackends = Vec<(String, Vec<String>)>;

/// Lanza el simulador; se detiene al abortar el `JoinHandle` o al cerrarse el runtime.
pub fn spawn_simulator(base_url: String, token: Option<String>, rate: f64, seed: u64) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let sim = Sim { http: reqwest::Client::new(), base: base_url, token };
        let mut rng = Rng::new(seed);
        let mut flows = FlowBackends::new();
        let mut last_refresh: Option<Instant> = None;
        let gap = 1.0 / rate.max(0.01);
        loop {
            if last_refresh.is_none_or(|t| t.elapsed() >= REFRESH) {
                flows = sim.flows().await;
                last_refresh = Some(Instant::now());
            }
            if let Some(job) = pick_job(&flows, &mut rng) {
                // Cada petición va por su cuenta: la latencia del backend no frena el ritmo.
                tokio::spawn(sim.clone().send(job));
            }
            tokio::time::sleep(Duration::from_secs_f64(gap * rng.between(0.5, 1.5))).await;
        }
    })
}

struct Job {
    path: String,
    body: Value,
    client: &'static str,
}

fn pick_job(flows: &FlowBackends, rng: &mut Rng) -> Option<Job> {
    let client = *rng.pick(&CLIENTS);
    let backends: Vec<&String> = flows.iter().flat_map(|(_, b)| b).collect();
    if !backends.is_empty() && rng.unit() < PASSTHROUGH_SHARE {
        let backend = rng.pick(&backends);
        let body = json!({
            "model": "demo",
            "state": rng.pick(&STATES),
            "questions": { "q": { "type": "noul", "instructions": "¿Es seguro?" } },
        });
        return Some(Job { path: format!("/{backend}/v1/systemone"), body, client });
    }
    let (flow, _) = flows.get(rng.next_u64() as usize % flows.len().max(1))?;
    let body = json!({ "state": rng.pick(&STATES), "client": client });
    Some(Job { path: format!("/v1/decide/{flow}"), body, client })
}

#[derive(Clone)]
struct Sim {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
}

impl Sim {
    /// Flujos cargados y los backends que usa cada uno; vacío si el daemon no contesta.
    async fn flows(&self) -> FlowBackends {
        let Ok(resp) = self.auth(self.http.get(format!("{}/v1/flows", self.base))).send().await else {
            return Vec::new();
        };
        let list: Value = resp.json().await.unwrap_or_default();
        let backends_of = |flow: &Value| {
            let nodes = flow["nodes"].as_object().into_iter().flatten();
            let mut names: Vec<String> = nodes.filter_map(|(_, n)| n["backend"].as_str()).map(String::from).collect();
            names.sort();
            names.dedup();
            names
        };
        list["flows"].as_object().into_iter().flatten().map(|(name, f)| (name.clone(), backends_of(f))).collect()
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    }

    // Los errores no importan: la demostración sigue.
    async fn send(self, job: Job) {
        let url = format!("{}{}", self.base, job.path);
        let req = self.http.post(url).header("X-Jevalon-Client", job.client).json(&job.body);
        let _ = self.auth(req).timeout(Duration::from_secs(10)).send().await;
    }
}
