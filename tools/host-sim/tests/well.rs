//! The well has no background (DESIGN.md 8.4, the owner's ruling), on the built app. `make sim` runs these tests
//! after building it (`--ignored`: a build left from an earlier version would fail them).
//!
//! `scripts/well.txt` at 1920x2560 and 1404x1872, stepped a poll (30 ms) at a time: a race from Start through its
//! countdown and first pieces, a pause and its resume, with the grid's lines, its dots and none. At every play pass,
//! the first (owed to Start, refreshed at full depth) and every one after (refreshed fast), the well's pixels are
//! the grid and, cell by cell, a block, the ghost or nothing, each pure black or white; every cell is empty while
//! the run counts down; the first pass that shows the piece changes the piece's cells and the ghost's alone, so the
//! middle of the well, where 0.3.0 drew a mark the fast refreshes left on the panel, needs nothing sent. And the
//! panel as the refreshes sent left it (a fast one shows black or white) is the screen in the well after every
//! poll: nothing waits there to be refreshed. (The simulator's panel keeps no trace of what a refresh replaced, as
//! e-ink does; nothing but those pixels is drawn in the well, so nothing is there to leave one.)
//!
//! The first pass (0.3.10): play entered while the run plays (each resume, and a race started with the countdown
//! off, at the script's end) refreshes the well at full depth without the piece and its ghost; the first pass that
//! changes the well after it is refreshed fast and only adds them, on empty cells. So no fast refresh moves a piece
//! a full-depth one drew.
//!
//! `scripts/finish.txt` at every body size, five ends (the last with hold as large as a board cell, at the right
//! under Next): the end banner on the ended board, centred on the well both ways and inside it, its marigolds in
//! from its edges, refreshed fast as the end's pass is (chained to play), then cleaned by the host at the rest that
//! follows, before the results.

use game_app::abi::{metric, Cmd, RecHost};
use game_app::render::board::{self, BoardLooks, BoardShot, Curtain, Paint, GARBAGE, GHOST};
use game_app::render::layout::{layout, HoldLook, Layout, Metrics, NextLook};
use game_play::settings::{GhostStyle, Grid, Settings};
use host_sim::refresh::Mode;
use host_sim::{kit, script, Event, Options, Sim};

const WELL: &str = include_str!("../scripts/well.txt");
const FINISH: &str = include_str!("../scripts/finish.txt");
const POLL: u64 = 30;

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

/// The play screen's layout as the app lays it out in the simulator: the kit's metrics there, the default looks.
fn play_layout(body: (i32, i32)) -> Layout {
    let m = |id| kit::metric(id, body, 0);
    let metrics = Metrics {
        margin: m(metric::MARGIN),
        gap: m(metric::GAP),
        header_h: m(metric::HEADER_H),
        caption_line: m(metric::LINE_SMALL),
        title_line: m(metric::LINE_TITLE),
        button: m(metric::ICON_BUTTON),
    };
    let settings = Settings::defaults();
    let looks = settings.looks();
    let hold = HoldLook { size: looks.hold_size, place: looks.hold_place };
    let next = NextLook { size: looks.next_size, count: looks.previews };
    layout(body, settings.rules().visible_rows, looks.board_scale_pct, hold, next, &metrics)
}

/// The board's looks with the default settings and `grid`.
fn looks(grid: Grid) -> BoardLooks {
    let lk = Settings::defaults().looks();
    BoardLooks { skin: lk.skin, ghost: lk.ghost.unwrap_or(GhostStyle::Outline), grid }
}

/// The well's pixels, 1 ink and 0 paper, as `commands` (rectangles alone) draw them on paper.
fn raster(l: &Layout, commands: &[Cmd], ink: i32) -> Vec<u8> {
    let wr = l.well;
    let mut px = vec![0u8; (wr.w * wr.h) as usize];
    let mut fill = |x: i32, y: i32, w: i32, h: i32, v: u8| {
        let (x0, y0, x1, y1) = (x.max(wr.x), y.max(wr.y), (x + w).min(wr.right()), (y + h).min(wr.bottom()));
        if x0 >= x1 {
            return;
        }
        for yy in y0..y1 {
            let row = ((yy - wr.y) * wr.w) as usize;
            px[row + (x0 - wr.x) as usize..row + (x1 - wr.x) as usize].fill(v);
        }
    };
    for c in commands {
        match *c {
            Cmd::FillRect { x, y, w, h, gray } => fill(x, y, w, h, u8::from(gray == ink)),
            Cmd::OutlineRect { x, y, w, h, thickness: t, gray } => {
                let v = u8::from(gray == ink);
                fill(x, y, w, t, v);
                fill(x, y + h - t, w, t, v);
                fill(x, y, t, h, v);
                fill(x + w - t, y, t, h, v);
            }
            ref other => panic!("a template drew {other:?}"),
        }
    }
    px
}

/// Each visible cell's pixels as a hash, bottom row first.
fn cell_hashes(l: &Layout, px: &[u8]) -> Vec<u64> {
    let (c, rows, ww) = (l.cell, l.rows as i32, l.well.w);
    let mut out = Vec::with_capacity((rows * 10) as usize);
    for y in 0..rows {
        for x in 0..10 {
            let (x0, y0) = (x * c, (rows - 1 - y) * c);
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for yy in y0..y0 + c {
                let row = (yy * ww) as usize;
                for &v in &px[row + x0 as usize..row + (x0 + c) as usize] {
                    hash = (hash ^ u64::from(v)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            out.push(hash);
        }
    }
    out
}

/// Every look a cell can have: a value and each cell's hash with all the board that value (a clearing row as 255).
type Templates = Vec<(u8, Vec<u64>)>;

/// Every look a cell can have, each cell's hash with all the board that value.
fn templates(l: &Layout, looks: &BoardLooks, paint: Paint) -> Templates {
    [0u8, 1, 2, 3, 4, 5, 6, 7, GARBAGE, GHOST, 255]
        .into_iter()
        .map(|v| {
            let mut shot = BoardShot { rows: l.rows, ..BoardShot::default() };
            if v == 255 {
                shot.clearing = (1u32 << l.rows) - 1;
            } else {
                shot.cells = [[v; 10]; 24];
            }
            let mut h = RecHost::new(l.body.0, l.body.1);
            board::well(&mut h, l, &shot, looks, paint);
            (v, cell_hashes(l, &raster(l, &h.commands, paint.ink)))
        })
        .collect()
}

/// The well's pixels on the screen (or the modelled panel), 1 ink and 0 paper; Err at a gray.
fn well_pixels(screen: &[u8], screen_w: i32, at: (i32, i32), l: &Layout, ink: u8) -> Result<Vec<u8>, String> {
    let wr = l.well;
    let mut out = Vec::with_capacity((wr.w * wr.h) as usize);
    for y in 0..wr.h {
        let row = ((at.1 + wr.y + y) * screen_w + at.0 + wr.x) as usize;
        for (x, &p) in screen[row..row + wr.w as usize].iter().enumerate() {
            match p {
                0 | 255 => out.push(u8::from(p == ink)),
                g => return Err(format!("gray {g} at ({x}, {y}) of the well")),
            }
        }
    }
    Ok(out)
}

/// A script's lines, its `run` lines split into polls (each run alone, so the watcher sees every pass); the other
/// lines kept together up to the next run, as the script reads them.
fn steps(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chunk = String::new();
    for line in script.lines() {
        let text = line.split('#').next().unwrap_or("").trim();
        if let Some(ms) = text.strip_prefix("run ").and_then(|n| n.trim().parse::<u64>().ok()) {
            if !chunk.is_empty() {
                out.push(std::mem::take(&mut chunk));
            }
            let mut left = ms;
            while left > 0 {
                let step = left.min(POLL);
                out.push(format!("run {step}\n"));
                left -= step;
            }
        } else {
            chunk.push_str(line);
            chunk.push('\n');
        }
    }
    if !chunk.is_empty() {
        out.push(chunk);
    }
    out
}

/// Runs `script` a step at a time on the built app at `size`, calling `watch` after each step with the events it
/// brought.
fn stepped(bytes: &[u8], script: &str, size: (i32, i32), mut watch: impl FnMut(&Sim, &[Event])) {
    let mut sim = Sim::load_with(bytes, Options::new(size)).unwrap();
    sim.launch();
    let out = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/sim-test"));
    let mut seen = 0;
    for step in steps(script) {
        if let Err(e) = script::run(&mut sim, &step, out) {
            panic!("{size:?}: {e} in\n{step}");
        }
        watch(&sim, &sim.events[seen..]);
        seen = sim.events.len();
    }
}

/// The phase in a play pass's status line.
fn phase(status: &str) -> &str {
    status.split(' ').find_map(|f| f.strip_prefix("phase=")).unwrap_or("")
}

#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn the_well_is_its_grid_and_cells_alone() {
    let Some(bytes) = built() else { return };
    for size in [(1920, 2560), (1404, 1872)] {
        let (mut runs, mut checked, mut counted, mut fast, mut ui) = (0usize, 0usize, 0usize, 0usize, 0usize);
        let mut panel: Vec<u8> = Vec::new();
        let mut state: Option<(Layout, Templates)> = None;
        let mut last: Option<(Vec<u8>, Vec<u8>)> = None;
        let mut shown_piece = false;
        let mut in_play = false;
        // (the well as play entered at full depth while the run played, until a pass changes it; and how many)
        let mut entered: Option<Vec<u8>> = None;
        let mut firsts = 0;
        stepped(&bytes, WELL, size, |sim, events| {
            let screen = sim.screen();
            let body = sim.body();
            if panel.is_empty() {
                panel = screen.px.clone();
            }
            // (the panel as the refreshes left it: each shows the screen in its rectangle, a fast one in black and
            // white)
            for e in events {
                if let Event::Refresh(r, _) = e {
                    let rr = r.rect;
                    for y in rr.y.max(0)..(rr.y + rr.h).min(screen.h) {
                        for x in rr.x.max(0)..(rr.x + rr.w).min(screen.w) {
                            let i = (y * screen.w + x) as usize;
                            let p = screen.px[i];
                            panel[i] = if r.mode == Mode::Fast {
                                if p < 128 {
                                    0
                                } else {
                                    255
                                }
                            } else {
                                p
                            };
                        }
                    }
                }
            }
            let passes: Vec<&str> = events
                .iter()
                .filter_map(|e| match e {
                    Event::Call(c) if c.export == "app_draw" => Some(c.status.as_str()),
                    _ => None,
                })
                .collect();
            let Some(&status) = passes.last() else { return };
            if !status.starts_with("screen=play") {
                in_play = false;
                return;
            }
            let entering = !in_play;
            if !in_play {
                // (a new run: the grids in the script's order)
                in_play = true;
                if phase(status) == "countdown" {
                    runs += 1;
                    shown_piece = false;
                    last = None;
                    let grid = [Grid::Lines, Grid::Dots, Grid::None][runs - 1];
                    let l = play_layout((body.w, body.h));
                    let t = templates(&l, &looks(grid), Paint::new(false));
                    state = Some((l, t));
                }
            }
            let Some((l, t)) = &state else { return };
            let at = format!("{size:?} run {runs} at {} ({status})", sim.now());
            // (the refreshes of this step that reach the well)
            let mut modes = Vec::new();
            for e in events {
                if let Event::Refresh(r, _) = e {
                    let wr = l.well;
                    let well = host_sim::geom::Rect::new(body.x + wr.x, body.y + wr.y, wr.w, wr.h);
                    if !r.rect.intersect(well).is_empty() {
                        modes.push(r.mode);
                        match r.mode {
                            Mode::Fast => fast += 1,
                            _ => ui += 1,
                        }
                    }
                }
            }
            let px = well_pixels(&screen.px, screen.w, (body.x, body.y), l, 0).unwrap_or_else(|e| panic!("{at}: {e}"));
            let shown = well_pixels(&panel, screen.w, (body.x, body.y), l, 0).unwrap_or_else(|e| panic!("{at}: {e}"));
            assert!(shown == px, "{at}: the panel's well is not the screen's");
            let hashes = cell_hashes(l, &px);
            let cells: Vec<u8> = (0..hashes.len())
                .map(|i| {
                    t.iter().find(|(_, h)| h[i] == hashes[i]).map(|(v, _)| *v).unwrap_or_else(|| {
                        panic!("{at}: cell {} of row {} (from the foot) is no cell's look", i % 10, i / 10)
                    })
                })
                .collect();
            checked += 1;
            // The first pass: play entered while the run plays draws the well at full depth, without the piece and
            // its ghost; the next pass that changes the well is fast and only adds them.
            if entering && phase(status) == "playing" {
                assert!(!modes.is_empty() && !modes.contains(&Mode::Fast), "{at}: play entered with {modes:?}");
                assert!(!cells.contains(&GHOST), "{at}: a ghost in the pass at full depth");
                entered = Some(cells.clone());
            } else if let Some(was) = entered.as_ref().filter(|was| **was != cells) {
                assert_eq!(modes.first(), Some(&Mode::Fast), "{at}: the piece's first pass");
                let added: Vec<u8> = (0..cells.len())
                    .filter(|&i| cells[i] != was[i])
                    .map(|i| {
                        assert_eq!(was[i], 0, "{at}: cell {} of row {} changed from {}", i % 10, i / 10, was[i]);
                        cells[i]
                    })
                    .collect();
                let piece: Vec<u8> = added.iter().copied().filter(|v| (1..=7).contains(v)).collect();
                let ghost = added.iter().filter(|&&v| v == GHOST).count();
                assert!(ghost > 0 && piece.len() + ghost == added.len(), "{at}: {added:?}");
                assert!(piece.iter().all(|&v| v == piece[0]), "{at}: {added:?}");
                entered = None;
                firsts += 1;
            }
            match phase(status) {
                "countdown" => {
                    counted += 1;
                    assert!(cells.iter().all(|&v| v == 0), "{at}: a cell drawn in the countdown");
                }
                "playing" => {}
                other => panic!("{at}: phase {other}"),
            }
            let full = cells.iter().filter(|&&v| v != 0).count();
            if !shown_piece && full > 0 {
                shown_piece = true;
                let (was_px, was) = last.clone().expect("the countdown was drawn");
                assert!(was.iter().all(|&v| v == 0), "{at}");
                let piece: Vec<u8> = cells.iter().copied().filter(|v| (1..=7).contains(v)).collect();
                let ghost = cells.iter().filter(|&&v| v == GHOST).count();
                // (the piece enters above the field, 0.3.2: the well shows the part of it under the top edge,
                // the rows over the well the rest)
                let ok = (1..=4).contains(&piece.len()) && piece.iter().all(|&v| v == piece[0]);
                assert!(ok, "{at}: {piece:?}");
                assert_eq!((ghost, full), (4, piece.len() + 4), "{at}");
                // (the middle of the well, where 0.3.0's mark stood: as the countdown left it)
                let mpx = (l.cell / 3).max(2);
                let side = 14 * mpx;
                let (mx, my) = ((l.well.w - side) / 2, (l.well.h - side) / 2);
                for y in my..my + side {
                    let (a, b) = ((y * l.well.w + mx) as usize, (y * l.well.w + mx + side) as usize);
                    assert_eq!(px[a..b], was_px[a..b], "{at}: the middle of the well changed");
                }
            }
            last = Some((px, cells));
        });
        assert_eq!(runs, 3, "{size:?}: a run with each grid");
        assert_eq!(firsts, 4, "{size:?}: the first passes of the three resumes and the start without the countdown");
        assert!(counted >= 6 && checked >= 30, "{size:?}: {counted} countdown passes, {checked} in all");
        assert!(fast > 10 && ui >= 3, "{size:?}: {fast} fast refreshes of the well, {ui} at full depth");
        println!(
            "{size:?}: {checked} play passes read ({counted} in countdowns, {firsts} first passes), {fast} fast and {ui} other refreshes"
        );
    }
}

#[test]
#[ignore = "needs the app built from this tree: make sim"]
fn the_end_banner_is_centred_on_the_well_refreshed_fast_then_cleaned() {
    let Some(bytes) = built() else { return };
    for size in [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)] {
        let mut ends = 0;
        let mut after_end: Option<(u64, Vec<Mode>)> = None;
        let mut report = Vec::new();
        stepped(&bytes, FINISH, size, |sim, events| {
            let body = sim.body();
            let screen = sim.screen();
            for e in events {
                match e {
                    Event::Call(c) if c.export == "app_draw" => {
                        if c.status.starts_with("screen=play") && phase(&c.status) == "ended" && after_end.is_none() {
                            ends += 1;
                            after_end = Some((c.at, Vec::new()));
                            // The banner: inside the well, as wide, its middle the well's; its ink in the word's
                            // row centred there too.
                            let l = play_layout((body.w, body.h));
                            let g = Curtain::of(&l);
                            let at = format!("{size:?} end {ends}");
                            let ink_at =
                                |x: i32, y: i32| screen.px[((body.y + y) * screen.w + body.x + x) as usize] < 128;
                            let (mut x0, mut x1, mut y0, mut y1) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
                            for y in g.word.y..g.word.bottom() {
                                for x in g.band.x..g.band.right() {
                                    if ink_at(x, y) {
                                        (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                                    }
                                }
                            }
                            assert!(x0 <= x1, "{at}: no word in the banner");
                            // (the word's ink centred on the well: across within 4 px, or a tenth of the ink's
                            // height for a larger word, the ink of a word's glyphs not being centred on their
                            // advances (an F's lies left of it); down within 12, a glyph's ink sitting above its
                            // line's foot)
                            let dx = (x0 + x1 + 1 - (2 * l.well.x + l.well.w)) / 2;
                            let dy = (y0 + y1 + 1 - (2 * l.well.y + l.well.h)) / 2;
                            assert!(
                                dx.abs() <= 4.max((y1 + 1 - y0) / 10) && dy.abs() <= 12,
                                "{at}: the word at {x0}..{x1}, {y0}..{y1} in {:?}",
                                l.well
                            );
                            assert!(
                                x0 > g.band.x && x1 < g.band.right() - 1,
                                "{at}: the word reaches the well's sides"
                            );
                            // (its rules and marigolds: ink across the band near its top and its foot but for the
                            // medallions, paper between them and the word, and paper between them and the band's
                            // edges, where the blocks beyond it begin)
                            let row_ink = |y: i32| (g.band.x..g.band.right()).filter(|&x| ink_at(x, y)).count() as i32;
                            let rule =
                                |ys: std::ops::Range<i32>| ys.into_iter().any(|y| row_ink(y) >= g.band.w - g.medal);
                            let [top, foot] = g.medals;
                            assert!(rule(top..top + g.medal), "{at}: the top rule");
                            assert!(rule(foot..foot + g.medal), "{at}: the foot rule");
                            assert!(top > g.band.y && foot + g.medal < g.band.bottom(), "{at}: {g:?}");
                            for y in [
                                g.band.y,
                                top - 1,
                                top + g.medal + 1,
                                g.word.y - 1,
                                g.word.bottom(),
                                foot - 2,
                                foot + g.medal,
                                g.band.bottom() - 1,
                            ] {
                                assert_eq!(row_ink(y), 0, "{at}: ink at row {y} of {g:?}");
                            }
                            report.push(format!(
                                "{size:?}: band {:?} in well {:?}, medallions at {top} and {foot} ({} px in), the word's ink {x0}..{x1} x {y0}..{y1} ({dx:+}, {dy:+} px off the well's middle)",
                                g.band, l.well, g.edge
                            ));
                        }
                        if !c.status.starts_with("screen=play") {
                            if let Some((t, modes)) = after_end.take() {
                                // (the end's pass refreshed fast, then the host's clean of what fast refreshes wore,
                                // before the results)
                                assert_eq!(modes.first(), Some(&Mode::Fast), "{size:?}: the end's pass: {modes:?}");
                                assert!(
                                    modes.contains(&Mode::Clean),
                                    "{size:?}: no clean at the end's rest: {modes:?}"
                                );
                                report.push(format!("{size:?}: after the end at {t}: {modes:?}"));
                            }
                        }
                    }
                    Event::Refresh(r, _) => {
                        if let Some((_, modes)) = &mut after_end {
                            modes.push(r.mode);
                        }
                    }
                    _ => {}
                }
            }
        });
        assert_eq!(ends, 5, "{size:?}: the five ended boards of the script");
        for r in report {
            println!("{r}");
        }
    }
}
