use clap::{Parser, Subcommand};
use jevalon_daemon::config::{load, parse_dotenv};
use jevalon_tui::fx::FxMode;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(name = "jevalon", version, about = "Hub local de decisiones")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Dashboard de terminal.
    Tui {
        /// Alimenta la TUI con trazas ficticias en vez de conectarse al daemon.
        #[arg(long)]
        fake: bool,
        /// WebSocket de eventos del daemon.
        #[arg(long, default_value = "ws://127.0.0.1:8080/events")]
        url: String,
        /// Token del daemon, si exige autenticación.
        #[arg(long, env = "JEVALON_TOKEN", hide_env_values = true)]
        token: Option<String>,
        /// Efectos visuales: off, events o full.
        #[arg(long, env = "JEVALON_FX", default_value = "events")]
        fx: FxMode,
        /// Peticiones ficticias por segundo.
        #[arg(long, default_value_t = 2.0)]
        fake_rate: f64,
        /// Semilla del generador; sin ella, cada arranque es distinto.
        #[arg(long)]
        fake_seed: Option<u64>,
    },
    /// Daemon: proxy de System One, flujos de decisión y bus de eventos.
    Serve {
        /// Fichero de configuración; sin él, `JEVALON_CONFIG` o los valores por defecto.
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    match Cli::parse().cmd {
        Cmd::Tui { fake, url, token, fx, fake_rate, fake_seed } => tui(fake, url, token, fx, fake_rate, fake_seed),
        Cmd::Serve { config } => serve(config),
    }
}

/// `.env` del directorio actual, si existe; vacío si no.
fn read_dotenv() -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(".env").map(|text| parse_dotenv(&text)).unwrap_or_default()
}

fn tui(fake: bool, url: String, token: Option<String>, fx: FxMode, fake_rate: f64, fake_seed: Option<u64>) -> ExitCode {
    let result = if fake {
        let seed = fake_seed
            .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64));
        jevalon_tui::run::run(jevalon_tui::fake::spawn(fake_rate, seed), fx, "fake")
    } else {
        // El entorno del proceso ya lo lee clap; el `.env` solo rellena el hueco.
        let token = token.or_else(|| read_dotenv().remove("JEVALON_TOKEN"));
        jevalon_tui::run::run(jevalon_tui::live::spawn(url, token), fx, "live")
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(config: Option<PathBuf>) -> ExitCode {
    let dotenv = read_dotenv();
    let env = |key: &str| std::env::var(key).ok().or_else(|| dotenv.get(key).cloned());
    let cfg = match load(config.as_deref(), &env) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("configuración inválida: {e}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(jevalon_daemon::serve(cfg)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
