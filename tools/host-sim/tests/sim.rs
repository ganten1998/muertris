//! The simulator's own rules, on small modules written in the WebAssembly text format.

use host_sim::{script, Sim, CALL_FUEL, GRIMOIRE_CALLS, KIT_CALLS};

fn module(wat: &str) -> Vec<u8> {
    wat::parse_str(wat).expect("the test's module parses")
}

/// A module that draws one 64 x 32 black rectangle at (10, 20) and asks to be drawn again in 50 ms.
const ONE_RECT: &str = r#"
(module
  (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
  (import "grimoire" "request_redraw" (func $redraw (param i32)))
  (memory (export "memory") 1)
  (func (export "app_draw") (param i32 i32 i32 i32)
    (call $fill (i32.const 10) (i32.const 20) (i32.const 64) (i32.const 32) (i32.const 0))
    (call $redraw (i32.const 50))))
"#;

#[test]
fn a_rectangle_is_drawn_and_charged() {
    let mut sim = Sim::load(&module(ONE_RECT), (200, 100)).unwrap();
    let r = sim.draw();
    assert_eq!(r.error, None);
    assert_eq!(r.commands, 1);
    // (two imports at 500, the rectangle's 2,048 pixels at 1 for 32, the module's own few instructions, and in the
    // first call the interpreter's work of making the function ready)
    assert!(r.fuel >= 500 + 500 + 64 && r.fuel < 2_000, "{}", r.fuel);
    let again = sim.draw();
    assert!(again.fuel >= 500 + 500 + 64 && again.fuel <= r.fuel, "{}", again.fuel);
    let c = &sim.state().canvas;
    assert_eq!((c.get(10, 20), c.get(73, 51), c.get(74, 51), c.get(9, 20)), (Some(0), Some(0), Some(255), Some(255)));
}

#[test]
fn a_redraw_is_held_to_100_ms_and_comes_due() {
    let mut sim = Sim::load(&module(ONE_RECT), (200, 100)).unwrap();
    sim.draw();
    assert_eq!(sim.state().redraw.map(|r| r.after), Some(100));
    sim.advance(99);
    assert!(!sim.redraw_due());
    sim.advance(1);
    assert!(sim.redraw_due());
    let log = script::run(&mut sim, "run 1000\n", std::path::Path::new("build/sim-test")).unwrap();
    // (the request due now at once, then one every 100 ms for the 1,000 ms)
    assert_eq!(log.len(), 11, "{log:#?}");
}

#[test]
fn every_import_links_with_its_signature() {
    let ty = |params: &str, result: char| {
        let p: Vec<&str> = params.chars().map(|c| if c == 'f' { "f32" } else { "i32" }).collect();
        let r = match result {
            'i' => " (result i32)",
            'l' => " (result i64)",
            _ => "",
        };
        format!("(param {}){r}", p.join(" "))
    };
    let mut imports = String::new();
    for (m, calls) in [("grimoire", &GRIMOIRE_CALLS[..]), ("grimoire_kit", &KIT_CALLS[..])] {
        for (k, &(name, params, result)) in calls.iter().enumerate() {
            imports.push_str(&format!("(import \"{m}\" \"{name}\" (func $f{m}{k} {}))\n", ty(params, result)));
        }
    }
    let wat = format!(
        "(module {imports} (memory (export \"memory\") 1) (func (export \"app_draw\") (param i32 i32 i32 i32)))"
    );
    let mut sim = Sim::load(&module(&wat), (100, 100)).unwrap();
    assert_eq!(sim.draw().error, None);
}

#[test]
fn a_kit_call_of_a_later_level_is_refused() {
    let wat = r#"(module (import "grimoire_kit" "sparkle" (func)) (memory (export "memory") 1))"#;
    let err = Sim::load(&module(wat), (100, 100)).err().unwrap();
    assert_eq!(err, "This app needs a newer Grimoire (grimoire_kit.sparkle).");
}

#[test]
fn a_call_past_its_budget_is_stopped() {
    let wat = r#"(module (memory (export "memory") 1)
      (func (export "app_draw") (param i32 i32 i32 i32) (loop $l (br $l))))"#;
    let mut sim = Sim::load(&module(wat), (100, 100)).unwrap();
    let r = sim.draw();
    assert!(r.error.is_some());
    assert_eq!(r.fuel, CALL_FUEL);
}

#[test]
fn the_built_app_draws_its_title_if_built() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/game_app.wasm");
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: {path} is not built (cargo build -p game-app --release --target wasm32-unknown-unknown)");
        return;
    };
    let mut sim = Sim::load(&bytes, (1860, 2480)).unwrap();
    assert_eq!(sim.status_bar().result, Some(0));
    let r = sim.draw();
    assert_eq!(r.error, None);
    assert!(sim.state().status.starts_with("screen=title"), "{}", sim.state().status);
}
