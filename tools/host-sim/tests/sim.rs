//! The simulator's own rules, on small modules written in the WebAssembly text format: each import's charge
//! against a sum worked by hand, the limits of a call, the redraw rule, and the host's refreshes (chained and
//! rested passes, the clean after the pause, the 30th Ui, a refresh queued behind another).

use host_sim::{script, Event, Grimoire, Mode, Options, Refresh, Sim, CALL_FUEL, GRIMOIRE_CALLS, KIT_CALLS};

const SIZE: (i32, i32) = (1860, 2480);

/// Where the tests' frames go (the repository's build/, which git does not track).
fn out() -> &'static std::path::Path {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"))
}

fn module(wat: &str) -> Vec<u8> {
    wat::parse_str(wat).unwrap_or_else(|e| panic!("the test's module parses: {e}\n{wat}"))
}

/// The import of `module`.`name`, as `$module.name`, with its signature from the tables.
fn import(m: &str, name: &str) -> String {
    let table: &[(&str, &str, char)] = if m == "grimoire" { &GRIMOIRE_CALLS } else { &KIT_CALLS };
    let &(_, params, result) = table.iter().find(|c| c.0 == name).unwrap_or_else(|| panic!("{m}.{name}"));
    let p: Vec<&str> = params.chars().map(|c| if c == 'f' { "f32" } else { "i32" }).collect();
    let r = match result {
        'i' => " (result i32)",
        'l' => " (result i64)",
        _ => "",
    };
    format!("(import \"{m}\" \"{name}\" (func ${m}.{name} (param {}){r}))", p.join(" "))
}

/// A call of `module`.`name` with `args` (numbers, by the import's types), its result dropped.
fn call(m: &str, name: &str, args: &str) -> String {
    let table: &[(&str, &str, char)] = if m == "grimoire" { &GRIMOIRE_CALLS } else { &KIT_CALLS };
    let &(_, params, result) = table.iter().find(|c| c.0 == name).unwrap();
    let args: Vec<&str> = args.split_whitespace().collect();
    assert_eq!(args.len(), params.len(), "{m}.{name} takes {} arguments", params.len());
    let a: Vec<String> = params
        .chars()
        .zip(args)
        .map(|(t, v)| format!("({}.const {v})", if t == 'f' { "f32" } else { "i32" }))
        .collect();
    let c = format!("(call ${m}.{name} {})", a.join(" "));
    if result == 'v' {
        c
    } else {
        format!("(drop {c})")
    }
}

/// A module that draws with `body` in every pass, its texts at 1024 (2,048 bytes of 'x').
fn drawing_module(imports: &[(&str, &str)], body: &str) -> Vec<u8> {
    let imports: String = imports.iter().map(|(m, n)| import(m, n)).collect::<Vec<_>>().join("\n");
    let text = "x".repeat(2048);
    module(&format!(
        r#"(module {imports}
          (memory (export "memory") 8)
          (data (i32.const 1024) "{text}")
          (data (i32.const 512) "grid")
          (func (export "app_draw") (param i32 i32 i32 i32) {body}))"#
    ))
}

/// The fuel of a drawing pass of the module, after the launch's (whose first call also makes the function ready).
fn pass_fuel(bytes: &[u8]) -> u64 {
    let mut sim = Sim::load(bytes, SIZE).unwrap();
    sim.launch();
    let r = sim.draw();
    assert_eq!(r.error, None);
    r.fuel
}

/// What one call of `module`.`name` with `args` is charged beyond one with `zero`: the same instructions, other
/// numbers, so the difference is the host's charge alone.
fn charge(m: &str, name: &str, args: &str, zero: &str) -> u64 {
    let real = pass_fuel(&drawing_module(&[(m, name)], &call(m, name, args)));
    let none = pass_fuel(&drawing_module(&[(m, name)], &call(m, name, zero)));
    real - none
}

// ---- the charges ----

#[test]
fn every_import_pays_500_first() {
    for (m, name) in [("grimoire", "screen_width"), ("grimoire", "theme"), ("grimoire_kit", "level")] {
        let once = pass_fuel(&drawing_module(&[(m, name)], &call(m, name, "")));
        let twice = pass_fuel(&drawing_module(&[(m, name)], &[call(m, name, ""), call(m, name, "")].concat()));
        // (and the call's own two instructions, a call and a drop)
        assert!((500..=504).contains(&(twice - once)), "{m}.{name}: {}", twice - once);
    }
    // The calls that ask the system pay 20,000 more.
    let plain = pass_fuel(&drawing_module(&[("grimoire", "wifi_connected")], &call("grimoire", "wifi_connected", "")));
    let asked =
        pass_fuel(&drawing_module(&[("grimoire", "battery_percent")], &call("grimoire", "battery_percent", "")));
    assert_eq!(asked - plain, 20_000);
}

#[test]
fn shapes_are_paid_by_their_pixels_in_the_body_and_their_edges() {
    let out = "5000 5000";
    // 64 x 32: 2,048 pixels, 1 for every 32.
    assert_eq!(charge("grimoire", "fill_rect", "10 20 64 32 0", &format!("{out} 64 32 0")), 64);
    assert_eq!(charge("grimoire", "outline_rect", "10 20 64 32 3 0", &format!("{out} 64 32 3 0")), 64);
    // Half of a 64 x 64 square off the body's left: 2,048 of its pixels are in it.
    assert_eq!(charge("grimoire", "fill_rect", "-32 0 64 64 0", &format!("{out} 64 64 0")), 64);
    // A round rectangle 200 x 100 with a radius of 30 and an outline 4 thick: 625 by area, and 2 for each pixel
    // within 32 (the radius and 2) of its sides: 100 rows of 64.
    assert_eq!(
        charge("grimoire", "round_rect", "0 0 200 100 30 0 0 4", &format!("{out} 200 100 30 0 0 4")),
        625 + 12_800
    );
    // A surface 200 x 100, not filled, outline 4: a frame within 32 of its sides, and one within 36.
    assert_eq!(
        charge("grimoire", "surface", "0 0 200 100 0 4", &format!("{out} 200 100 0 4")),
        (625 + 12_800) + (625 + 14_400)
    );
    assert_eq!(charge("grimoire", "card", "0 0 200 100 0", &format!("{out} 200 100 0")), 625 + 12_800);
    // A level line 100 long, 2 wide: 5 rows of 16 and 2 for each of 105 pixels.
    assert_eq!(charge("grimoire", "line", "10 10 110 10 2 0", "5000 5000 5100 5000 2 0"), 5 * (16 + 105 * 2));
    assert_eq!(charge("grimoire_kit", "line", "10 10 110 10 2 0", "5000 5000 5100 5000 2 0"), 5 * (16 + 105 * 2));
    assert_eq!(charge("grimoire_kit", "fill", "0 0 500 100 0", "5000 0 500 100 0"), 50_000 / 32);
    // A kit frame 500 x 100, outline 6: within 18 (6 and 2, over the radius of 16) of its sides.
    assert_eq!(charge("grimoire_kit", "frame", "0 0 500 100 0 0 6", "5000 0 500 100 0 0 6"), 1_562 + 100 * 36 * 2);
    // A card's standard height (118) and a divider's room (10).
    assert_eq!(charge("grimoire_kit", "card", "0 0 500 0 0", "5000 0 500 0 0"), 500 * 118 / 32 + 118 * 64 * 2);
    assert_eq!(charge("grimoire_kit", "divider", "0 0 500", "5000 0 500"), 500 * 10 / 32);
}

#[test]
fn texts_are_paid_by_their_bytes_height_and_face() {
    let text = |face: i32, w: i32, len: i32| format!("0 0 {w} 60 1024 {len} 44000 {face} 0 0");
    // 10 bytes 44 px high: 10 x 44 x 32.
    assert_eq!(charge("grimoire", "text", &text(0, 1000, 10), &text(0, 1000, 0)), 14_080);
    // In the bold face, the cube of the height over 128 more for each byte.
    assert_eq!(charge("grimoire", "text", &text(1, 1000, 10), &text(1, 1000, 0)), 14_080 + 10 * 44 * 44 * 44 / 128);
    // Wider than its room (330 px in 100): cut short, 16 for the square of its bytes.
    assert_eq!(charge("grimoire", "text", &text(0, 100, 10), &text(0, 100, 0)), 14_080 + 1_600);
    // 400 px high: 5 x 400 x 400 / 2 (APPS.md's clock).
    assert_eq!(charge("grimoire", "text_at", "0 400 1024 5 400000 0 0", "0 400 1024 0 400000 0 0"), 400_000);
    assert_eq!(charge("grimoire", "text_width", "1024 10 44000 0", "1024 0 44000 0"), 320);
    // The kit's roles: BODY, LABEL (bold), and a text cut, broken into lines or fitted.
    let kit = |w: i32, len: i32, role: i32, flags: i32| format!("0 0 {w} 0 1024 {len} {role} {flags}");
    assert_eq!(charge("grimoire_kit", "text", &kit(1000, 10, 0, 0), &kit(1000, 0, 0, 0)), 14_080);
    assert_eq!(charge("grimoire_kit", "text", &kit(1000, 10, 2, 0), &kit(1000, 0, 2, 0)), 14_080 + 6_655);
    assert_eq!(charge("grimoire_kit", "text", &kit(100, 10, 0, 0), &kit(100, 0, 0, 0)), 14_080 + 1_600);
    assert_eq!(charge("grimoire_kit", "text", &kit(1000, 10, 0, 4), &kit(1000, 0, 0, 4)), 14_080 + 10 * 384);
    assert_eq!(charge("grimoire_kit", "text", &kit(1000, 10, 0, 8), &kit(1000, 0, 0, 8)), 14_080 + 16 * 100);
    assert_eq!(
        charge("grimoire_kit", "text_lines", "0 0 1000 0 1024 10 0 0 0", "0 0 1000 0 1024 0 0 0 0"),
        14_080 + 3_840
    );
    assert_eq!(charge("grimoire_kit", "measure_width", "1024 10 0", "1024 0 0"), 320);
    assert_eq!(charge("grimoire_kit", "measure_height", "1024 10 0 1000", "1024 0 0 1000"), 10_240);
    // A pager's two arrows (each three frames 130 x 90 and an icon as tall) and its count "1/3" in the fixed face.
    let arrow = 3 * (130 * 90 / 32 + 90 * 64 * 2) + 90 * 90 * 2;
    assert_eq!(charge("grimoire_kit", "pager", "0 1 0 0 1000 0 3", "0 1 0 0 1000 0 1"), 2 * arrow + 3 * 34 * 32);
}

#[test]
fn elements_are_paid_by_their_frames_icons_and_labels() {
    // APPS.md: a key of 160 x 160 with a label of 3 bytes, 69,092 with the fixed charge.
    assert_eq!(charge("grimoire", "button", "0 0 160 160 1024 3 0 0 0", "5000 0 160 160 1024 0 0 0 0") + 500, 69_092);
    assert_eq!(
        charge("grimoire_kit", "button", "1 0 0 160 160 1024 3 0 0 0", "1 5000 0 160 160 1024 0 0 0 0") + 500,
        69_092
    );
    // APPS.md: a row 1,740 x 120 with an icon ("grid", 4 bytes at 4), a switch and a label of 20 bytes.
    let row = (1_740 * 120 / 32 + 120 * 64 * 2) + 16 + 8_192 + 30_000 + (20 * 48 * 32 + 16 * 400);
    assert_eq!(charge("grimoire", "row", "60 0 1740 120 512 4 1024 20 0 1", "5000 0 1740 120 512 0 1024 0 0 -1"), row);
    assert_eq!(
        charge("grimoire_kit", "row", "1 60 0 1740 120 512 4 1024 20 0 1", "1 5000 0 1740 120 512 0 1024 0 0 -1"),
        row
    );
    // A chip 300 x 88: two frames worked out within 76 (half its height and 32) of its sides; a label of 5 bytes
    // on one line.
    let chip = 2 * (300 * 88 / 32 + 88 * 152 * 2) + (5 * 48 * 32 + 16 * 25);
    assert_eq!(charge("grimoire", "chip", "0 0 300 88 1024 5 0", "5000 0 300 88 1024 0 0"), chip);
    assert_eq!(charge("grimoire_kit", "chip", "1 0 0 300 88 1024 5 0", "1 5000 0 300 88 1024 0 0"), chip);
    // A select 400 x 88 with a caption of 3 bytes and a value of 4 (its chevron, 8,192, in both).
    let select = 2 * (400 * 88 / 32 + 88 * 152 * 2) + (3 * 48 * 32 + 16 * 9) + (4 * 48 * 32 + 16 * 16);
    assert_eq!(charge("grimoire", "select", "0 0 400 88 1024 3 1024 4", "5000 0 400 88 1024 0 1024 0"), select);
    assert_eq!(charge("grimoire_kit", "select", "1 0 0 400 88 1024 3 1024 4", "1 5000 0 400 88 1024 0 1024 0"), select);
    // A field 400 x 112 with an icon as tall, a text of 3 bytes and a hint of 4 (its clear mark in both).
    let field =
        2 * (400 * 112 / 32 + 112 * 176 * 2) + 16 + 112 * 112 * 2 + (3 * 48 * 32 + 16 * 9) + (4 * 48 * 32 + 16 * 16);
    assert_eq!(
        charge(
            "grimoire_kit",
            "field",
            "1 0 0 400 112 512 4 1024 3 1024 4 0",
            "1 5000 0 400 112 512 0 1024 0 1024 0 0"
        ),
        field
    );
    assert_eq!(
        charge("grimoire", "text_field", "0 0 400 112 512 4 1024 3 1024 4", "5000 0 400 112 512 0 1024 0 1024 0"),
        field
    );
    // A checkbox 500 x 90 with a label of 6 bytes (its box and mark, of one size, in both).
    assert_eq!(
        charge("grimoire_kit", "checkbox", "1 0 0 500 90 1024 6 1", "1 5000 0 500 90 1024 0 1"),
        500 * 90 / 32 + (6 * 48 * 32 + 16 * 36)
    );
    // An icon of 96 px: its name's 4 bytes and 96 x 96 x 2 (against one of 1 px, 2).
    assert_eq!(charge("grimoire", "icon", "512 4 0 0 96 96 0", "512 0 0 0 1 1 0"), 16 + 18_432 - 2);
    assert_eq!(charge("grimoire_kit", "icon", "0 0 96 96 512 4 0", "0 0 1 1 512 0 0"), 16 + 18_432 - 2);
    // An icon button 96 x 96: three frames, its name (its icon, as large as it, in both).
    assert_eq!(
        charge("grimoire_kit", "icon_button", "1 0 0 96 96 512 4 0", "1 5000 0 96 96 512 0 0"),
        3 * (288 + 12_288) + 16
    );
    // A tile 300 x 300 (two frames, its icon as large as it in both) and a floating button 120 x 120 (its icon half
    // as large, in both).
    assert_eq!(
        charge("grimoire", "app_tile", "0 0 300 300 512 4 1024 5 0", "5000 0 300 300 512 0 1024 0 0"),
        2 * (300 * 300 / 32 + 300 * 64 * 2) + 16 + (5 * 48 * 32 + 16 * 25)
    );
    assert_eq!(
        charge("grimoire", "fab", "0 0 120 120 512 4", "5000 0 120 120 512 0"),
        (120 * 120 / 32 + 120 * 120 * 2) + 16
    );
}

#[test]
fn bytes_moved_are_paid_by_their_number() {
    // The state, 4,096 bytes each way: 1 for every 4.
    let set = charge("grimoire", "state_set", "1024 2048", "1024 0");
    assert_eq!(set, 512);
    let bytes = drawing_module(&[("grimoire", "state_get")], &call("grimoire", "state_get", "4096 4096"));
    let mut sim = Sim::load(&bytes, SIZE).unwrap();
    sim.state_mut().state = vec![7; 4096];
    sim.launch();
    let full = sim.draw().fuel;
    sim.state_mut().state.clear();
    assert_eq!(full - sim.draw().fuel, 1_024);
    // A status line and a toast: 4 a byte. A setting: its key's bytes and its value's, 4 a byte.
    assert_eq!(charge("grimoire", "status", "1024 10", "1024 0"), 40);
    assert_eq!(charge("grimoire", "toast", "1024 10 2000", "1024 0 2000"), 40);
    let setting = drawing_module(&[("grimoire", "setting")], &call("grimoire", "setting", "1024 5 4096 16"));
    let mut opts = Options::new(SIZE);
    opts.settings.push(("xxxxx".into(), "fast".into()));
    let mut sim = Sim::load_with(&setting, opts).unwrap();
    sim.launch();
    let with = sim.draw().fuel;
    sim.state_mut().settings.clear();
    assert_eq!(with - sim.draw().fuel, 4 * 4);
    assert_eq!(sim.read_memory(4096, 4).unwrap(), b"fast");
    // The version, 4 a byte written.
    assert_eq!(charge("grimoire_kit", "version", "4096 64", "4096 0"), 4 * host_sim::imports::VERSION.len() as u64);
}

// ---- the limits of a call ----

/// A module whose pass runs `body` `n` times in a loop.
fn looping(imports: &[(&str, &str)], n: u32, body: &str) -> Vec<u8> {
    drawing_module(
        imports,
        &format!(
            "(local $k i32) (block $done (loop $again
               (br_if $done (i32.ge_u (local.get $k) (i32.const {n})))
               {body}
               (local.set $k (i32.add (local.get $k) (i32.const 1)))
               (br $again)))"
        ),
    )
}

fn launched(bytes: &[u8]) -> Sim {
    let mut sim = Sim::load(bytes, SIZE).unwrap();
    sim.launch();
    sim
}

#[test]
fn a_call_past_its_budget_is_stopped() {
    let wat = r#"(module (memory (export "memory") 1)
      (func (export "app_draw") (param i32 i32 i32 i32) (loop $l (br $l))))"#;
    let mut sim = Sim::load(&module(wat), (100, 100)).unwrap();
    let r = sim.launch();
    assert_eq!(r.fuel, CALL_FUEL);
    assert!(r.error.as_deref().is_some_and(|e| e.contains("used up its budget")), "{r}");
    assert!(!sim.is_open());
    // (a charge the budget cannot pay ends the call the same way)
    let sim = launched(&looping(
        &[("grimoire", "text_at")],
        1_000_000,
        &call("grimoire", "text_at", "0 400 1024 1000 768000 1 0"),
    ));
    let r = sim.calls().find(|c| c.export == "app_draw").unwrap();
    assert_eq!(r.fuel, CALL_FUEL);
    assert!(!sim.is_open());
}

#[test]
fn a_call_past_a_limit_is_stopped() {
    let stopped = |bytes: Vec<u8>| launched(&bytes).calls().find(|c| c.export == "app_draw").unwrap().error.clone();
    let clip = call("grimoire", "clip_clear", "");
    assert_eq!(stopped(looping(&[("grimoire", "clip_clear")], 4_096, &clip)), None);
    assert_eq!(
        stopped(looping(&[("grimoire", "clip_clear")], 4_097, &clip)).as_deref(),
        Some("went past a limit: the drawing commands of a call (4096)")
    );
    let hit = call("grimoire_kit", "hit", "1 0 0 10 10");
    assert_eq!(stopped(looping(&[("grimoire_kit", "hit")], 512, &hit)), None);
    assert_eq!(
        stopped(looping(&[("grimoire_kit", "hit")], 513, &hit)).as_deref(),
        Some("went past a limit: the hit regions of a call (512)")
    );
    // (a hit given no id is no region)
    assert_eq!(stopped(looping(&[("grimoire_kit", "hit")], 600, &call("grimoire_kit", "hit", "-1 0 0 10 10"))), None);
    let one = |len: i32| {
        drawing_module(&[("grimoire", "text_width")], &call("grimoire", "text_width", &format!("1024 {len} 44000 0")))
    };
    assert_eq!(stopped(one(1_024)), None);
    assert_eq!(stopped(one(1_025)).as_deref(), Some("went past a limit: the bytes of one text (1024)"));
    let width = call("grimoire", "text_width", "1024 1024 44000 0");
    assert_eq!(stopped(looping(&[("grimoire", "text_width")], 64, &width)), None);
    assert_eq!(
        stopped(looping(&[("grimoire", "text_width")], 65, &width)).as_deref(),
        Some("went past a limit: the bytes of the texts of a call (65536)")
    );
    let status =
        |len: i32| drawing_module(&[("grimoire", "status")], &call("grimoire", "status", &format!("1024 {len}")));
    assert_eq!(stopped(status(256)), None);
    assert_eq!(stopped(status(257)).as_deref(), Some("went past a limit: the bytes of the status line (256)"));
    // The state moved in a call: 4 MiB, sixteen times the state.
    let get = call("grimoire", "state_get", "0 262144");
    let state_get = |n: u32| {
        let mut sim = Sim::load(&looping(&[("grimoire", "state_get")], n, &get), SIZE).unwrap();
        sim.state_mut().state = vec![1; 256 * 1024];
        sim.launch().error
    };
    assert_eq!(state_get(16), None);
    assert_eq!(state_get(17).as_deref(), Some("went past a limit: the bytes of state moved in a call (4194304)"));
}

#[test]
fn a_script_fails_past_half_the_budget_or_2500_commands() {
    let clip = call("grimoire", "clip_clear", "");
    let mut sim = launched(&looping(&[("grimoire", "clip_clear")], 2_500, &clip));
    assert!(script::run(&mut sim, "draw\n", out()).is_ok());
    let mut sim = Sim::load(&looping(&[("grimoire", "clip_clear")], 2_501, &clip), SIZE).unwrap();
    sim.launch();
    let err = script::run(&mut sim, "draw\n", out()).unwrap_err();
    assert!(err.contains("2501 commands"), "{err}");
    // A pass of about three quarters of the budget, by the fuel a shorter one takes.
    let spin = |n: u32| looping(&[], n, "(nop)");
    let per = pass_fuel(&spin(100_000)) / 100_000;
    let mut sim = launched(&spin((CALL_FUEL * 3 / 4 / per.max(1)) as u32));
    let err = script::run(&mut sim, "draw\n", out()).unwrap_err();
    assert!(err.contains("over half"), "{err}");
}

// ---- the redraw rule and the host's refreshes ----

/// A module that moves a 10 x 10 square 20 px right in each pass up to its `moves`th, and asks for a pass
/// `delay` ms later in each pass before its `passes`th. Its KEY events change nothing but ask for a pass.
fn animation(moves: i32, passes: i32, delay: i32) -> Vec<u8> {
    module(&format!(
        r#"(module
          (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
          (import "grimoire" "request_redraw" (func $redraw (param i32)))
          (memory (export "memory") 1)
          (global $n (mut i32) (i32.const 0))
          (func (export "app_draw") (param i32 i32 i32 i32)
            (global.set $n (i32.add (global.get $n) (i32.const 1)))
            (call $fill
              (i32.mul (select (global.get $n) (i32.const {moves}) (i32.lt_s (global.get $n) (i32.const {moves}))) (i32.const 20))
              (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))
            (if (i32.lt_s (global.get $n) (i32.const {passes})) (then (call $redraw (i32.const {delay})))))
          (func (export "kit_event") (param i32 i32 i32 i32 i32) (result i32)
            (call $redraw (i32.const {delay}))
            (i32.const 0)))"#
    ))
}

fn refreshes(sim: &Sim) -> Vec<Refresh> {
    sim.refreshes().copied().collect()
}

fn modes(sim: &Sim) -> Vec<(Mode, u64)> {
    sim.refreshes().map(|r| (r.mode, r.sent)).collect()
}

#[test]
fn a_redraw_is_held_to_100_ms_one_stands_and_the_soonest() {
    let mut sim = launched(&animation(100, 100, 50));
    // (asked for 50 at the launch, held to 100)
    assert_eq!(sim.redraw().map(|r| (r.asked, r.after)), Some((0, 100)));
    sim.advance(99);
    assert!(!sim.redraw_due());
    sim.advance(1);
    assert!(sim.redraw_due());
    // A later ask does not put an earlier request off; a sooner one takes its place.
    let wat = |first: i32, second: i32| {
        drawing_module(
            &[("grimoire", "request_redraw")],
            &[
                call("grimoire", "request_redraw", &first.to_string()),
                call("grimoire", "request_redraw", &second.to_string()),
            ]
            .concat(),
        )
    };
    assert_eq!(launched(&wat(500, 200)).redraw().map(|r| r.after), Some(200));
    assert_eq!(launched(&wat(200, 500)).redraw().map(|r| r.after), Some(200));
    assert_eq!(launched(&wat(100_000_000, 100_000_000)).redraw().map(|r| r.after), Some(86_400_000));
    // A pass answers a request whose time has come, whatever brought it; one not yet due stands.
    let mut sim = launched(&wat(300, 300));
    sim.advance(100);
    sim.draw();
    assert_eq!(sim.redraw().map(|r| r.asked), Some(0));
    sim.advance(200);
    sim.draw();
    assert_eq!(sim.redraw().map(|r| r.asked), Some(300));
}

/// A host whose floor is 50 (`--redraw-min 50`: the Supernote port after Grimoire #542) answers the kit's metric
/// REDRAW_MIN (52) with 50 and holds a request to 50 ms, not 100. Asked 50 ms ahead, a pass comes at the first tick
/// at or after that, the second of the loop's 30 ms waits: every 60 ms, chained, so Fast. A host without the
/// option answers -1 and holds the request to 100 ms (a pass every 120 ms); one that answers 100 does the same. One
/// that answers 30, a computer's screen, takes the request as asked.
#[test]
fn a_host_whose_floor_is_50_brings_a_pass_asked_50_ahead_every_60_ms() {
    let asks = module(
        r#"(module
          (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
          (import "grimoire" "request_redraw" (func $redraw (param i32)))
          (import "grimoire_kit" "metric" (func $metric (param i32) (result i32)))
          (memory (export "memory") 1)
          (global $n (mut i32) (i32.const 0))
          (func (export "app_draw") (param i32 i32 i32 i32)
            (global.set $n (i32.add (global.get $n) (i32.const 1)))
            (i32.store (i32.const 0) (call $metric (i32.const 52)))
            (call $redraw (i32.const 50))
            (call $fill (i32.mul (i32.rem_u (global.get $n) (i32.const 50)) (i32.const 20))
              (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))))"#,
    );
    for (redraw_min, after, every) in [(50, 50u32, 60u64), (-1, 100, 120), (100, 100, 120), (30, 50, 60)] {
        let opts = Options { redraw_min, ..Options::new(SIZE) };
        let mut sim = Sim::load_with(&asks, opts).unwrap();
        sim.launch();
        let answer = i32::from_le_bytes(sim.read_memory(0, 4).unwrap().try_into().unwrap());
        assert_eq!(answer, redraw_min, "the metric answers the host's option");
        assert_eq!(sim.redraw().map(|r| r.after), Some(after), "host {redraw_min}");
        sim.run(1_000);
        let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).collect();
        let want: Vec<u64> = (0..=1_000 / every).map(|k| k * every).collect();
        assert_eq!(at, want, "host {redraw_min}");
        // (after the launch's Full and the first pass's Ui, as a chain starts, every refresh Fast)
        let modes: Vec<Mode> = sim.refreshes().skip(2).map(|r| r.mode).collect();
        assert!(!modes.is_empty() && modes.iter().all(|&m| m == Mode::Fast), "host {redraw_min}: {modes:?}");
    }
    assert_eq!(
        [50, 75, 100, -1, 0, 3, 4, 8, 49, 101].map(host_sim::redraw_floor),
        [50, 75, 100, 100, 100, 100, 4, 8, 49, 100]
    );
}

/// `expect gaps <MS` and `expect paced MS` read the drawing passes since the mark: their times, and what each says
/// it sent on its status line.
#[test]
fn a_script_holds_the_gaps_between_passes_and_the_pace_of_each_part() {
    let bytes = module(
        r#"(module
          (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
          (import "grimoire" "request_redraw" (func $redraw (param i32)))
          (import "grimoire" "status" (func $status (param i32 i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "sent=board")
          (global $n (mut i32) (i32.const 0))
          (func (export "app_draw") (param i32 i32 i32 i32)
            (global.set $n (i32.add (global.get $n) (i32.const 1)))
            (call $redraw (i32.const 50))
            (call $status (i32.const 0) (i32.const 10))
            (call $fill (i32.mul (global.get $n) (i32.const 20)) (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))))"#,
    );
    let run = |script: &str| {
        let mut sim = Sim::load_with(&bytes, Options { redraw_min: 50, ..Options::new(SIZE) }).unwrap();
        sim.launch();
        script::run(&mut sim, script, out())
    };
    assert!(run("mark\nrun 600\nexpect gaps <150\nexpect gaps <61\nexpect paced 50\nexpect paced 60\n").is_ok());
    let err = run("mark\nrun 600\nexpect gaps <60\n").unwrap_err();
    assert!(err.contains("came 60 ms after the one before"), "{err}");
    let err = run("mark\nrun 600\nexpect paced 61\n").unwrap_err();
    assert!(err.contains("board went at 60 and again at 120"), "{err}");
    let err = run("expect gaps 150\n").unwrap_err();
    assert!(err.contains("<MS"), "{err}");
}

#[test]
fn requested_passes_come_on_the_loop_s_ticks() {
    // Asked 100 ms ahead, a pass comes at the first tick after: every 120 ms with the loop's 30 ms wait.
    let mut sim = launched(&animation(100, 100, 100));
    sim.run(1_000);
    let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).collect();
    assert_eq!(at, [0, 120, 240, 360, 480, 600, 720, 840, 960]);
}

/// A module whose pass spends `spin` turns of a loop (its fuel, so its time on a slow device) and moves a square,
/// asking for the next pass in 100 ms before the loop (`early`) or after it.
fn busy(early: bool, spin: u32) -> Vec<u8> {
    busy_asking(100, early, spin)
}

/// `busy`, asking for the next pass in `frame` ms.
fn busy_asking(frame: u32, early: bool, spin: u32) -> Vec<u8> {
    let ask = format!("(call $redraw (i32.const {frame}))");
    let (before, after) = if early { (ask.as_str(), "") } else { ("", ask.as_str()) };
    module(&format!(
        r#"(module
          (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
          (import "grimoire" "request_redraw" (func $redraw (param i32)))
          (import "grimoire_kit" "clock_ms" (func $clock (result i64)))
          (memory (export "memory") 1)
          (global $n (mut i32) (i32.const 0))
          (func (export "app_draw") (param i32 i32 i32 i32) (local $k i32)
            (global.set $n (i32.add (global.get $n) (i32.const 1)))
            {before}
            (block $done (loop $again
              (br_if $done (i32.ge_u (local.get $k) (i32.const {spin})))
              (local.set $k (i32.add (local.get $k) (i32.const 1)))
              (br $again)))
            (i32.store (i32.const 0) (i32.wrap_i64 (call $clock)))
            (call $fill (i32.mul (i32.rem_u (global.get $n) (i32.const 50)) (i32.const 20))
              (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))
            {after}))"#
    ))
}

/// The device's speed (`--host-ms`, `--fuel-per-ms`): a pass takes the host's time before the app draws and its
/// fuel's time, the app's clock moves through the call, and a request is stamped when it is made. Asked at the
/// end of a 45 ms pass, the next pass comes more than 150 ms after the tick before it, is not chained, and
/// is refreshed Ui (every 30th a Full); asked at its start, every pass stays Fast (DESIGN.md 8.5 rule 1).
#[test]
fn a_pass_takes_the_device_s_time_and_a_late_request_loses_the_chain() {
    const SPIN: u32 = 200_000;
    let fuel = pass_fuel(&busy(true, SPIN));
    // (a device that runs this pass in 40 ms, after 5 ms of its own)
    let per_ms = fuel / 40;
    let run = |early: bool| {
        let opts = Options { host_ms: 5, fuel_per_ms: per_ms, ..Options::new(SIZE) };
        let mut sim = Sim::load_with(&busy(early, SPIN), opts).unwrap();
        sim.launch();
        sim.run(6_000);
        let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).collect();
        let gaps: Vec<u64> = at.windows(2).skip(3).map(|w| w[1] - w[0]).collect();
        let late: Vec<Mode> = sim.refreshes().filter(|r| r.sent > 1_000).map(|r| r.mode).collect();
        // (the app read its clock after the loop: the call's start and its 40 ms)
        let clock = u32::from_le_bytes(sim.read_memory(0, 4).unwrap().try_into().unwrap()) as u64;
        assert!(clock >= at[at.len() - 1] + 39, "the clock moved through the call: {clock} at {at:?}");
        (gaps, late)
    };
    let (gaps, late) = run(true);
    assert!(gaps.iter().all(|&g| g < 150), "{gaps:?}");
    assert!(late.iter().all(|&m| m == Mode::Fast), "{late:?}");
    let (gaps, late) = run(false);
    assert!(gaps.iter().all(|&g| g >= 150), "{gaps:?}");
    assert!(late.contains(&Mode::Ui) && !late.contains(&Mode::Fast), "{late:?}");
}

/// The cadence (DESIGN.md 8.5 rule 1): with `s` the time from the tick to the request and `d` the whole iteration,
/// the next pass comes at the first of the loop's wakes `d + 30`, `d + 60`, ... at or after `s + frame`. Asked at
/// the start of the pass on a host whose floor is 50, a frame of 50 comes at the second wake on a fast host, 60 ms
/// on; with 5 ms of host work and a 15 ms pass the first wake (50) falls 5 ms short of the request (55), so it comes
/// at the second, 80 ms on; with 8 ms and 25 ms the first wake (63) is past the request (58) and brings it, 63 ms
/// on. A frame of 100 on a fast host comes at the fourth wake, 120 ms on.
#[test]
fn a_pass_comes_at_the_first_wake_at_or_after_its_request() {
    const SPIN: u32 = 100_000;
    for (frame, host_ms, pass_ms, every) in [(50, 0, 0, 60u64), (50, 5, 15, 80), (50, 8, 25, 63), (100, 0, 0, 120)] {
        let bytes = busy_asking(frame, true, SPIN);
        // (a device that runs the pass in `pass_ms`, after `host_ms` of its own; 0 and 0 take no time)
        let fuel_per_ms = pass_fuel(&bytes).checked_div(pass_ms).unwrap_or(0);
        let opts = Options { redraw_min: 50, host_ms, fuel_per_ms, ..Options::new(SIZE) };
        let mut sim = Sim::load_with(&bytes, opts).unwrap();
        sim.launch();
        sim.run(2_000);
        let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).collect();
        let gaps: Vec<u64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps.len() >= 15 && gaps.iter().all(|&g| g == every),
            "a frame of {frame}, {host_ms} ms of host work, a {pass_ms} ms pass: {gaps:?}"
        );
    }
}

/// Grimoire takes a request made in a pass that input owed as due in the same tick (its `now` is the tick's start,
/// the request is stamped later): the simulator does the same, so the app is checked against it (DESIGN.md 12).
#[test]
fn a_request_made_in_an_input_pass_is_due_in_the_same_tick() {
    let fuel = pass_fuel(&busy(true, 100_000));
    let opts = Options { host_ms: 5, fuel_per_ms: fuel / 20, ..Options::new(SIZE) };
    let bytes = module(
        r#"(module
          (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
          (import "grimoire" "request_redraw" (func $redraw (param i32)))
          (memory (export "memory") 1)
          (global $n (mut i32) (i32.const 0))
          (global $asked (mut i32) (i32.const 0))
          (func (export "app_draw") (param i32 i32 i32 i32) (local $k i32)
            (global.set $n (i32.add (global.get $n) (i32.const 1)))
            (block $done (loop $again
              (br_if $done (i32.ge_u (local.get $k) (i32.const 100000)))
              (local.set $k (i32.add (local.get $k) (i32.const 1)))
              (br $again)))
            (call $fill (i32.mul (global.get $n) (i32.const 20)) (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))
            (if (global.get $asked) (then (call $redraw (i32.const 300)) (global.set $asked (i32.const 0)))))
          (func (export "kit_event") (param i32 i32 i32 i32 i32) (result i32)
            (global.set $asked (i32.const 1))
            (i32.const 1)))"#,
    );
    let mut sim = Sim::load_with(&bytes, opts).unwrap();
    sim.launch();
    sim.run(1_000);
    let before = sim.calls().filter(|c| c.export == "app_draw").count();
    sim.key(28, 0, true);
    sim.end_batch();
    // (the pass input owed, and at once the one its request brought, though it asked for 300 ms)
    let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).skip(before).collect();
    assert_eq!(at.len(), 2, "{at:?}");
    assert!(at[1] - at[0] < 50, "{at:?}");
}

#[test]
fn the_app_s_clock_wraps_and_requests_still_come_due() {
    let mut sim = launched(&animation(100, 100, 100));
    let near = (1u64 << 32) - 100;
    sim.set_clock(near).unwrap();
    sim.run(600);
    let at: Vec<u64> = sim.calls().filter(|c| c.export == "app_draw").map(|c| c.at).skip(1).collect();
    assert_eq!(at, [near + 30, near + 150, near + 270, near + 390, near + 510]);
    assert!(sim.clock() < 1_000);
    assert!(sim.set_clock(near).is_err());
    let err = script::run(&mut sim, "clock 5\n", out()).unwrap_err();
    assert!(err.starts_with("line 1: the clock is at "), "{err}");
}

#[test]
fn a_rested_pass_is_ui_and_a_chained_one_fast() {
    // 120 ms apart (within the pause of 150 after the last): the first after the launch is rested, Ui; the rest are
    // chained to it, Fast.
    let mut sim = launched(&animation(100, 100, 100));
    sim.run(500);
    assert_eq!(
        modes(&sim),
        [(Mode::Full, 0), (Mode::Ui, 120), (Mode::Fast, 240), (Mode::Fast, 360), (Mode::Fast, 480)]
    );
    // 210 ms apart: each is rested.
    let mut sim = launched(&animation(100, 100, 200));
    sim.run(900);
    assert_eq!(modes(&sim), [(Mode::Full, 0), (Mode::Ui, 210), (Mode::Ui, 420), (Mode::Ui, 630), (Mode::Ui, 840)]);
    // With the pen near the pause is 1.5 s: 210 ms apart is chained.
    let mut sim = launched(&animation(100, 100, 200));
    sim.host.pen_near = true;
    sim.run(700);
    assert_eq!(modes(&sim), [(Mode::Full, 0), (Mode::Ui, 210), (Mode::Fast, 420), (Mode::Fast, 630)]);
}

#[test]
fn what_was_refreshed_fast_is_cleaned_a_pause_after() {
    // Four moves and no more passes: the last fast refresh at 480, the clean of all three 150 ms after.
    let mut sim = launched(&animation(5, 5, 100));
    sim.run(1_000);
    let r = refreshes(&sim);
    assert_eq!(
        modes(&sim),
        [(Mode::Full, 0), (Mode::Ui, 120), (Mode::Fast, 240), (Mode::Fast, 360), (Mode::Fast, 480), (Mode::Clean, 630)]
    );
    assert_eq!(r[5].rect, r[2].rect.union(r[3].rect).union(r[4].rect));
    // Passes that go on with nothing changed: one chained (within 150 of the last change) holds the clean back
    // from its own time; the next is not chained and does not.
    let mut sim = launched(&animation(4, 8, 100));
    sim.run(1_200);
    assert_eq!(
        modes(&sim),
        [(Mode::Full, 0), (Mode::Ui, 120), (Mode::Fast, 240), (Mode::Fast, 360), (Mode::Clean, 630)]
    );
}

/// On a Grimoire that holds the clean (`--holds-clean`), passes 100 ms apart that change nothing hold it for as long as
/// they come, and it goes out a pause after the last; passes past the pause apart do not hold it. On 2.5.0
/// (`--keys-fast`) they hold it as on an older one: once.
#[test]
fn a_grimoire_that_holds_the_clean_waits_for_the_app_s_passes() {
    let on = |grimoire, bytes: &[u8]| {
        let mut sim = Sim::load_with(bytes, Options { grimoire, ..Options::new(SIZE) }).unwrap();
        sim.launch();
        sim.run(3_000);
        let clean = sim.refreshes().filter(|r| r.mode == Mode::Clean).map(|r| r.sent).collect::<Vec<_>>();
        (clean, sim.calls().filter(|c| c.export == "app_draw").last().unwrap().at)
    };
    // (a square that moves three times and stands still for the passes after)
    let app = animation(4, 16, 100);
    let ((older, _), (fast, _)) = (on(Grimoire::Older, &app), on(Grimoire::KeysFast, &app));
    assert!(older[0] < 700 && fast[0] < 1_200, "{older:?} {fast:?}");
    let (held, last) = on(Grimoire::HoldsClean, &app);
    assert!(last > 1_800, "{last}");
    // (a pause after the last tick that waited for it, the one before that pass)
    assert!(held.len() == 1 && (120..=180).contains(&(held[0] - last)), "{held:?} after {last}");
}

#[test]
fn the_thirtieth_ui_refresh_is_a_full() {
    // Each key asks for a pass that changes the picture 300 ms after the last: rested, Ui.
    let mut sim = launched(&animation(1_000, 1, 100));
    let mut seen = Vec::new();
    for _ in 0..30 {
        sim.key(57, 0, true);
        sim.end_batch();
        sim.run(300);
        seen.push(sim.refreshes().last().unwrap().mode);
    }
    // (the launch's Full set the count to 0: 29 Ui refreshes, then the 30th is the Full)
    assert_eq!(seen[..29], [Mode::Ui; 29]);
    assert_eq!(seen[29], Mode::Full);
    assert_eq!(sim.refreshes().last().unwrap().rect, sim.screen().bounds());
}

#[test]
fn input_owes_a_pass_refreshed_ui_and_waits_for_a_fast_one() {
    // A key whose event says the picture changed: its pass at once, Ui; with a fast refresh still showing, at
    // the first tick after it ends.
    let wat = r#"(module
      (import "grimoire" "fill_rect" (func $fill (param i32 i32 i32 i32 i32)))
      (import "grimoire" "request_redraw" (func $redraw (param i32)))
      (memory (export "memory") 1)
      (global $n (mut i32) (i32.const 0))
      (func (export "app_draw") (param i32 i32 i32 i32)
        (global.set $n (i32.add (global.get $n) (i32.const 1)))
        (call $fill (i32.mul (global.get $n) (i32.const 20)) (i32.const 0) (i32.const 10) (i32.const 10) (i32.const 0))
        (if (i32.lt_s (global.get $n) (i32.const 3)) (then (call $redraw (i32.const 100)))))
      (func (export "kit_event") (param i32 i32 i32 i32 i32) (result i32) (i32.const 1)))"#;
    let mut sim = launched(&module(wat));
    sim.run(240);
    // (240: a chained pass, Fast, queued behind the launch's Full and the Ui after it)
    let fast = sim.refreshes().last().copied().unwrap();
    assert_eq!(fast.mode, Mode::Fast);
    sim.advance(10);
    sim.key(57, 0, true);
    sim.end_batch();
    assert_eq!(sim.refreshes().count(), 3);
    sim.run(fast.end - sim.now() + 30);
    // The pass at the first tick (30 ms apart from the key's at 250) once the fast refresh ended. It is Ui; the
    // clean of the fast refresh, held while a pass was owed, goes with it in the same flush, and the refresh
    // takes the stronger mode.
    let tick = 280 + (fast.end - 280).div_ceil(30) * 30;
    let r = refreshes(&sim);
    assert_eq!(r.len(), 4);
    assert_eq!((r[3].mode, r[3].sent), (Mode::Clean, tick));
    let pass = sim.calls().filter(|c| c.export == "app_draw").last().unwrap().at;
    assert_eq!(pass, tick);
}

#[test]
fn a_refresh_over_a_busy_one_queues_behind_it() {
    // Fast refreshes 120 ms apart over the same part of the screen, each busy 188 ms: each waits for the last, and
    // the wait grows.
    let mut sim = launched(&animation(100, 100, 100));
    sim.run(1_000);
    let fast: Vec<Refresh> = sim.refreshes().filter(|r| r.mode == Mode::Fast).copied().collect();
    assert!(fast.len() >= 5);
    // (behind the launch's Full, until 341, and the Ui after it, until 612)
    assert_eq!((fast[0].sent, fast[0].start), (240, 612));
    for w in fast.windows(2) {
        assert_eq!(w[1].start, w[0].end);
        assert_eq!(w[1].wait(), w[0].wait() + 188 - 120);
    }
    let mut sim = launched(&animation(100, 100, 100));
    let err = script::run(&mut sim, "mark\nrun 1000\nexpect no-queue\n", out()).unwrap_err();
    assert!(err.starts_with("line 3: expected no-queue: "), "{err}");
    let mut sim = launched(&animation(100, 100, 100));
    let err = script::run(&mut sim, "run 200\nmark\nrun 1000\nexpect fast-only\n", out());
    assert!(err.is_ok(), "{err:?}");
}

// ---- the module's life ----

#[test]
fn every_import_links_with_its_signature() {
    let mut imports = Vec::new();
    for (m, calls) in [("grimoire", &GRIMOIRE_CALLS[..]), ("grimoire_kit", &KIT_CALLS[..])] {
        imports.extend(calls.iter().map(|c| (m, c.0)));
    }
    let mut sim = launched(&drawing_module(&imports, ""));
    assert_eq!(sim.draw().error, None);
}

#[test]
fn a_kit_call_of_a_later_level_is_refused() {
    let wat = r#"(module (import "grimoire_kit" "sparkle" (func)) (memory (export "memory") 1))"#;
    let err = Sim::load(&module(wat), (100, 100)).err().unwrap();
    assert_eq!(err, "This app needs a newer Grimoire (grimoire_kit.sparkle).");
}

#[test]
fn a_rectangle_is_drawn_exactly_and_the_frame_written() {
    let bytes = drawing_module(
        &[("grimoire", "fill_rect"), ("grimoire", "outline_rect")],
        &[call("grimoire", "fill_rect", "10 20 64 32 0"), call("grimoire", "outline_rect", "100 20 10 10 2 0")]
            .concat(),
    );
    let sim = launched(&bytes);
    let c = sim.screen();
    assert_eq!((c.get(10, 20), c.get(73, 51), c.get(74, 51), c.get(9, 20)), (Some(0), Some(0), Some(255), Some(255)));
    assert_eq!((c.get(101, 21), c.get(102, 22), c.get(108, 28)), (Some(0), Some(255), Some(0)));
    let path = out().join("rect.png");
    sim.png(&path).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

#[test]
fn the_state_is_kept_in_its_file_across_a_relaunch() {
    // The pass saves a byte one more than it read, and shows it on the status line.
    let wat = r#"(module
      (import "grimoire" "state_get" (func $get (param i32 i32) (result i32)))
      (import "grimoire" "state_set" (func $set (param i32 i32)))
      (import "grimoire" "status" (func $status (param i32 i32)))
      (memory (export "memory") 1)
      (func (export "app_draw") (param i32 i32 i32 i32)
        (drop (call $get (i32.const 0) (i32.const 1)))
        (i32.store8 (i32.const 0) (i32.add (i32.load8_u (i32.const 0)) (i32.const 1)))
        (call $set (i32.const 0) (i32.const 1))
        (i32.store8 (i32.const 1) (i32.add (i32.load8_u (i32.const 0)) (i32.const 48)))
        (call $status (i32.const 1) (i32.const 1))))"#;
    let file = out().join("state-relaunch.bin");
    let _ = std::fs::remove_file(&file);
    let mut opts = Options::new((200, 200));
    opts.state_file = Some(file.clone());
    let mut sim = Sim::load_with(&module(wat), opts).unwrap();
    sim.launch();
    assert_eq!(sim.status(), "1");
    sim.relaunch().unwrap();
    assert_eq!(sim.status(), "2");
    assert_eq!(std::fs::read(&file).unwrap(), [2]);
}

#[test]
fn a_tap_is_a_tap_event_on_the_hit_region_under_it() {
    let wat = r#"(module
      (import "grimoire_kit" "button" (func $button (param i32 i32 i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
      (import "grimoire" "close" (func $close))
      (memory (export "memory") 1)
      (data (i32.const 0) "Leave")
      (func (export "app_draw") (param i32 i32 i32 i32)
        (drop (call $button (i32.const 4) (i32.const 100) (i32.const 100) (i32.const 0) (i32.const 0)
          (i32.const 0) (i32.const 5) (i32.const 0) (i32.const 0) (i32.const 0))))
      (func (export "kit_event") (param $kind i32) (param $id i32) (param i32 i32 i32) (result i32)
        (if (i32.and (i32.eq (local.get $kind) (i32.const 1)) (i32.eq (local.get $id) (i32.const 4))) (then (call $close)))
        (i32.const 0)))"#;
    let mut sim = launched(&module(wat));
    assert_eq!(sim.texts(), ["Leave"]);
    let leave = sim.hits()[0];
    assert_eq!(leave.0, 4);
    // (the button as wide as its label needs: 5 letters at 44 px, padded)
    assert_eq!(leave.1, host_sim::Rect::new(100, 100, host_sim::kit::button_need_w(96, false, "Leave"), 96));
    assert!(sim.tap(3).is_err());
    sim.tap(4).unwrap();
    assert!(!sim.is_open());
    assert_eq!(sim.calls().last().map(|c| c.export), Some("kit_event"));
}

#[test]
fn every_call_and_refresh_is_logged_with_its_line() {
    let mut sim = launched(&animation(100, 3, 100));
    let log = script::run(
        &mut sim,
        "# a comment\nrun 300\nexpect fuel 1\nexpect commands 1\nexpect count Fast 1\nexpect count Ui <=1\n",
        out(),
    )
    .unwrap();
    assert!(log.iter().any(|l| l.starts_with("0: app_draw at=0 fuel=")), "{log:#?}");
    assert!(log.iter().any(|l| l.starts_with("2: app_draw at=240 fuel=")), "{log:#?}");
    assert!(log.iter().any(|l| l == "2: refresh Ui 30x10+20+0 at=120 start=341 wait=221 end=612"), "{log:#?}");
    assert!(log.iter().any(|l| l == "2: refresh Fast 30x10+40+0 at=240 start=612 wait=372 end=800"), "{log:#?}");
    assert!(sim.events.iter().all(|e| !matches!(e, Event::Call(c) if c.error.is_some())));
    let err = script::run(&mut sim, "expect count Ui 5\n", out()).unwrap_err();
    assert_eq!(err, "line 1: expected count Ui 5: 0 Ui refreshes");
}

#[test]
fn the_built_app_runs_its_title_script_if_built() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/game_app.wasm");
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: {path} is not built (cargo build -p game-app --release --target wasm32-unknown-unknown)");
        return;
    };
    let mut sim = Sim::load(&bytes, SIZE).unwrap();
    let r = sim.launch();
    assert_eq!(r.error, None);
    assert!(sim.status().starts_with("screen=title"), "{}", sim.status());
    let title = include_str!("../scripts/title.txt");
    script::run(&mut sim, title, out()).unwrap();
}
