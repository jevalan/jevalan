//! Subcomando `jevalon lab`.

use crate::{LabAction, LabArgs, load_cfg};
use jevalon_lab::{Filter, Lab, LiveOpts, Mode, ask};
use std::process::ExitCode;

pub fn run(action: LabAction) -> ExitCode {
    // La pila de 1 MB del hilo principal en Windows no alcanza para los futuros del hub en depuración.
    let worker = std::thread::Builder::new().stack_size(32 << 20).spawn(move || run_inner(action));
    match worker.map(|w| w.join()) {
        Ok(Ok(code)) => code,
        _ => ExitCode::FAILURE,
    }
}

fn run_inner(action: LabAction) -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(async {
        match action {
            LabAction::Check(args) => check(&args),
            LabAction::Offline { capability, fixture, args } => offline(&args, Filter { capability, fixture }).await,
            LabAction::Record { capability, fixture, target, yes, args } => {
                let opts = LiveOpts { target, repeat: None, yes };
                live(&args, Mode::Record, Filter { capability, fixture }, opts).await
            }
            LabAction::Live { capability, fixture, target, repeat, yes, args } => {
                live(&args, Mode::Live, Filter { capability, fixture }, LiveOpts { target, repeat, yes }).await
            }
        }
    })
}

fn open(args: &LabArgs) -> Result<Lab, ExitCode> {
    // Sin configuración explícita, la del propio laboratorio: sus backends no llevan claves y bastan para offline.
    let own = args.lab_dir.join("config.yaml");
    let config =
        args.config.clone().or_else(|| (std::env::var_os("JEVALON_CONFIG").is_none() && own.is_file()).then_some(own));
    let cfg = load_cfg(config.as_deref())?;
    Lab::load(&args.lab_dir, &cfg).map_err(|problems| {
        problems.iter().for_each(|p| eprintln!("{p}"));
        ExitCode::FAILURE
    })
}

fn check(args: &LabArgs) -> ExitCode {
    let lab = match open(args) {
        Ok(lab) => lab,
        Err(code) => return code,
    };
    let problems = lab.check();
    problems.iter().for_each(|p| eprintln!("{p}"));
    if problems.is_empty() {
        println!("lab en orden: {} fixtures", lab.fixture_count());
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

async fn offline(args: &LabArgs, filter: Filter) -> ExitCode {
    let lab = match open(args) {
        Ok(lab) => lab,
        Err(code) => return code,
    };
    let problems = lab.check();
    if !problems.is_empty() {
        problems.iter().for_each(|p| eprintln!("{p}"));
        return ExitCode::FAILURE;
    }
    let out = lab.offline(&filter).await;
    println!("{}", out.report);
    match (&out.run_dir, &out.write_error) {
        (Some(dir), _) => println!("resultados en {}", dir.display()),
        (_, Some(e)) => eprintln!("no se pudo escribir runs/: {e}"),
        _ => {}
    }
    if out.failed || out.write_error.is_some() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

async fn live(args: &LabArgs, mode: Mode, filter: Filter, opts: LiveOpts) -> ExitCode {
    let lab = match open(args) {
        Ok(lab) => lab,
        Err(code) => return code,
    };
    let problems = lab.check();
    if !problems.is_empty() {
        problems.iter().for_each(|p| eprintln!("{p}"));
        return ExitCode::FAILURE;
    }
    let mut confirm = |message: &str| ask(message, &mut std::io::stdin().lock());
    let out = match lab.live(mode, &filter, &opts, &mut confirm).await {
        Ok(out) => out,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    println!("{}", out.report);
    match (&out.run_dir, &out.write_error) {
        (Some(dir), _) => println!("resultados en {}", dir.display()),
        (_, Some(e)) => eprintln!("no se pudo escribir: {e}"),
        _ => {}
    }
    // Una aserción rota es dato en live; falla la salida si se cortó por presupuesto o no se pudo escribir.
    if out.stopped || out.write_error.is_some() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
