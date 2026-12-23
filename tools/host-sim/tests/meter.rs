//! The tap meter at its longest on the built app (DESIGN.md 8.3): taps and slips read from one saved run, two left out
//! because their keys came in steps, a DAS to set and a tap made on the meter. The simulator's face is wide, so its
//! panel is taller than any device's: its buttons must all stand within the panel's frame at each size, in both
//! languages, on the small ones without the words it can spare. `make sim` runs it after building the app (`--ignored`).

use game_handling::Action;
use game_play::modes::ModeId;
use game_play::replay::{InputEvent, Replay, ReplayHeader};
use game_play::save::SaveFile;
use game_play::settings::SettingId;
use host_sim::{script, Options, Sim};

const METER: &str = "draw
tap 2
run 400
press 28
run 400
tap 2
run 400
expect status~ screen=meter
key 105 down
run 60
key 105 up
run 400
";

/// A run at DAS 100 of 32 taps of Left and Right in turn, `every` ms apart and each `long(k)` ms long.
fn run(settings: &game_play::settings::Settings, every: u64, long: impl Fn(u64) -> u64) -> Vec<u8> {
    taps(settings, 32, every, long)
}

/// The same of `n` taps.
fn taps(settings: &game_play::settings::Settings, n: u64, every: u64, long: impl Fn(u64) -> u64) -> Vec<u8> {
    let mut events = Vec::new();
    for k in 0..n {
        let (press, side) = (1_000 + k * every, if k % 2 == 0 { Action::Left } else { Action::Right });
        events.push(InputEvent { t: press * 1_000, action: side, down: true });
        events.push(InputEvent { t: (press + long(k)) * 1_000, action: side, down: false });
    }
    let header = ReplayHeader {
        engine: game_core::ENGINE_VERSION,
        mode: ModeId::Vigilia,
        variant: 0,
        seed: 1,
        settings: settings.clone(),
        countdown: false,
        end_time: 60_000_000,
        digest: 0,
        versus: None,
    };
    let mut bytes = Vec::new();
    Replay { header, events, outside: vec![] }.encode(&mut bytes);
    bytes
}

/// The body sizes of the devices, each way round.
const SIZES: [(i32, i32); 14] = [
    (1860, 2480),
    (2480, 1860),
    (1920, 2560),
    (2560, 1920),
    (1986, 2648),
    (2648, 1986),
    (1404, 1872),
    (1872, 1404),
    (1264, 1680),
    (1680, 1264),
    (1236, 1648),
    (1648, 1236),
    (1072, 1448),
    (1448, 1072),
];

#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn the_meter_at_its_longest_stands_within_its_frame() {
    let app = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/game_app.wasm");
    let Ok(bytes) = std::fs::read(app) else {
        eprintln!("skipped: {app} is not built");
        return;
    };
    let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
    for size in SIZES {
        for (lang, line, help, buttons) in [
            (
                0,
                "Saved runs left out: 2.",
                "A tap shorter than DAS never slides.",
                ["Set DAS to 133 ms", "Clear the taps", "Back"],
            ),
            (
                1,
                "Partidas guardadas que no cuentan: 2.",
                "Un toque más corto que el DAS nunca desliza.",
                ["Poner el DAS en 133 ms", "Borrar los toques", "Volver"],
            ),
        ] {
            let mut save = SaveFile::new();
            save.settings.set(SettingId::Language, lang);
            save.settings.set(SettingId::Das, 100);
            let settings = save.settings.clone();
            // (two read every 100 ms, a tap in three let go in the reading it was pressed in; then one as it was
            // played, a tap in six past DAS and taken back at once)
            for _ in 0..2 {
                save.replays.put(run(&settings, 300, |k| if k % 3 == 0 { 0 } else { 100 }), false);
            }
            save.replays.put(run(&settings, 307, |k| if k % 6 == 0 { 125 } else { 40 + k }), false);
            let mut sim = Sim::load_with(&bytes, Options::new(size)).unwrap();
            sim.state_mut().state = save.encode();
            sim.launch();
            script::run(&mut sim, METER, out).unwrap_or_else(|e| panic!("{size:?}, language {lang}: {e}"));
            // (as it is read: a text's lines joined)
            let texts: Vec<String> = sim.texts().iter().map(|t| t.replace('\n', " ")).collect();
            let says = |words: &str| texts.iter().any(|t| t.contains(words));
            assert!(says(line), "{size:?}, language {lang}: {:?}", sim.texts());
            // (all of it on the large ones)
            assert!(says(help) || size.0.min(size.1) < 1_860, "{size:?}, language {lang}: {:?}", sim.texts());
            assert!(buttons.iter().all(|b| says(b)), "{size:?}, language {lang}: {:?}", sim.texts());
            assert_eq!(sim.hits().len(), 3, "{size:?}, language {lang}: {:?}", sim.hits());
            // Beside the foot of the last button, the panel's frame still runs down its left side. (The screen border
            // is in the body's outer thirteenth, and the wallpaper between them is gray.)
            let last = sim.hits().iter().map(|b| b.1).max_by_key(|b| b.y + b.h).unwrap();
            let foot = last.y + last.h + 4;
            let border = size.0.min(size.1) / 13;
            let side = (border..last.x).any(|x| sim.screen().get(x, foot).is_some_and(|p| p < 64));
            assert!(side, "{size:?}, language {lang}: the last button's foot at {foot} is past the frame");
            // The last button is Back, and a tap on it leaves.
            let back = sim.hits().iter().max_by_key(|b| b.1.y).unwrap().0;
            script::run(&mut sim, &format!("tap {back}\nrun 400\nexpect status~ screen=settings-page\n"), out)
                .unwrap_or_else(|e| panic!("{size:?}, language {lang}: {e}"));
        }
    }
}

/// A save full of long runs (eight of some 24 KiB, a key every 75 ms) is opened within a call's budget: the meter reads
/// the newest that fit (`script::run` fails a call that takes over half of its fuel). A run of three taps saved after
/// them is read with them.
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn a_save_full_of_long_runs_opens_the_meter() {
    let app = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/game_app.wasm");
    let Ok(bytes) = std::fs::read(app) else {
        eprintln!("skipped: {app} is not built");
        return;
    };
    let mut save = SaveFile::new();
    let settings = save.settings.clone();
    for _ in 0..8 {
        save.replays.put(taps(&settings, 6_000, 150, |k| 45 + k * 7 % 31), false);
    }
    save.replays.put(taps(&settings, 3, 300, |_| 90), false);
    let state = save.encode();
    assert!(state.len() > 150_000, "{} bytes", state.len());
    let mut sim = Sim::load_with(&bytes, Options::new((1860, 2480))).unwrap();
    sim.state_mut().state = state;
    sim.launch();
    let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
    script::run(&mut sim, METER, out).unwrap();
    let texts: Vec<String> = sim.texts().iter().map(|t| t.replace('\n', " ")).collect();
    assert!(texts.iter().any(|t| t.contains("In play, the longest of 6003 taps: 90 ms")), "{texts:?}");
}
