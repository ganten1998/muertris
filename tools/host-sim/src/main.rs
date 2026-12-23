//! `host-sim run APP.wasm [SCRIPT] [--out DIR] [--size WxH] [--status-bar] [--no-storage] [--keep-state]
//!                [--setting KEY=VALUE]... [--host-ms N] [--fuel-per-ms N] [--redraw-min N]
//!                [--keys-fast | --holds-clean]`
//! `host-sim imports APP.wasm`
//!
//! Loads the app as Grimoire's app host does, launches it and runs a script against it (tools/host-sim/scripts/),
//! or, with no script, shows its first frame. Prints every call with its fuel and commands and every refresh with
//! its mode, rectangle, start and wait, then a summary. `--out` is where `png` lines write (and the state file,
//! `state.bin`, which a run starts without unless `--keep-state`). `--host-ms` and `--fuel-per-ms` give the passes
//! a device's time (DESIGN.md 9): the host's own ms in a drawing pass before the app draws, and the fuel the
//! device runs a millisecond, so a call takes fuel / N ms and the app's clock moves through it. `--redraw-min` is
//! what the host answers for the kit's metric REDRAW_MIN (52) and so its floor for asked-for passes: 50 for the
//! Supernote port after Grimoire #542, 100 for a Kindle, under 50 for a computer's screen (its refresh: 8 at
//! 120 Hz); without it the host answers -1 and holds requests to 100 ms, as Grimoire before #542. `--keys-fast` is
//! Grimoire 2.5.0's loop, where a key's pass is refreshed Fast while the app animates and every pass waits for the
//! panel; `--holds-clean` one that also holds the clean while the app's next pass is due (Grimoire #651).

use std::path::PathBuf;
use std::process::ExitCode;

use host_sim::{script, Grimoire, Options, Sim};

fn usage() -> ExitCode {
    eprintln!(
        "usage: host-sim run APP.wasm [SCRIPT] [--out DIR] [--size WxH] [--status-bar] [--no-storage] [--keep-state] [--setting KEY=VALUE]... [--host-ms N] [--fuel-per-ms N] [--redraw-min N] [--keys-fast | --holds-clean]"
    );
    eprintln!("       host-sim imports APP.wasm");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { return usage() };
    let Some(wasm) = args.get(1) else { return usage() };
    let bytes = match std::fs::read(wasm) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("host-sim: {wasm}: {e}");
            return ExitCode::FAILURE;
        }
    };
    if cmd == "imports" {
        return match Sim::imports(&bytes) {
            Ok(list) => {
                for (m, n) in list {
                    println!("{m}.{n}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("host-sim: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if cmd != "run" {
        return usage();
    }
    let mut script_path = None;
    let mut out = PathBuf::from("build/sim");
    let mut opts = Options::new((1860, 2480));
    let mut keep_state = false;
    let mut rest = args[2..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--out" => match rest.next() {
                Some(d) => out = PathBuf::from(d),
                None => return usage(),
            },
            "--size" => {
                let parsed = rest.next().and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.parse().ok()?, h.parse().ok()?))
                });
                match parsed {
                    Some(s) => opts.size = s,
                    None => return usage(),
                }
            }
            "--host-ms" => match rest.next().and_then(|s| s.parse().ok()) {
                Some(n) => opts.host_ms = n,
                None => return usage(),
            },
            "--fuel-per-ms" => match rest.next().and_then(|s| s.parse().ok()) {
                Some(n) => opts.fuel_per_ms = n,
                None => return usage(),
            },
            "--redraw-min" => match rest.next().and_then(|s| s.parse().ok()) {
                Some(n) => opts.redraw_min = n,
                None => return usage(),
            },
            "--keys-fast" => opts.grimoire = Grimoire::KeysFast,
            "--holds-clean" => opts.grimoire = Grimoire::HoldsClean,
            "--status-bar" => opts.status_bar = true,
            "--no-storage" => opts.storage = false,
            "--keep-state" => keep_state = true,
            "--setting" => match rest.next().and_then(|s| s.split_once('=')) {
                Some((k, v)) => opts.settings.push((k.to_string(), v.to_string())),
                None => return usage(),
            },
            s if script_path.is_none() && !s.starts_with("--") => script_path = Some(PathBuf::from(s)),
            _ => return usage(),
        }
    }
    let state = out.join("state.bin");
    if !keep_state {
        let _ = std::fs::remove_file(&state);
    }
    opts.state_file = Some(state);
    let text = match &script_path {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("host-sim: {}: {e}", p.display());
                return ExitCode::FAILURE;
            }
        },
        None => "png frame.png\n".to_string(),
    };
    let mut sim = match Sim::load_with(&bytes, opts) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("host-sim: {e}");
            return ExitCode::FAILURE;
        }
    };
    sim.launch();
    let result = script::run(&mut sim, &text, &out);
    let log = match &result {
        Ok(log) => log.clone(),
        Err(_) => sim.events.iter().map(|e| e.to_string()).collect(),
    };
    for l in log {
        println!("{l}");
    }
    for l in script::summary(&sim) {
        println!("{l}");
    }
    match result {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("host-sim: {e}");
            ExitCode::FAILURE
        }
    }
}
