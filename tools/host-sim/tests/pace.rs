//! Screen pace 50 on the built app (DESIGN.md 8.5). `make sim` runs these tests after building it (`--ignored`: a
//! build left from an earlier version would fail them):
//! `scripts/pace.txt` on a host whose floor for asked-for passes is 50, on one whose floor is 100, and on an older
//! one that answers -1. On the first the passes come a frame of 50 ms on (60 with the loop's 30 ms wake) and the
//! board goes in passes 60 ms apart; on the others a run at pace 50 is the run at pace 100, call for call and refresh
//! for refresh. At the default pace a host whose floor is 50 changes nothing.

use host_sim::{script, CallReport, Event, Options, Sim};

const SIZE: (i32, i32) = (1860, 2480);
const PACE: &str = include_str!("../scripts/pace.txt");
const DEVICE: &str = include_str!("../scripts/device.txt");

fn built() -> Option<Vec<u8>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm32-unknown-unknown/release/game_app.wasm");
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(_) => {
            eprintln!(
                "skipped: {path} is not built (cargo build -p game-app --release --target wasm32-unknown-unknown)"
            );
            None
        }
    }
}

/// The pace script at pace 100: its steps to 50 left out (since 0.3.0 the three lines that type 50 on the number
/// pad, the pace set to 100 before them), each kept as a comment so every later line keeps its number (and the
/// events their lines).
fn at_100() -> String {
    let lines: Vec<&str> =
        PACE.lines().map(|l| if l.trim_end().ends_with("# to 50") { "# (pace 100)" } else { l }).collect();
    assert_eq!(lines.iter().filter(|l| **l == "# (pace 100)").count(), 3, "pace.txt types 50 in three lines");
    lines.join("\n") + "\n"
}

/// The number of a script's first `mark` line.
fn mark_line(script: &str) -> usize {
    script.lines().position(|l| l.trim() == "mark").expect("the script has a mark") + 1
}

/// Runs `script` on a host that answers `redraw_min` for the metric REDRAW_MIN; the events from its first mark on.
fn run(bytes: &[u8], script: &str, redraw_min: i32) -> Vec<Event> {
    let mut sim = Sim::load_with(bytes, Options { redraw_min, ..Options::new(SIZE) }).unwrap();
    sim.launch();
    let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
    if let Err(e) = script::run(&mut sim, script, out) {
        panic!("host {redraw_min}: {e}");
    }
    let from = mark_line(script);
    sim.events
        .into_iter()
        .filter(|e| match e {
            Event::Call(c) => c.line >= from,
            Event::Refresh(_, line) => *line >= from,
        })
        .collect()
}

/// The play passes up to the first that is not on the play screen.
fn play_passes(events: &[Event]) -> Vec<&CallReport> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Call(c) if c.export == "app_draw" => Some(c),
            _ => None,
        })
        .take_while(|c| c.status.starts_with("screen=play"))
        .collect()
}

/// The time between each send of the board and the one before.
fn board_gaps(passes: &[&CallReport]) -> Vec<u64> {
    let at: Vec<u64> = passes.iter().filter(|c| c.status.contains(" sent=board ")).map(|c| c.at).collect();
    at.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn pace_50_is_a_frame_of_50_where_the_host_allows_it_and_100_elsewhere() {
    let Some(bytes) = built() else { return };
    let at_100 = at_100();
    // On a host whose floor is 50: a pass 60 ms after the one before, at the second of the loop's 30 ms wakes
    // (from 50 to 79 when a key read moved the wakes), the board in passes one after the other while it changes,
    // and no part again within 50 ms (the script's own expectations).
    let fifty = run(&bytes, PACE, 50);
    let passes = play_passes(&fifty);
    let gaps: Vec<u64> = passes.windows(2).map(|w| w[1].at - w[0].at).collect();
    assert!(passes.len() > 100, "{} passes", passes.len());
    assert!(gaps.iter().all(|&g| (50..80).contains(&g)), "{gaps:?}");
    assert!(gaps.iter().filter(|&&g| g == 60).count() * 3 >= gaps.len() * 2, "{gaps:?}");
    let board = board_gaps(&passes);
    assert!(board.iter().all(|&g| g >= 50), "{board:?}");
    assert!(board.iter().filter(|&&g| g < 80).count() >= 10, "{board:?}");
    // On a host whose floor is 100, and on an older one: pace 50 plays as 100, event for event, and the passes come
    // a frame of 100 on (120 with the loop's wake).
    for redraw_min in [100, -1] {
        let at_50 = run(&bytes, PACE, redraw_min);
        let hundred = run(&bytes, &at_100, redraw_min);
        assert_eq!(at_50.len(), hundred.len(), "host {redraw_min}");
        for (k, (a, b)) in at_50.iter().zip(&hundred).enumerate() {
            assert_eq!(a, b, "host {redraw_min}: event {k}");
        }
        let passes = play_passes(&at_50);
        assert!(passes.windows(2).all(|w| w[1].at - w[0].at >= 100), "host {redraw_min}");
        assert!(board_gaps(&passes).iter().all(|&g| g >= 100), "host {redraw_min}");
    }
    // (and at 100 a host whose floor is 50 runs the same as an older one)
    assert_eq!(run(&bytes, &at_100, 50), run(&bytes, &at_100, -1));
}

/// At the default pace (200) a host whose floor is 50 changes nothing: the run asks for a frame of 100 ms as
/// before, and the hand-played device script runs event for event as on an older host.
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn the_default_pace_runs_the_same_on_a_host_whose_floor_is_50() {
    let Some(bytes) = built() else { return };
    let (fifty, older) = (run(&bytes, DEVICE, 50), run(&bytes, DEVICE, -1));
    assert_eq!(fifty.len(), older.len());
    for (k, (a, b)) in fifty.iter().zip(&older).enumerate() {
        assert_eq!(a, b, "event {k}");
    }
}
