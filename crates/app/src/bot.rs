//! A plain player for tests and for `host-sim`'s play scripts (DESIGN.md 10, step 4): it places each piece where
//! a common weighting of height, holes, bumpiness and lines likes best, with the app's own default keys.
//!
//! It drives the app natively through `RecHost` on the clocks `host-sim` keeps (the app's clock from 0, the wall
//! clock from `WALL_START_MS`), and writes every input and wait as a script line. The app and the game are the
//! same code in both, and a run depends only on its seed and its inputs' times, so the script plays the same run
//! in `host-sim` on `app.wasm`: `make scripts` writes them again after a rules change.

use game_core::{Active, Board, Cell, Rot, COLS};
use game_play::modes::ModeId;
use game_play::session::Status;

use crate::abi::RecHost;
use crate::keys;
use crate::screens::play::Driver;
use crate::screens::Screen;
use crate::App;

/// `host-sim`'s wall clock at its start (`tools/host-sim/src/lib.rs`, `WALL_START_MS`).
pub const WALL_START_MS: i64 = 1_797_066_000_000;
/// `host-sim`'s body when no `--size` is given.
pub const BODY: (i32, i32) = (1860, 2480);

/// The app on `host-sim`'s clocks, and the script that does the same to it.
pub struct Bot {
    pub app: App,
    pub h: RecHost,
    pub script: Vec<String>,
    now: u64,
}

/// A placement the player chose: the rotation and the column of the piece's box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    rot: Rot,
    x: i8,
}

impl Bot {
    pub fn new(title: &str) -> Bot {
        let mut b = Bot { app: App::new(), h: RecHost::new(BODY.0, BODY.1), script: Vec::new(), now: 0 };
        b.line(&format!("# {title}"));
        b.line("# Written by `make scripts` (crates/app/src/bot.rs): a plain player's inputs, replayed on app.wasm.");
        b.sync();
        b.line("draw");
        b.draw();
        b
    }

    pub fn line(&mut self, s: &str) {
        self.script.push(s.to_string());
    }

    fn sync(&mut self) {
        self.h.clock = self.now as i64;
        self.h.wall = (WALL_START_MS + self.now as i64).div_euclid(1000);
    }

    fn draw(&mut self) {
        self.sync();
        self.h.begin_call();
        let (w, h) = BODY;
        self.app.draw(&mut self.h, w, h);
        assert_eq!(self.h.stopped, None);
    }

    /// A key pressed and let go at once (`press CODE`); a pass when it owed one, as the host draws after a batch.
    pub fn press(&mut self, code: u16) {
        self.line(&format!("press {code}"));
        self.sync();
        self.h.begin_call();
        let owed = self.app.event(&mut self.h, crate::abi::event::KEY, code as i32, 0, 1, 0);
        self.h.begin_call();
        self.app.event(&mut self.h, crate::abi::event::KEY, code as i32, 0, 0, 0);
        if owed != 0 {
            self.draw();
        }
    }

    /// `run MS`: the clock moves on, with a pass every 100 ms as a live run asks.
    pub fn run(&mut self, ms: u64) {
        self.line(&format!("run {ms}"));
        let end = self.now + ms;
        while self.now < end {
            self.now = (self.now + 100).min(end);
            self.draw();
        }
    }

    pub fn expect(&mut self, what: &str) {
        self.line(&format!("expect {what}"));
    }

    pub fn screen(&self) -> Screen {
        self.app.screen
    }

    /// From the Title to a run of the `k`th mode, its intro's default variant, past the countdown.
    pub fn start(&mut self, k: usize) {
        assert_eq!(self.screen(), Screen::Title);
        self.press(keys::ENTER);
        self.run(400);
        for _ in 0..k {
            self.press(keys::DOWN);
        }
        self.run(400);
        self.press(keys::ENTER);
        self.run(400);
        assert_eq!(self.screen(), Screen::ModeIntro);
        self.press(keys::ENTER);
        self.expect("status~ screen=play");
        assert_eq!(self.screen(), Screen::Play);
        self.run(1_200);
        self.expect("status~ phase=playing");
        // (from here every refresh is fast and none waits)
        self.line("mark");
    }

    fn session(&self) -> Option<&game_play::session::Session> {
        match &self.app.run.as_ref()?.driver {
            Driver::Live(s) => Some(s),
            Driver::Replay(_) => None,
        }
    }

    fn active(&self) -> Option<Active> {
        self.session().and_then(|s| s.view().active)
    }

    /// Whether the run in play goes on.
    pub fn playing(&self) -> bool {
        self.screen() == Screen::Play
            && self.app.run.as_ref().is_some_and(|r| r.ended.is_none())
            && self.session().is_some_and(|s| s.status() == Status::Playing)
    }

    pub fn lines(&self) -> u32 {
        self.session().map_or(0, |s| s.stats().lines)
    }

    pub fn level(&self) -> u16 {
        self.session().and_then(|s| s.view().hud.level).unwrap_or(0)
    }

    /// One piece: waits for it, turns it, moves it and drops it. False when the run is over.
    pub fn piece(&mut self) -> bool {
        let mut waited = 0;
        while self.playing() && self.active().is_none() {
            waited += 1;
            assert!(waited < 200, "no piece came");
            self.run(30);
        }
        if !self.playing() {
            return false;
        }
        let Some(a) = self.active() else { return false };
        let board = self.session().map(|s| s.view().board.clone()).unwrap_or_default();
        let target = best(&board, a);
        let turns = (target.rot.index() + 4 - a.rot.index()) % 4;
        match turns {
            1 => self.press(keys::UP),
            2 => self.press(30),
            3 => self.press(44),
            _ => {}
        }
        // (left and right a tap at a time, until it is there or cannot go on)
        for _ in 0..COLS {
            let Some(now) = self.active() else { break };
            let code = match now.x.cmp(&target.x) {
                core::cmp::Ordering::Less => keys::RIGHT,
                core::cmp::Ordering::Greater => keys::LEFT,
                core::cmp::Ordering::Equal => break,
            };
            self.press(code);
            if self.active().map(|b| b.x) == Some(now.x) {
                break;
            }
        }
        self.press(keys::SPACE);
        if !self.playing() {
            // (the drop ended the run: live play is over, and the checks of it come before the ended board)
            self.live_checks();
        }
        self.run(100);
        true
    }

    /// Every refresh since the mark (live play) was fast, and none waited behind another.
    pub fn live_checks(&mut self) {
        self.expect("fast-only");
        self.expect("no-queue");
    }

    /// Pause and Quit to menu, back on the mode's intro.
    pub fn quit(&mut self) {
        self.press(keys::F1);
        self.run(400);
        self.press(keys::DOWN);
        self.press(keys::DOWN);
        self.press(keys::ENTER);
        self.run(400);
        assert_eq!(self.screen(), Screen::ModeIntro);
        self.expect("status~ screen=mode-intro");
    }
}

/// The column heights, holes and lines of a board after a placement.
fn weigh(board: &Board, lines: u32) -> f64 {
    let mut heights = [0i32; COLS];
    let mut holes = 0;
    for (x, h) in heights.iter_mut().enumerate() {
        let mut top = None;
        for y in (0..30i8).rev() {
            if board.occupied(x as i8, y) {
                top.get_or_insert(y);
            } else if top.is_some() {
                holes += 1;
            }
        }
        *h = top.map_or(0, |t| t as i32 + 1);
    }
    let sum: i32 = heights.iter().sum();
    let bump: i32 = heights.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
    let max = *heights.iter().max().unwrap_or(&0);
    -0.51 * sum as f64 + 0.76 * lines as f64 - 0.36 * holes as f64 - 0.18 * bump as f64 - 0.3 * max.max(12) as f64
}

/// Where the player puts a piece: every rotation and column that fits from where it is, dropped straight down.
fn best(board: &Board, a: Active) -> Place {
    let mut best = (f64::MIN, Place { rot: a.rot, x: a.x });
    for r in 0..4u8 {
        let Some(rot) = Rot::from_index(r) else { continue };
        for x in -3..COLS as i8 + 1 {
            let mut p = Active { piece: a.piece, rot, x, y: a.y };
            if !board.fits(&p) {
                continue;
            }
            while board.fits(&p.moved(0, -1)) {
                p = p.moved(0, -1);
            }
            let mut b = board.clone();
            for (cx, cy) in p.cells() {
                if cx >= 0 && cy >= 0 {
                    b.set(cx as u8, cy as u8, Cell::of(a.piece));
                }
            }
            let full = b.full_rows();
            let lines = b.collapse(full) as u32;
            let score = weigh(&b, lines);
            if score > best.0 {
                best = (score, Place { rot, x });
            }
        }
    }
    best.1
}

/// The four play scripts of DESIGN.md 10: a 40-line race, a level climb to level 5, a dig race, and the expert
/// trial past line 100.
pub fn scripts() -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();

    let mut b = Bot::new("A 40-line race (Carrera, standard rules), played to its goal, then its results.");
    b.start(ModeId::Carrera as usize);
    while b.piece() {}
    assert!(b.lines() >= 40, "the race ended at {} lines", b.lines());
    b.expect("status~ phase=ended");
    b.run(3_000);
    assert_eq!(b.screen(), Screen::Results);
    b.expect("status~ screen=results");
    b.line("png results.png");
    out.push(("race.txt", b.script));

    let mut b = Bot::new("A level climb (Vigilia) to level 5, then quit from the pause screen.");
    b.start(ModeId::Vigilia as usize);
    while b.level() < 5 {
        assert!(b.piece(), "the climb ended at level {}", b.level());
    }
    b.live_checks();
    b.expect("status~ level=5");
    b.line("png climb.png");
    b.quit();
    out.push(("climb.txt", b.script));

    let mut b = Bot::new("A dig race (Cripta, 10 rows of rubble), dug out, then its results.");
    b.start(ModeId::Cripta as usize);
    while b.piece() {}
    b.expect("status~ phase=ended");
    b.run(3_000);
    assert_eq!(b.screen(), Screen::Results);
    b.expect("status~ screen=results");
    out.push(("dig.txt", b.script));

    let mut b = Bot::new("The expert trial (Catrina) past line 100, then quit from the pause screen.");
    b.start(ModeId::Catrina as usize);
    while b.lines() <= 100 {
        assert!(b.piece(), "the trial ended at line {}", b.lines());
    }
    b.live_checks();
    b.line("png trial.png");
    b.quit();
    out.push(("trial.txt", b.script));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The player finishes each run of the scripts natively, the app as it is.
    #[test]
    fn the_player_finishes_every_script() {
        for (name, lines) in scripts() {
            assert!(lines.len() > 50, "{name}");
        }
    }

    /// Writes `tools/host-sim/scripts/{race,climb,dig,trial}.txt` (`make scripts`).
    #[test]
    #[ignore]
    fn write_play_scripts() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/host-sim/scripts");
        for (name, lines) in scripts() {
            let mut text = lines.join("\n");
            text.push('\n');
            std::fs::write(dir.join(name), text).expect("write a script");
        }
    }
}
