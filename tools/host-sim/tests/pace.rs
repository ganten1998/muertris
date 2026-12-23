//! Screen pace 50 on the built app (DESIGN.md 8.5). `make sim` runs these tests after building it (`--ignored`: a
//! build left from an earlier version would fail them):
//! `scripts/pace.txt` on a host whose floor for asked-for passes is 50, on one whose floor is 100, and on an older
//! one that answers -1. On the first the passes come a frame of 50 ms on (60 with the loop's 30 ms wake) and the
//! board goes in passes 60 ms apart; on the others a run at pace 50 is the run at pace 100, call for call and refresh
//! for refresh. At the default pace a host whose floor is 50 changes nothing. And a run with quiet stretches on a
//! Grimoire that holds the clean (metric HOLDS_CLEAN): no pulse marks but those that start the chain, nothing cleaned.

use game_play::save::SaveFile;
use game_play::settings::SettingId;
use host_sim::{script, CallReport, Event, Grimoire, Mode, Options, Sim};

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
    run_with(bytes, script, Options { redraw_min, ..Options::new(SIZE) })
}

fn run_with(bytes: &[u8], script: &str, opts: Options) -> Vec<Event> {
    run_from(bytes, script, opts, Vec::new())
}

/// (`state`: the save the app opens, empty for none)
fn run_from(bytes: &[u8], script: &str, opts: Options, state: Vec<u8>) -> Vec<Event> {
    let host = format!("{} {:?}", opts.redraw_min, opts.grimoire);
    let mut sim = Sim::load_with(bytes, opts).unwrap();
    sim.state_mut().state = state;
    sim.launch();
    let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
    if let Err(e) = script::run(&mut sim, script, out) {
        panic!("host {host}: {e}");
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

/// A computer's screen (a host whose floor is 8 ms, a 120 Hz refresh, whose loop wakes when a pass is due, here
/// every millisecond, and whose screen shows a refresh at once): the device script runs, a live run asking for its
/// passes at the floor whatever Screen pace says, and every pass sending every zone that changed (`every`), never
/// one zone, a piece or a pulse. The game played is the game an older host plays: the run goes by the keys' moments,
/// not the passes'. (Its `expect fast-only` lines are a panel's: with no pulse, a pass after 150 ms with nothing to
/// change is refreshed Ui, which on a computer's screen is the same frame. Nothing queues: `no-queue` holds.)
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn a_computer_screen_draws_every_change_at_its_floor() {
    let Some(bytes) = built() else { return };
    let script: String = DEVICE
        .lines()
        .map(|l| if l == "expect fast-only" { "# (a panel's)" } else { l })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert_eq!(script.matches("# (a panel's)").count(), 2);
    let instant = {
        let mut sim = Sim::load_with(&bytes, Options { redraw_min: 8, ..Options::new(SIZE) }).unwrap();
        sim.poll_ms = 1;
        sim.panel.instant = true;
        sim.launch();
        let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
        if let Err(e) = script::run(&mut sim, &script, out) {
            panic!("host 8: {e}");
        }
        let from = mark_line(&script);
        sim.events
            .into_iter()
            .filter(|e| match e {
                Event::Call(c) => c.line >= from,
                Event::Refresh(_, line) => *line >= from,
            })
            .collect::<Vec<_>>()
    };
    let passes = play_passes(&instant);
    let gaps: Vec<u64> = passes.windows(2).map(|w| w[1].at - w[0].at).collect();
    assert!(passes.len() > 1_000, "{} passes", passes.len());
    assert!(gaps.iter().all(|&g| g <= 9), "{gaps:?}");
    assert!(gaps.iter().filter(|&&g| g == 8).count() * 10 >= gaps.len() * 9, "{gaps:?}");
    let sent = |c: &CallReport| c.status.split(' ').find_map(|f| f.strip_prefix("sent=")).unwrap_or("").to_string();
    assert!(
        passes.iter().all(|c| ["every", "still"].contains(&sent(c).as_str())),
        "{:?}",
        passes.iter().map(|c| sent(c)).collect::<Vec<_>>()
    );
    assert!(passes.iter().filter(|c| sent(c) == "every").count() >= 50);
    // (the same game as on an older host: lines and pieces at the end)
    let older = run(&bytes, &script, -1);
    let last = |events: &[Event]| {
        let c = play_passes(events).last().copied().cloned().expect("a play pass");
        c.status
            .split(' ')
            .filter(|f| f.starts_with("lines=") || f.starts_with("pieces="))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert_eq!(last(&instant), last(&older));
    assert!(last(&older).iter().any(|f| f.starts_with("pieces=") && f != "pieces=0"), "{:?}", last(&older));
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

/// A Vigilia run played by hand with quiet stretches, where only a fall changes anything (`no_clock`).
const QUIET: &str = "draw
press 28
run 400
press 28
run 400
press 28
expect status~ screen=play
run 1300
expect status~ phase=playing
mark
key 105 down
run 400
key 105 up
press 57
run 3000
press 45
press 106
press 57
run 3000
expect status~ phase=playing
expect fast-only
expect no-queue
stop
";

/// From the title into Practice (Taller), as its page opens.
const TO_PRACTICE: &str = "draw
press 28
run 400
press 108
press 108
press 108
press 108
press 108
press 108
press 108
run 400
press 28
run 400
press 28
expect status~ screen=play
run 2500
expect status~ phase=playing
";

/// The save of a player who shows no clock and no pace, with Keep the board fast on or off.
fn no_clock(keep_fast: bool) -> Vec<u8> {
    let mut save = SaveFile::new();
    save.settings.set(SettingId::ShowTime, 0);
    save.settings.set(SettingId::ShowPps, 0);
    save.settings.set(SettingId::Pulse, u32::from(keep_fast));
    save.encode()
}

/// On a Grimoire that holds the clean while the run's passes come, play sends no mark from its first piece on, is
/// refreshed Fast alone (the script expects it) and is the game an older host plays. On 2.5.0, which does not hold it,
/// a mark goes in every pass that sends nothing.
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn a_grimoire_that_holds_the_clean_is_sent_no_marks_in_play() {
    let Some(bytes) = built() else { return };
    let no_clock = no_clock(true);
    let on = |grimoire| {
        let events = run_from(&bytes, QUIET, Options { grimoire, ..Options::new(SIZE) }, no_clock.clone());
        let marks = events
            .iter()
            .filter(|e| matches!(e, Event::Refresh(r, _) if r.mode == Mode::Fast && (r.rect.w, r.rect.h) == (4, 4)))
            .count();
        let passes = play_passes(&events);
        let pulses = passes.iter().filter(|c| c.status.contains(" sent=pulse ")).count();
        assert_eq!(marks, pulses, "a pulse is a refresh of its mark alone");
        let end = passes.last().unwrap().status.clone();
        let end = end.split(' ').filter(|f| f.starts_with("lines=") || f.starts_with("pieces=")).collect::<Vec<_>>();
        (pulses, end.join(" "))
    };
    let (held, fast) = (on(Grimoire::HoldsClean), on(Grimoire::KeysFast));
    assert_eq!(held.0, 0, "no mark in play");
    assert!(fast.0 > 5, "{} marks on 2.5.0", fast.0);
    assert_eq!(held.1, fast.1);
    assert_eq!(held.1, on(Grimoire::Older).1);
}

/// A Grimoire that holds the clean lets it go after 10 s without a change. A run of six minutes, a key every half
/// second but for twenty seconds in it and at its end, is not cleaned in play all the same, for a mark goes every
/// nine seconds where nothing changes. There are no others.
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn a_long_run_with_still_moments_is_not_cleaned_in_play() {
    let Some(bytes) = built() else { return };
    for slow in [(0, 0), (8, 25_000)] {
        let opts =
            Options { grimoire: Grimoire::HoldsClean, host_ms: slow.0, fuel_per_ms: slow.1, ..Options::new(SIZE) };
        let mut sim = Sim::load_with(&bytes, opts).unwrap();
        // (practice with no gravity, so nothing at all changes where no key comes)
        let mut save = SaveFile::decode(&no_clock(true));
        save.settings.set(SettingId::TallerGravity, 0);
        sim.state_mut().state = save.encode();
        sim.launch();
        let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
        script::run(&mut sim, TO_PRACTICE, out).unwrap_or_else(|e| panic!("{slow:?}: {e}"));
        let start = sim.now();
        let from = sim.events.len();
        while sim.now() - start < 360_000 {
            let t = sim.now() - start;
            // (the piece from side to side, and a rest of the player's)
            if (100_000..120_000).contains(&t) {
                sim.run(500);
                continue;
            }
            let code = if t % 8_000 < 4_000 { 105 } else { 106 };
            sim.key(code, 0, true);
            sim.run(40);
            sim.key(code, 0, false);
            sim.run(440);
        }
        let still = sim.now();
        sim.run(20_000);
        assert!(sim.status().contains("phase=playing"), "{}", sim.status());
        let refreshes: Vec<_> = sim.events[from..]
            .iter()
            .filter_map(|e| if let Event::Refresh(r, _) = e { Some(*r) } else { None })
            .collect();
        let cleans: Vec<u64> = refreshes.iter().filter(|r| r.mode != Mode::Fast).map(|r| r.sent - start).collect();
        assert_eq!(cleans, [] as [u64; 0], "{slow:?}: refreshed other than fast at (ms)");
        let marks = |from: u64, to: u64| {
            refreshes.iter().filter(|r| (r.rect.w, r.rect.h) == (4, 4) && (from..to).contains(&r.sent)).count()
        };
        assert_eq!(marks(start, still), 2, "{slow:?}");
    }
}

/// "Keep the board fast" off: the quiet stretches are cleaned on a Grimoire that holds the clean too, because the run
/// asks once for a pass past the host's pause; with it on, none is.
#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn with_keep_the_board_fast_off_a_held_clean_still_goes_out_in_play() {
    let Some(bytes) = built() else { return };
    let quiet = QUIET.replace("expect fast-only\n", "").replace("expect no-queue\n", "");
    let cleans = |grimoire, keep_fast| {
        let events = run_from(&bytes, &quiet, Options { grimoire, ..Options::new(SIZE) }, no_clock(keep_fast));
        events.iter().filter(|e| matches!(e, Event::Refresh(r, _) if r.mode == Mode::Clean)).count()
    };
    assert_eq!(cleans(Grimoire::HoldsClean, true), 0);
    let (held, fast) = (cleans(Grimoire::HoldsClean, false), cleans(Grimoire::KeysFast, false));
    assert!(held > 0 && fast > 0, "{held} cleans, {fast} on 2.5.0");
}
