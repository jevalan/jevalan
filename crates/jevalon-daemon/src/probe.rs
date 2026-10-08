//! Sondeo de `/healthz`: ¿hay un daemon de jevalon en esa dirección?

use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    /// Responde `ok`: es un jevalon.
    Jevalon,
    /// Nadie escucha.
    Down,
    /// Algo escucha, pero no es jevalon.
    Foreign,
}

pub async fn probe(base: &str) -> Probe {
    let client = reqwest::Client::new();
    match client.get(format!("{base}/healthz")).timeout(Duration::from_millis(500)).send().await {
        Ok(resp) => {
            let success = resp.status().is_success();
            if success && resp.text().await.is_ok_and(|t| t == "ok") { Probe::Jevalon } else { Probe::Foreign }
        }
        Err(e) if e.is_connect() => Probe::Down,
        Err(_) => Probe::Foreign,
    }
}

/// Espera hasta `wait` a que el daemon conteste `ok`.
pub async fn wait_healthy(base: &str, wait: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        if probe(base).await == Probe::Jevalon {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
