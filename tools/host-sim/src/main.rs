//! `host-sim run APP.wasm [SCRIPT] [--out DIR] [--size WxH]`
//!
//! Loads the app as Grimoire's app host does and runs a script against it (tools/host-sim/scripts/), or, with no
//! script, one drawing pass. Prints each call's fuel and commands; `--out` is where `png` lines (and the frame of a
//! run without a script) are written.

use std::path::PathBuf;
use std::process::ExitCode;

use host_sim::{script, Sim};

fn usage() -> ExitCode {
    eprintln!("usage: host-sim run APP.wasm [SCRIPT] [--out DIR] [--size WxH]");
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
    let mut size = (1860, 2480);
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
                    Some(s) => size = s,
                    None => return usage(),
                }
            }
            s if script_path.is_none() => script_path = Some(PathBuf::from(s)),
            _ => return usage(),
        }
    }
    let mut sim = match Sim::load(&bytes, size) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("host-sim: {e}");
            return ExitCode::FAILURE;
        }
    };
    let r = sim.status_bar();
    println!("app_status_bar -> {:?}", r.result);
    let text = match &script_path {
        Some(p) => match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("host-sim: {}: {e}", p.display());
                return ExitCode::FAILURE;
            }
        },
        None => "draw\npng frame.png\n".to_string(),
    };
    match script::run(&mut sim, &text, &out) {
        Ok(log) => {
            for l in log {
                println!("{l}");
            }
            println!("status: {}", sim.state().status);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("host-sim: {e}");
            ExitCode::FAILURE
        }
    }
}
