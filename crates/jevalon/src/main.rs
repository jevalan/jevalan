use clap::{Parser, Subcommand};
use jevalon_tui::fx::FxMode;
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
        /// Alimenta la TUI con trazas ficticias (por ahora, la única fuente).
        #[arg(long)]
        fake: bool,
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
}

fn main() -> ExitCode {
    let Cli { cmd: Cmd::Tui { fake, fx, fake_rate, fake_seed } } = Cli::parse();
    if !fake {
        eprintln!("por ahora la única fuente es --fake");
        return ExitCode::from(2);
    }
    let seed =
        fake_seed.unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64));
    match jevalon_tui::run::run(jevalon_tui::fake::spawn(fake_rate, seed), fx) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
