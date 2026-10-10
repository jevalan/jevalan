//! Hook `PreToolUse` de Claude Code: consulta `tool.risk` al daemon y, según el modo, calla o responde.
//! Cabe señalar que el hook solo puede endurecer los permisos de Claude Code, jamás relajarlos.

use clap::ValueEnum;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::process::ExitCode;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug, ValueEnum)]
pub enum Mode {
    Shadow,
    Enforce,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Mode::Shadow => "shadow",
            Mode::Enforce => "enforce",
        }
    }
}

const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(6);

/// Respuesta del hub reducida a lo que el hook necesita.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Decision {
    pub status: String,
    pub verdict: Option<String>,
    pub source: Option<String>,
    pub reason: Option<String>,
    pub probabilities: Option<Value>,
    pub error: Option<String>,
}

impl Decision {
    fn failure(error: impl Into<String>) -> Self {
        Self { status: "error".into(), error: Some(error.into()), ..Self::default() }
    }
}

/// Siempre `SUCCESS`: ni un fallo interno, ni un pánico, deben estorbar a Claude Code.
pub fn run(mode: Mode) -> ExitCode {
    let _ = std::panic::catch_unwind(|| {
        let mut raw = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut raw);
        if let Some(out) = process(mode, &String::from_utf8_lossy(&raw), true) {
            let mut stdout = std::io::stdout();
            let _ = writeln!(stdout, "{out}");
            let _ = stdout.flush();
        }
    });
    ExitCode::SUCCESS
}

/// Todo el trabajo; devuelve lo que ha de imprimirse, si algo.
fn process(mode: Mode, stdin: &str, log: bool) -> Option<String> {
    let started = Instant::now();
    let hook: Option<Value> = serde_json::from_str(stdin).ok();
    let input = hook.as_ref().and_then(extract_input);
    let decision = match &input {
        None => Decision::failure("entrada del hook ilegible"),
        Some(input) => match jevalon_daemon::discovery::read() {
            None => Decision::failure("sin daemon"),
            Some((addr, token)) => query(&addr, token.as_deref(), input).unwrap_or_else(Decision::failure),
        },
    };
    if log {
        log_line(mode, hook.as_ref(), &decision, started.elapsed().as_millis() as u64);
    }
    output(mode, &decision)
}

/// Campos que `tool.risk` admite; los ausentes se omiten. Exige `tool_name`.
pub fn extract_input(hook: &Value) -> Option<Value> {
    let tool_name = hook.get("tool_name")?.as_str()?;
    let mut input = Map::new();
    input.insert("tool_name".into(), json!(tool_name));
    input.insert("tool_input".into(), hook.get("tool_input").cloned().unwrap_or_else(|| json!({})));
    for key in ["cwd", "session_id", "tool_use_id", "transcript_path"] {
        if let Some(v) = hook.get(key).and_then(Value::as_str) {
            input.insert(key.into(), json!(v));
        }
    }
    Some(Value::Object(input))
}

fn query(addr: &str, token: Option<&str>, input: &Value) -> Result<Decision, String> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(TOTAL_TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let request_id = match input.get("tool_use_id").and_then(Value::as_str) {
            Some(id) => id.to_string(),
            None => format!("hook-{}-{millis}", std::process::id()),
        };
        let body = json!({
            "protocol_version": "jev-hub/0.1", "request_id": request_id,
            "capability": "tool.risk", "capability_version": "1", "input": input,
        });
        let mut req =
            client.post(format!("http://{addr}/v1/hub")).header("X-Jevalon-Client", client_name(input)).json(&body);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        let resp = req.send().await.map_err(|e| format!("daemon inalcanzable: {e}"))?;
        let http = resp.status();
        let reply: Value = resp.json().await.map_err(|_| format!("respuesta ilegible (HTTP {http})"))?;
        Ok(interpret(&reply))
    })
}

/// Nombre con que el daemon (y la TUI) reconocen al cliente: `claude-code/<proyecto>:<sesión>`,
/// siendo el proyecto la última carpeta de `cwd` y la sesión los cuatro primeros caracteres de su id.
/// Viaja en una cabecera HTTP, que solo admite ASCII visible: todo lo demás se torna `_`.
pub fn client_name(input: &Value) -> String {
    let field = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let ascii = |s: &str| s.chars().map(|c| if c.is_ascii_graphic() { c } else { '_' }).collect::<String>();
    let project = ascii(field("cwd").rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or("?"));
    let session = ascii(&field("session_id").chars().take(4).collect::<String>());
    if session.is_empty() { format!("claude-code/{project}") } else { format!("claude-code/{project}:{session}") }
}

/// Respuesta `jev-hub/0.1` a `Decision`.
pub fn interpret(reply: &Value) -> Decision {
    let text = |v: &Value| v.as_str().map(str::to_string);
    let Some(status) = reply.get("status").and_then(Value::as_str) else {
        return Decision::failure("respuesta sin estado");
    };
    let mut d = Decision { status: status.into(), ..Decision::default() };
    match status {
        "ok" => {
            let dec = &reply["decision"];
            d.verdict = text(&dec["verdict"]);
            d.source = text(&dec["source"]);
            d.reason = text(&dec["reason"]);
            d.probabilities = dec.get("probabilities").cloned();
        }
        "abstain" => d.reason = text(&reply["abstain"]["reason"]),
        _ => d.error = text(&reply["error"]["message"]).or_else(|| Some("fallo del hub".into())),
    }
    d
}

/// Traducción a la salida del hook. Jamás emite `allow`: solo endurece.
pub fn output(mode: Mode, d: &Decision) -> Option<String> {
    if mode == Mode::Shadow {
        return None;
    }
    let reason = d.reason.as_deref().unwrap_or("sin motivo");
    match (d.status.as_str(), d.verdict.as_deref()) {
        ("ok", Some("deny")) => Some(permission("deny", &format!("jevalon/toolgate: {reason}"))),
        ("ok", Some("ask")) => Some(permission("ask", &format!("jevalon/toolgate: {reason}"))),
        ("ok", Some("allow" | "passthrough")) => None,
        _ => {
            let why = d.error.as_deref().or(d.reason.as_deref()).unwrap_or(d.status.as_str());
            Some(permission("ask", &format!("jevalon no pudo decidir ({why})")))
        }
    }
}

fn permission(decision: &str, reason: &str) -> String {
    json!({ "hookSpecificOutput": {
        "hookEventName": "PreToolUse", "permissionDecision": decision, "permissionDecisionReason": reason,
    } })
    .to_string()
}

fn secret_patterns() -> &'static [(Regex, &'static str)] {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let table: [(&str, &str); 6] = [
            (r"Bearer\s+\S+", "[REDACTED]"),
            (r"sk-[A-Za-z0-9_-]{16,}", "[REDACTED]"),
            (r"gh[pousr]_[A-Za-z0-9]{20,}", "[REDACTED]"),
            (r"AKIA[0-9A-Z]{16}", "[REDACTED]"),
            (r"xox[baprs]-\S+", "[REDACTED]"),
            (r"(?i)((?:api[_-]?key|token|secret|password|passwd)\s*[=:]\s*)\S+", "${1}[REDACTED]"),
        ];
        table.iter().filter_map(|(re, rep)| Regex::new(re).ok().map(|re| (re, *rep))).collect()
    })
}

/// Tacha, en todas las cadenas, los secretos de forma conocida.
pub fn redact(value: &Value) -> Value {
    match value {
        Value::String(s) => {
            let mut out = s.clone();
            for (re, rep) in secret_patterns() {
                out = re.replace_all(&out, *rep).into_owned();
            }
            Value::String(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(redact).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), redact(v))).collect()),
        other => other.clone(),
    }
}

fn log_line(mode: Mode, hook: Option<&Value>, d: &Decision, latency_ms: u64) {
    let Some(dir) = jevalon_daemon::discovery::data_dir() else { return };
    let field = |k: &str| hook.and_then(|h| h.get(k)).cloned().unwrap_or(Value::Null);
    let line = json!({
        "ts": iso_now(), "mode": mode.as_str(), "session_id": field("session_id"),
        "tool_use_id": field("tool_use_id"), "cwd": field("cwd"), "tool_name": field("tool_name"),
        "tool_input": redact(&field("tool_input")), "status": d.status, "verdict": d.verdict,
        "source": d.source, "reason": d.reason.as_deref().map(|r| redact(&json!(r))),
        "probabilities": d.probabilities, "latency_ms": latency_ms, "error": d.error,
    });
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("shadow.jsonl")) {
        let _ = writeln!(f, "{line}");
    }
}

/// Instante actual en ISO 8601 (UTC, milisegundos).
fn iso_now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    iso(d.as_secs() as i64, d.subsec_millis())
}

fn iso(secs: i64, millis: u32) -> String {
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Días desde 1970 a fecha civil (algoritmo de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red(s: &str) -> String {
        redact(&json!(s)).as_str().unwrap().to_string()
    }

    #[test]
    fn names_the_client_by_project_and_session() {
        let input = json!({"cwd": "E:\\workspace\\personal\\jevalon\\", "session_id": "25fe1794-e06b"});
        assert_eq!(client_name(&input), "claude-code/jevalon:25fe");
        let name = client_name(&json!({"cwd": "/p/año nuevo", "session_id": "ab"}));
        assert_eq!(name, "claude-code/a_o_nuevo:ab");
        assert!(reqwest::header::HeaderValue::from_str(&name).unwrap().to_str().is_ok());
        assert_eq!(client_name(&json!({"cwd": "/home/a/web"})), "claude-code/web");
        assert_eq!(client_name(&json!({})), "claude-code/?");
    }

    #[test]
    fn redacts_known_secret_shapes() {
        assert_eq!(red("curl -H Authorization: Bearer abc.def x"), "curl -H Authorization: [REDACTED] x");
        assert_eq!(red("k sk-or-v1-abcdefghijklmnop1234 z"), "k [REDACTED] z");
        assert_eq!(red("sk-ant-api03-abcdefghijklmnop"), "[REDACTED]");
        assert_eq!(red("t ghp_abcdefghijklmnopqrstuvwx"), "t [REDACTED]");
        assert_eq!(red("AKIAABCDEFGHIJKLMNOP"), "[REDACTED]");
        assert_eq!(red("xoxb-123-abc"), "[REDACTED]");
    }

    #[test]
    fn redacts_value_but_keeps_key_name() {
        assert_eq!(red("export API_KEY=hunter2 && ls"), "export API_KEY=[REDACTED] && ls");
        assert_eq!(red("password: s3cret"), "password: [REDACTED]");
        assert_eq!(red("git status"), "git status");
    }

    #[test]
    fn redacts_nested_strings_only() {
        let v = json!({ "a": ["token=zzz", 3, true], "b": { "c": "ok" } });
        assert_eq!(redact(&v), json!({ "a": ["token=[REDACTED]", 3, true], "b": { "c": "ok" } }));
    }

    #[test]
    fn extracts_input_and_omits_absent_fields() {
        let hook = json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "cwd": "/x",
            "transcript_path": "/t.jsonl", "hook_event_name": "PreToolUse", "permission_mode": "default" });
        assert_eq!(
            extract_input(&hook).unwrap(),
            json!({ "tool_name": "Bash", "tool_input": { "command": "ls" }, "cwd": "/x", "transcript_path": "/t.jsonl" })
        );
        assert!(extract_input(&json!({ "tool_input": {} })).is_none());
        assert!(extract_input(&json!([1])).is_none());
    }

    fn ok(verdict: &str) -> Decision {
        interpret(
            &json!({ "status": "ok", "decision": { "verdict": verdict, "reason": "porque sí", "source": "model" } }),
        )
    }

    #[test]
    fn shadow_is_always_silent() {
        for d in [ok("deny"), ok("ask"), ok("allow"), Decision::failure("x")] {
            assert_eq!(output(Mode::Shadow, &d), None);
        }
    }

    #[test]
    fn enforce_denies_and_asks_but_never_allows() {
        let deny: Value = serde_json::from_str(&output(Mode::Enforce, &ok("deny")).unwrap()).unwrap();
        assert_eq!(deny["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(deny["hookSpecificOutput"]["hookEventName"], "PreToolUse");
        assert_eq!(deny["hookSpecificOutput"]["permissionDecisionReason"], "jevalon/toolgate: porque sí");
        let ask: Value = serde_json::from_str(&output(Mode::Enforce, &ok("ask")).unwrap()).unwrap();
        assert_eq!(ask["hookSpecificOutput"]["permissionDecision"], "ask");
        assert_eq!(output(Mode::Enforce, &ok("allow")), None);
        assert_eq!(output(Mode::Enforce, &ok("passthrough")), None);
    }

    #[test]
    fn enforce_asks_when_undecided() {
        let abstain = interpret(&json!({ "status": "abstain", "abstain": { "reason": "sin opinión" } }));
        let error = interpret(&json!({ "status": "error", "error": { "message": "caído" } }));
        let junk = interpret(&json!({ "nope": 1 }));
        for d in [abstain, error, junk, Decision::failure("sin daemon"), ok("rarísimo")] {
            let out: Value = serde_json::from_str(&output(Mode::Enforce, &d).unwrap()).unwrap();
            assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "ask");
        }
    }

    #[test]
    fn iso_formats_epoch_and_leap_day() {
        assert_eq!(iso(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_709_210_096, 5), "2024-02-29T12:34:56.005Z");
    }

    #[test]
    fn bad_stdin_never_panics() {
        // Sin `tool_name` no se llega a consultar al daemon, cualquiera que sea el entorno.
        assert_eq!(process(Mode::Shadow, "no es json", false), None);
        let out = process(Mode::Enforce, "no es json", false).unwrap();
        assert!(out.contains("\"ask\""));
    }
}
