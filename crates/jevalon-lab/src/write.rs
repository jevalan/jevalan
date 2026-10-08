//! `runs/<run-id>/`: manifiesto, resultados e informe.

use crate::{Lab, ResultLine};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Instante de arranque ya formateado.
pub struct Stamp {
    pub run_id: String,
    pub utc: String,
}

impl Stamp {
    pub fn now() -> Self {
        let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let (y, mo, da, h, mi, s) = civil(d.as_secs());
        let salt = (d.subsec_nanos() ^ std::process::id()) & 0xffff;
        Self {
            run_id: format!("{y:04}{mo:02}{da:02}-{h:02}{mi:02}{s:02}-{salt:04x}"),
            utc: format!("{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{s:02}Z"),
        }
    }
}

/// Fecha civil UTC (algoritmo de Hinnant) de unos segundos Unix.
fn civil(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// FNV-1a de 64 bits en hexadecimal: basta para identificar un `lab.yaml`, sin dependencias.
pub fn fnv1a64(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into())
}

/// Lo que consumió una ejecución con llamadas reales.
#[derive(Default)]
pub struct Consumed {
    pub calls: u64,
    pub cost_usd: f64,
    pub stopped: bool,
    pub repeat: u32,
    /// Modelo que devolvió el backend (`body.model`), por target.
    pub reported: BTreeMap<String, String>,
}

pub fn write_run(
    lab: &Lab,
    mode: &str,
    stamp: &Stamp,
    results: &[ResultLine],
    report: &str,
    used: &Consumed,
) -> Result<PathBuf, String> {
    let dir = lab.runs_dir.join(&stamp.run_id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let targets: BTreeMap<_, _> = lab
        .config
        .targets
        .iter()
        .map(|(n, t)| {
            let reported = used.reported.get(n).map_or("unknown", String::as_str);
            (n, json!({ "backend": t.backend, "model": t.model, "reported_model": reported }))
        })
        .collect();
    let mut manifest: Value = json!({
        "run_id": stamp.run_id,
        "mode": mode,
        "started_at_utc": stamp.utc,
        "git_commit": git_commit(),
        "jevalon_version": env!("CARGO_PKG_VERSION"),
        "lab_yaml_hash": fnv1a64(&lab.yaml),
        "targets": targets,
        "budget": lab.config.budget.map(|b| json!({ "max_calls": b.max_calls, "max_cost_usd": b.max_cost_usd })),
        "calls": used.calls,
        "cost_usd": used.cost_usd,
    });
    if used.repeat > 0 {
        manifest["repeat"] = json!(used.repeat);
    }
    if used.stopped {
        manifest["stopped"] = json!("budget");
    }
    let manifest = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    let lines: Vec<String> = results.iter().filter_map(|r| serde_json::to_string(r).ok()).collect();
    for (name, text) in [
        ("manifest.json", manifest),
        ("results.jsonl", lines.join("\n") + if lines.is_empty() { "" } else { "\n" }),
        ("report.md", report.to_string()),
    ] {
        std::fs::write(dir.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(dir)
}

/// Informe offline: por capacidad y target, pasa / skipped / falla, y el porqué de cada fallo.
pub fn offline_report(results: &[ResultLine]) -> String {
    let mut caps: BTreeMap<&str, Vec<&ResultLine>> = BTreeMap::new();
    for r in results {
        caps.entry(&r.capability).or_default().push(r);
    }
    let mut out = String::from("# Laboratorio · offline\n");
    for (cap, rows) in caps {
        let _ = write!(out, "\n## {cap}\n\n| target | pasa | skipped | fallan |\n|---|---|---|---|\n");
        let targets: std::collections::BTreeSet<&str> = rows.iter().map(|r| r.target.as_str()).collect();
        for t in targets {
            let of = |f: &dyn Fn(&ResultLine) -> bool| rows.iter().filter(|r| r.target == t && f(r)).count();
            let (skipped, passed) = (of(&|r| r.skipped.is_some()), of(&|r| r.passed));
            let failed = of(&|r| r.skipped.is_none() && !r.passed);
            let _ = writeln!(out, "| {t} | {passed} | {skipped} | {failed} |");
        }
        for r in rows.iter().filter(|r| r.skipped.is_none() && !r.passed) {
            let _ = write!(out, "\nFalla `{}` (status {}):\n", r.fixture, r.status);
            for f in &r.failed_asserts {
                match &f.reason {
                    Some(reason) => writeln!(out, "- {} ({reason})", f.why),
                    None => writeln!(out, "- {}", f.why),
                }
                .ok();
            }
        }
        for r in rows.iter().filter(|r| r.skipped.is_some()) {
            let _ = writeln!(out, "\nSkipped `{}`: {}", r.fixture, r.skipped.as_deref().unwrap_or_default());
        }
    }
    out
}
