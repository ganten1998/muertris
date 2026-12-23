//! A plain player for tests and for `host-sim`'s play scripts (DESIGN.md 10, step 4): it places each piece where
//! a common weighting of height, holes, bumpiness and lines likes best, with the app's own default keys.
//!
//! It drives the app natively through `RecHost` on the clocks `host-sim` keeps (the app's clock from 0, the wall
//! clock from `WALL_START_MS`), and writes every input and wait as a script line. The app and the game are the
//! same code in both, and a run depends only on its seed and its inputs' times, so the script plays the same run
//! in `host-sim` on `app.wasm`: `make scripts` writes them again after a rules change.

use game_core::{Active, Board, Cell, Rot, Rules, Turn, COLS, ENGINE_VERSION, VISIBLE_DEFAULT};
use game_play::finesse::{Move, Step};
use game_play::modes::ModeId;
use game_play::records::RuleSet;
use game_play::session::Status;
use game_play::settings::{PlayAction, SettingId};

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

/// How the player plays a coach's drill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrillPlay {
    /// The keys the coach shows, on the keyboard.
    Fewest,
    /// The same on a controller (the D-pad and the face buttons).
    Pad,
    /// A stray tap left and one back first: the right place, more keys.
    Extra,
    /// Dropped where it enters: the wrong place, unless that is its place.
    Drop,
}

/// A placement the player chose: how many right turns from the piece in play, and the column of its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    turns: usize,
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

    /// A key pressed and held (`key CODE down`); a pass when it owed one.
    pub fn down(&mut self, code: u16) {
        self.key(code, true);
    }

    /// A key let go (`key CODE up`); a pass when it owed one.
    pub fn up(&mut self, code: u16) {
        self.key(code, false);
    }

    fn key(&mut self, code: u16, down: bool) {
        self.line(&format!("key {code} {}", if down { "down" } else { "up" }));
        self.sync();
        self.h.begin_call();
        let owed = self.app.event(&mut self.h, crate::abi::event::KEY, code as i32, 0, down as i32, 0);
        if owed != 0 {
            self.draw();
        }
    }

    /// `png NAME`: the screen as it is, under the script's output folder.
    pub fn png(&mut self, name: &str) {
        self.line(&format!("png {name}"));
    }

    /// The app left and opened again from its saved state (`relaunch`): `app_stop`, a fresh module, its first
    /// pass.
    pub fn relaunch(&mut self) {
        self.line("relaunch");
        self.sync();
        self.h.begin_call();
        self.app.stop(&mut self.h);
        self.app = App::new();
        self.draw();
    }

    /// Up or Down until the focus is on item `i` of the screen open (the Title's rows too).
    pub fn focus(&mut self, i: usize) {
        for _ in 0..40 {
            match self.app.focus().cmp(&i) {
                core::cmp::Ordering::Less => self.press(keys::DOWN),
                core::cmp::Ordering::Greater => self.press(keys::UP),
                core::cmp::Ordering::Equal => return,
            }
        }
        assert_eq!(self.app.focus(), i, "the focus never reached item {i} on {:?}", self.screen());
    }

    /// Menu keys until the focus is on the screen's last item (an intro's Start).
    pub fn focus_last(&mut self) {
        let n = crate::screens::items(&self.app, &mut self.h).len();
        for _ in 0..n {
            if self.app.focus() + 1 >= n {
                return;
            }
            self.press(keys::DOWN);
        }
        assert_eq!(self.app.focus() + 1, n, "the focus never reached the last item");
    }

    /// The `status` line the last pass wrote, checked by the script as it is now.
    pub fn expect_status(&mut self) {
        let s = self.h.status_line.clone();
        self.expect(&format!("status {s}"));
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
        self.intro(k);
        self.begin();
    }

    /// From the Title to the `k`th mode's intro.
    pub fn intro(&mut self, k: usize) {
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
    }

    /// Start on the intro (the focus on it), past the countdown.
    pub fn begin(&mut self) {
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

    pub fn falls(&self) -> u32 {
        self.session().and_then(|s| s.view().hud.falls).unwrap_or(0)
    }

    pub fn pieces(&self) -> u32 {
        self.session().map_or(0, |s| s.stats().pieces)
    }

    /// Game time, in whole seconds.
    pub fn seconds(&self) -> u64 {
        self.session().map_or(0, |s| s.view().hud.time / 1_000_000)
    }

    /// Waits for a piece; false when the run is over first.
    fn wait_piece(&mut self) -> bool {
        let mut waited = 0;
        while self.playing() && self.active().is_none() {
            waited += 1;
            assert!(waited < 200, "no piece came");
            self.run(30);
        }
        self.playing()
    }

    /// One piece dropped where it enters, as a player who has given up: the board fills.
    pub fn drop_here(&mut self) -> bool {
        if !self.wait_piece() {
            return false;
        }
        self.press(keys::SPACE);
        if !self.playing() {
            self.live_checks_before_the_last_key();
        }
        self.run(100);
        true
    }

    /// After a run that ended by itself, its results. (A run that ends at a spawn or at its time ends in a pass,
    /// and the simulator's passes fall on its own ticks: a moment for one to come before the line is read.)
    pub fn await_results(&mut self) {
        self.run(300);
        self.expect("status~ phase=ended");
        self.run(3_000);
        assert_eq!(self.screen(), Screen::Results);
        self.expect("status~ screen=results");
    }

    /// One piece: waits for it, turns it, moves it and drops it. False when the run is over.
    pub fn piece(&mut self) -> bool {
        self.piece_then(100)
    }

    /// One piece, then a wait of `ms` before the next (a slower player).
    pub fn piece_then(&mut self, ms: u64) -> bool {
        if !self.wait_piece() {
            return false;
        }
        let Some(a) = self.active() else { return false };
        let (rules, board) = self.session().map(|s| (*s.game().rules(), s.view().board.clone())).unwrap_or_default();
        let target = best(&rules, &board, a);
        match target.turns {
            n if rules.arcade => (0..n).for_each(|_| self.press(keys::UP)),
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
        if rules.arcade {
            self.press(keys::DOWN);
        }
        if !self.playing() {
            // (the drop ended the run: live play is over, and the checks of it come before the ended board)
            self.live_checks_before_the_last_key();
        }
        self.run(ms);
        true
    }

    /// One coach drill (Escuela), played as `how` says: waits for its piece, presses its keys (a direction held to
    /// the wall is held past DAS), drops. False when the run is over.
    pub fn drill(&mut self, how: DrillPlay) -> bool {
        if !self.wait_piece() {
            return false;
        }
        let Some(keys) = self.session().and_then(|s| s.view().coach).and_then(|c| c.target).map(|t| t.1) else {
            return false;
        };
        let pad = how == DrillPlay::Pad;
        // (the default bindings: keyboard, and the controller's)
        let code = |step: Step| -> u16 {
            match (step, pad) {
                (Step::Move(Move::Cw), false) => keys::UP,
                (Step::Move(Move::Cw), true) => keys::PAD_EAST,
                (Step::Move(Move::Ccw), false) => 44,
                (Step::Move(Move::Ccw), true) => keys::PAD_SOUTH,
                (Step::Move(Move::Half), false) => 30,
                (Step::Move(Move::Half), true) => keys::PAD_WEST,
                (Step::Move(Move::Left | Move::LeftWall), false) => keys::LEFT,
                (Step::Move(Move::Left | Move::LeftWall), true) => keys::PAD_LEFT,
                (Step::Move(Move::Right | Move::RightWall), false) => keys::RIGHT,
                (Step::Move(Move::Right | Move::RightWall), true) => keys::PAD_RIGHT,
                (Step::Drop, false) => keys::SPACE,
                (Step::Drop, true) => keys::PAD_UP,
                (Step::Lock, false) => keys::DOWN,
                (Step::Lock, true) => keys::PAD_DOWN,
            }
        };
        let steps: Vec<Step> = match how {
            DrillPlay::Drop => vec![Step::Drop],
            DrillPlay::Extra => [Step::Move(Move::Left), Step::Move(Move::Right)]
                .into_iter()
                .chain(keys.steps().iter().copied())
                .collect(),
            DrillPlay::Fewest | DrillPlay::Pad => keys.steps().to_vec(),
        };
        let last = steps.len() - 1;
        for (i, &step) in steps.iter().enumerate() {
            if let Step::Move(Move::LeftWall | Move::RightWall) = step {
                self.down(code(step));
                // (past DAS)
                self.run(300);
                self.up(code(step));
            } else {
                self.press(code(step));
            }
            if i == last && !self.playing() {
                // (the drop ended the run: live play is over, and the checks of it come before the ended board)
                self.live_checks_before_the_last_key();
                break;
            }
            self.run(50);
        }
        self.run(100);
        true
    }

    /// Every refresh since the mark (live play) was fast, and none waited behind another.
    pub fn live_checks(&mut self) {
        self.expect("fast-only");
        self.expect("no-queue");
    }

    /// The checks of live play for a run that the key just pressed ended, written before that key's line. The
    /// simulator draws the end's pass in the key's own tick when the key's wake falls on a pass's due time, and that
    /// pass (every zone and the banner, over the last zone's fast refresh, so it waits for it) is not live play.
    fn live_checks_before_the_last_key(&mut self) {
        let key = self.script.pop().expect("the key that ended the run");
        assert!(key.starts_with("press "), "{key}");
        self.live_checks();
        self.script.push(key);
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

/// The ways the player may turn `a`: right turns, and the piece turned so. In the Arcade style the turns are the
/// style's own, until one comes back to `a` (its S, Z and I have two states).
fn ways(rules: &Rules, a: Active) -> Vec<(usize, Active)> {
    if rules.arcade {
        let turned = |b: &Active| Some(rules.turned_in_place(*b, Turn::Cw)).filter(|b| *b != a);
        return core::iter::successors(Some(a), turned).enumerate().collect();
    }
    let turned = |r| Rot::from_index(r).map(|rot| ((rot.index() + 4 - a.rot.index()) % 4, Active { rot, ..a }));
    (0..4u8).filter_map(turned).collect()
}

/// Where the player puts a piece: every rotation and column that fits from where it is, dropped straight down.
fn best(rules: &Rules, board: &Board, a: Active) -> Place {
    let mut best = (f64::MIN, Place { turns: 0, x: a.x });
    for (turns, turned) in ways(rules, a) {
        for x in -3..COLS as i8 + 1 {
            let mut p = Active { x, ..turned };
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
                best = (score, Place { turns, x });
            }
        }
    }
    best.1
}

/// The play scripts of DESIGN.md 10 and the integration's: every mode from its start to its end (a 40-line race,
/// a level climb past level 5 to its goal, a score attack to its time, the calm mode's fall and its quit, a dig
/// race, the expert trial to its end, survival to its top out, practice with its undo and restart), a key moved on
/// the Controls page and played, Restart held and Again, a replay watched from the results and from the records,
/// and the gallery of every menu screen in both languages.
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

    let mut b = Bot::new("A level climb (Vigilia) past level 5 to its goal of 150 lines, then its results.");
    b.start(ModeId::Vigilia as usize);
    while b.level() < 5 {
        assert!(b.piece(), "the climb ended at level {}", b.level());
    }
    b.live_checks();
    b.expect("status~ level=5");
    b.line("png climb.png");
    b.line("mark");
    while b.piece() {}
    let lines = b.lines();
    b.await_results();
    b.png("climb-results.png");
    assert!(lines >= 150, "the climb ended at {lines} lines");
    out.push(("climb.txt", b.script));

    let mut b = Bot::new("A dig race (Cripta, 10 rows of rubble), dug out, then its results.");
    b.start(ModeId::Cripta as usize);
    while b.piece() {}
    b.expect("status~ phase=ended");
    b.run(3_000);
    assert_eq!(b.screen(), Screen::Results);
    b.expect("status~ screen=results");
    b.png("dig-results.png");
    out.push(("dig.txt", b.script));

    let mut b = Bot::new("The expert trial (Catrina) past line 100 and on to its end, then its results.");
    b.start(ModeId::Catrina as usize);
    while b.lines() <= 100 {
        assert!(b.piece(), "the trial ended at line {}", b.lines());
    }
    b.live_checks();
    b.line("png trial.png");
    b.line("mark");
    while b.piece() {}
    b.await_results();
    b.png("trial-results.png");
    out.push(("trial.txt", b.script));

    let mut b = Bot::new(
        "A score attack (Vela, 2 minutes) at a piece a second, played until the candle is out, then its results.",
    );
    b.intro(ModeId::Vela as usize);
    // (the variant chips: 2 minutes, then down to Start)
    b.press(keys::UP);
    b.press(keys::LEFT);
    assert_eq!(play_variant(&b, ModeId::Vela), 0);
    b.focus_last();
    b.begin();
    // (a piece a second keeps the level, and so the gravity, where this player can still steer)
    let (mut shot, mut late) = (false, false);
    while b.piece_then(1_000) {
        if !shot && b.seconds() >= 60 {
            b.live_checks();
            b.png("vela.png");
            b.line("mark");
            shot = true;
        }
        if !late && b.seconds() >= 115 {
            b.live_checks();
            late = true;
        }
    }
    let end = b.session().and_then(|s| s.outcome()).map(|o| o.end);
    assert_eq!(end, Some(game_play::session::End::TimeUp), "the candle run ended {end:?}");
    b.await_results();
    b.png("vela-results.png");
    out.push(("vela.txt", b.script));

    let mut b =
        Bot::new("The calm mode (Ofrenda): played, then let fill until the board falls and starts again, then quit.");
    b.start(ModeId::Ofrenda as usize);
    for _ in 0..30 {
        assert!(b.piece());
    }
    b.live_checks();
    b.png("ofrenda.png");
    b.line("mark");
    let mut n = 0;
    while b.falls() == 0 {
        assert!(b.drop_here());
        n += 1;
        assert!(n < 80, "the board never fell");
    }
    b.expect("status~ falls=1");
    b.run(300);
    b.png("ofrenda-fall.png");
    for _ in 0..10 {
        assert!(b.piece());
    }
    b.live_checks();
    b.expect("status~ falls=1");
    b.quit();
    b.png("ofrenda-quit.png");
    out.push(("ofrenda.txt", b.script));

    let mut b =
        Bot::new("Survival (Tierra, fierce): rubble rises for a minute, then the player gives up and tops out.");
    b.intro(ModeId::Tierra as usize);
    b.press(keys::UP);
    b.press(keys::RIGHT);
    assert_eq!(play_variant(&b, ModeId::Tierra), 2);
    b.focus_last();
    b.begin();
    while b.seconds() < 60 {
        assert!(b.piece(), "survival ended at {} s", b.seconds());
    }
    b.live_checks();
    b.png("tierra.png");
    b.line("mark");
    while b.drop_here() {}
    b.await_results();
    b.png("tierra-results.png");
    out.push(("tierra.txt", b.script));

    let mut b = Bot::new("Practice (Taller): 6 rows of rubble, pieces undone, a fall, Restart held, then quit.");
    b.intro(ModeId::Taller as usize);
    // (from Start: Up to Undo, Up to Rubble, six steps on)
    b.press(keys::UP);
    b.press(keys::UP);
    for _ in 0..6 {
        b.press(keys::RIGHT);
    }
    assert_eq!(b.app.save.settings.get(SettingId::TallerRubble), 6);
    b.focus_last();
    b.begin();
    for _ in 0..8 {
        assert!(b.piece());
    }
    let before = b.pieces();
    b.press(22);
    b.run(200);
    b.press(22);
    b.run(200);
    assert!(b.pieces() < before, "undo left {} pieces of {before}", b.pieces());
    b.expect(&format!("status~ pieces={}", b.pieces()));
    b.png("taller-undo.png");
    for _ in 0..4 {
        assert!(b.piece());
    }
    b.live_checks();
    let mut n = 0;
    while b.falls() == 0 {
        assert!(b.drop_here());
        n += 1;
        assert!(n < 80, "the practice board never fell");
    }
    b.live_checks();
    b.expect("status~ falls=1");
    b.run(300);
    b.png("taller-fall.png");
    // (Restart held 0.4 s: a new board, rubble and all. The new run's seed comes from the pass that restarts it,
    // which falls at another moment in the simulator than here, so nothing after it depends on the pieces.)
    b.down(19);
    b.run(600);
    b.up(19);
    assert_eq!(b.pieces(), 0);
    b.expect("status~ pieces=0");
    b.expect("status~ falls=0");
    b.quit();
    out.push(("taller.txt", b.script));

    let mut b =
        Bot::new("Keys: Hard drop moved from Space to J on the Controls page, played, kept across a relaunch, reset.");
    // (Title > Settings > Controls)
    b.press(keys::DOWN);
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Settings);
    for _ in 0..4 {
        b.press(keys::DOWN);
    }
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Controls);
    for _ in 0..3 {
        b.press(keys::DOWN);
    }
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Capture);
    b.expect("status~ screen=capture");
    b.press(36);
    b.run(400);
    assert_eq!(b.screen(), Screen::Controls);
    assert_eq!(b.app.save.settings.bindings.lookup(36), Some(PlayAction::HardDrop));
    assert_eq!(b.app.save.settings.bindings.lookup(keys::SPACE), None);
    b.png("controls-moved.png");
    b.press(keys::BACKSPACE);
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Title);
    // (a race: Space does nothing now, J drops)
    b.start(ModeId::Carrera as usize);
    b.press(keys::SPACE);
    b.run(200);
    assert_eq!(b.pieces(), 0);
    b.expect("status~ pieces=0");
    b.press(36);
    b.run(200);
    assert_eq!(b.pieces(), 1);
    b.expect("status~ pieces=1");
    b.press(36);
    b.run(200);
    b.expect("status~ pieces=2");
    b.live_checks();
    b.quit();
    b.press(keys::BACKSPACE);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Title);
    // (the binding is in the save: a relaunch keeps it)
    b.relaunch();
    assert_eq!(b.app.save.settings.bindings.lookup(36), Some(PlayAction::HardDrop));
    b.press(keys::DOWN);
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    b.run(400);
    for _ in 0..4 {
        b.press(keys::DOWN);
    }
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Controls);
    b.expect("text~ J");
    // (Reset to defaults, the page's last item)
    b.focus_last();
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.app.save.settings.bindings.lookup(keys::SPACE), Some(PlayAction::HardDrop));
    assert_eq!(b.app.save.settings.bindings.lookup(36), None);
    b.png("controls-reset.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    out.push(("remap.txt", b.script));

    let mut b = Bot::new("Restart and replays: Restart held in a 20-line race, Again from the results, the replay watched, the records and a record's replay.");
    b.intro(ModeId::Carrera as usize);
    // (from Start: Up past the gravity option to the variant chips, 20 lines)
    b.press(keys::UP);
    b.press(keys::UP);
    b.press(keys::LEFT);
    assert_eq!(play_variant(&b, ModeId::Carrera), 0);
    assert_eq!(b.app.save.settings.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Standard);
    b.focus_last();
    b.begin();
    for _ in 0..5 {
        assert!(b.piece());
    }
    // (a tap of R does not restart: it is held 0.4 s)
    b.press(19);
    b.run(600);
    assert!(b.pieces() >= 5);
    b.expect(&format!("status~ pieces={}", b.pieces()));
    b.down(19);
    b.run(600);
    b.up(19);
    assert_eq!(b.pieces(), 0);
    b.expect("status~ pieces=0");
    // (the restarted run's seed is the restarting pass's: Pause, Quit, and a fresh start from the intro)
    b.quit();
    b.focus_last();
    b.begin();
    while b.piece() {}
    assert!(b.lines() >= 20);
    b.await_results();
    // (R on the results: Again, a new race at once)
    b.press(19);
    assert_eq!(b.screen(), Screen::Play);
    b.expect("status~ screen=play");
    b.run(1_200);
    b.line("mark");
    while b.piece() {}
    b.await_results();
    b.png("results-again.png");
    // (Watch replay: the race again, on the replay screen, then back to the results)
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Replay);
    b.expect("status~ screen=replay");
    b.run(3_000);
    b.png("replay.png");
    let mut n = 0;
    while b.screen() == Screen::Replay {
        b.run(500);
        n += 1;
        assert!(n < 120, "the replay never ended");
    }
    assert_eq!(b.screen(), Screen::Results);
    b.expect("status~ screen=results");
    // (Records: this race's board, two records; the first opens its replay)
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Records);
    b.expect("status~ screen=records");
    b.png("records.png");
    b.focus_last();
    b.press(keys::UP);
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Replay);
    b.run(2_000);
    b.png("replay-record.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Records);
    b.expect("status~ screen=records");
    out.push(("replays.txt", b.script));
    out.push(("borders.txt", borders()));

    out.push(("escuela.txt", escuela()));
    out.push(("escuela-program.txt", escuela_program()));
    out.push(("arcade.txt", arcade()));
    out.push(("gallery.txt", gallery()));
    out.push(("ui.txt", ui()));
    out.push(("finish.txt", finish()));
    out.push(("well.txt", well()));
    out.push(("next.txt", next()));
    out.push(("entry.txt", entry()));
    out
}

/// After the drop that ended a run: the ended board with its banner in a picture, then the results in another.
fn ended(b: &mut Bot, board: &str, results: &str) {
    b.run(300);
    b.expect("status~ phase=ended");
    b.png(board);
    b.run(3_000);
    assert_eq!(b.screen(), Screen::Results);
    b.expect("status~ screen=results");
    b.png(results);
}

/// The finish for the pictures (DESIGN.md 8.3, 8.4): a 20-line race's countdown and first frame, the race to its
/// goal (the ended board, its banner, then the results with a new best), Again and a slower race (a place on the
/// board), Again and a top out (no place), a race with a rule changed, in Spanish (the custom rules' note, the
/// longest statistics), the results' pages read with keys alone (the small window pages them), and a top out with
/// hold as large as a board cell at the right under Next; then Leave.
fn finish() -> Vec<String> {
    let mut b = Bot::new("The finish: ended boards and their banners, and the results with a new best, a place, none, custom rules in Spanish, and an end with hold at the right.");
    b.intro(ModeId::Carrera as usize);
    // (20 lines: up past the gravity option to the variant chips, Left)
    b.press(keys::UP);
    b.press(keys::UP);
    b.press(keys::LEFT);
    assert_eq!(play_variant(&b, ModeId::Carrera), 0);
    b.focus_last();
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.expect("status~ phase=countdown");
    b.run(300);
    b.png("countdown.png");
    b.run(800);
    b.expect("status~ phase=playing");
    b.png("first-frame.png");
    b.run(100);
    // (from here every refresh is fast and none waits)
    b.line("mark");
    while b.piece() {}
    assert!(b.lines() >= 20, "the race ended at {} lines", b.lines());
    ended(&mut b, "ended-goal.png", "results-new-best.png");
    assert_eq!(b.app.result.as_ref().and_then(|f| f.rank), Some(0), "the first race makes the board");
    // Again (Enter): a slower race, a place on the board but not the best.
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(1_200);
    b.line("mark");
    while b.piece_then(500) {}
    ended(&mut b, "ended-goal-slower.png", "results-place.png");
    let place = b.app.result.as_ref().and_then(|f| f.rank);
    assert!(place.is_some_and(|k| k > 0), "the slower race's place: {place:?}");
    // Again: the player gives up and the stack reaches the top; no place.
    b.press(keys::ENTER);
    b.run(1_200);
    b.line("mark");
    while b.drop_here() {}
    ended(&mut b, "ended-over.png", "results-no-place.png");
    assert_eq!(b.app.result.as_ref().and_then(|f| f.rank), None);
    // Spanish (Menu, back to the Title, Settings > General > Language), and a race with its gravity option changed.
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::ModeSelect);
    back_to_title(&mut b);
    b.focus(2);
    b.press(keys::ENTER);
    b.run(400);
    b.focus(5);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::RIGHT);
    b.run(400);
    assert_eq!(b.app.lang, game_play::i18n::Lang::Es);
    back_to_title(&mut b);
    // (Mode select keeps its focus: the race's row, found again)
    b.press(keys::ENTER);
    b.run(400);
    b.focus(2 * ModeId::Carrera as usize);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!((b.screen(), b.app.mode), (Screen::ModeIntro, ModeId::Carrera));
    b.press(keys::UP);
    b.press(keys::RIGHT);
    assert_eq!(b.app.save.settings.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Custom, "a rule changed");
    b.focus_last();
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(1_200);
    b.line("mark");
    while b.drop_here() {}
    ended(&mut b, "ended-over-es.png", "results-custom-es.png");
    assert!(b.app.result.as_ref().is_some_and(|f| f.outcome.rules == RuleSet::Custom));
    // The results read with keys alone: Down three times, then Up three times (on the small window, Down goes from
    // the result's page to Again's, then on; Up comes back to the result).
    for k in 1..=3 {
        b.press(keys::DOWN);
        b.run(300);
        b.png(&format!("results-down-{k}.png"));
    }
    for k in 1..=3 {
        b.press(keys::UP);
        b.run(300);
        b.png(&format!("results-up-{k}.png"));
    }
    // An end with hold elsewhere (Settings > Looks: hold as large as a board cell, at the right under Next): a race
    // with a piece held, topped out; the banner stands on the well as it does with hold at the left.
    b.press(keys::BACKSPACE);
    b.run(400);
    back_to_title(&mut b);
    open_page(&mut b, 2);
    choose(&mut b, SettingId::HoldSize, 3);
    choose(&mut b, SettingId::HoldPlace, 3);
    back_to_title(&mut b);
    b.press(keys::ENTER);
    b.run(400);
    b.focus(2 * ModeId::Carrera as usize);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!((b.screen(), b.app.mode), (Screen::ModeIntro, ModeId::Carrera));
    b.focus_last();
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(1_200);
    b.line("mark");
    b.press(46);
    b.run(300);
    while b.drop_here() {}
    ended(&mut b, "ended-hold-right.png", "results-hold-right.png");
    // (Back to the modes, the Title, and Leave)
    b.press(keys::BACKSPACE);
    b.run(400);
    back_to_title(&mut b);
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// The bare well (the owner's ruling, DESIGN.md 8.4), for `tools/host-sim/tests/well.rs` and the pictures: with the
/// grid's lines, its dots and none, a race from Start through its countdown and first pieces, a pause and its
/// resume, then quit; the countdown and the first play frames in pictures; then a race with the countdown off (the
/// first pass, 0.3.10: the piece waits for the pass after the one at full depth), and Leave.
fn well() -> Vec<String> {
    let mut b = Bot::new("The bare well: a race's countdown, first pieces, a pause and its resume, with each grid; then a race without the countdown.");
    for (v, name) in [(2u32, "lines"), (1, "dots"), (0, "none")] {
        open_page(&mut b, 2);
        choose(&mut b, SettingId::Grid, v);
        back_to_title(&mut b);
        b.press(keys::ENTER);
        b.run(400);
        b.focus(2 * ModeId::Carrera as usize);
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!((b.screen(), b.app.mode), (Screen::ModeIntro, ModeId::Carrera));
        b.press(keys::ENTER);
        assert_eq!(b.screen(), Screen::Play);
        b.expect("status~ phase=countdown");
        b.run(300);
        b.expect("status~ phase=countdown");
        b.png(&format!("well-{name}-countdown.png"));
        b.run(800);
        b.expect("status~ phase=playing");
        b.png(&format!("well-{name}-first.png"));
        for _ in 0..4 {
            assert!(b.piece());
        }
        b.png(&format!("well-{name}-play.png"));
        // (a pause and its resume: the resume's pass draws everything, at full depth)
        b.press(keys::F1);
        b.run(400);
        assert_eq!(b.screen(), Screen::Pause);
        b.press(keys::F1);
        assert_eq!(b.screen(), Screen::Play);
        b.run(600);
        assert!(b.piece());
        b.quit();
        back_to_title(&mut b);
    }
    // (Settings > General > Countdown off: the start's pass, at full depth, draws the well without the piece)
    open_page(&mut b, 5);
    focus_setting(&mut b, SettingId::Countdown);
    b.press(keys::ENTER);
    assert_eq!(b.app.save.settings.get(SettingId::Countdown), 0);
    back_to_title(&mut b);
    b.press(keys::ENTER);
    b.run(400);
    b.focus(2 * ModeId::Carrera as usize);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.expect("status~ phase=playing");
    b.png("well-no-countdown-start.png");
    b.run(600);
    b.png("well-no-countdown-first.png");
    for _ in 0..3 {
        assert!(b.piece());
    }
    b.quit();
    back_to_title(&mut b);
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// Next size (0.3.2, DESIGN.md 8.4): six previews, each a whole cell ("As the board") with hold at the left; then
/// with hold as large as a cell under Next at the right, where the later pieces step down to fit; then "Larger"
/// with hold over Next. A race of a few pieces for each, a picture.
fn next() -> Vec<String> {
    let mut b = Bot::new("Next size: six previews as large as a board cell, then with hold at the right, then Larger.");
    b.expect_status();
    open_page(&mut b, 1);
    choose(&mut b, SettingId::Previews, 6);
    back_to_title(&mut b);
    let looks = [(3, 1, 0, "cell"), (3, 3, 3, "cell-hold-right-below"), (2, 2, 2, "larger-hold-right-above")];
    for (size, hold_size, place, name) in looks {
        open_page(&mut b, 2);
        choose(&mut b, SettingId::NextSize, size);
        choose(&mut b, SettingId::HoldSize, hold_size);
        choose(&mut b, SettingId::HoldPlace, place);
        b.png(&format!("looks-next-{name}.png"));
        back_to_title(&mut b);
        // (the race again: the mode list keeps its focus, so it is focused, not stepped to)
        b.press(keys::ENTER);
        b.run(400);
        b.focus(2 * ModeId::Carrera as usize);
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!((b.screen(), b.app.mode), (Screen::ModeIntro, ModeId::Carrera));
        b.begin();
        for _ in 0..3 {
            assert!(b.piece());
        }
        b.press(46);
        b.run(300);
        assert!(b.piece());
        b.png(&format!("next-{name}.png"));
        b.quit();
        back_to_title(&mut b);
    }
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// Entry above the field (0.3.2, DESIGN.md 5.2): pieces dropped where they enter, a stack in the middle that
/// climbs to the top, until a piece enters over it partly above the well (a picture: the piece over the well's
/// top edge, its ghost under it), and then on to the end (the ended board, "fin").
fn entry() -> Vec<String> {
    let mut b =
        Bot::new("Entry above the field: a piece entering over a high stack, shown over the well, then the end.");
    b.start(ModeId::Carrera as usize);
    let rows = b.session().map_or(VISIBLE_DEFAULT, |s| s.view().visible_rows) as i8;
    let mut over = false;
    while b.drop_here() {
        if !b.wait_piece() {
            break;
        }
        let above = b.active().is_some_and(|a| a.cells().iter().any(|&(_, y)| y >= rows));
        // (the stack's height in the middle columns, where the pieces enter)
        let height = b.session().map_or(0, |s| {
            (0..rows).rev().find(|&y| (3..=6).any(|x| s.view().board.get(x, y).raw() != 0)).map_or(0, |y| y + 1)
        });
        if above && height >= rows - 2 && !over {
            over = true;
            b.png("entry-above.png");
        }
    }
    assert!(over, "no piece entered above a high stack");
    b.run(300);
    b.expect("status~ phase=ended");
    b.png("entry-ended.png");
    b.run(3_000);
    assert_eq!(b.screen(), Screen::Results);
    back_to_title(&mut b);
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// The finesse coach (0.3.10, DESIGN.md 7.13) for the pictures and `make sim` at every body size: its intro, the
/// first drills of the default program played with the fewest keys, with a stray tap, dropped in the wrong place
/// and on a controller (the key line, the place's outline and the result line in pictures), a pause and a relaunch
/// that resumes the run, a quit (the intro's program goes on from the drill after the last), a new run from there;
/// then Leave.
fn escuela() -> Vec<String> {
    let mut b = Bot::new("The finesse coach: its intro, drills right, with a stray tap, in the wrong place and on a controller, a relaunch, a quit and a new run from where it left off.");
    b.intro(ModeId::Escuela as usize);
    b.expect("text~ from drill 1/162");
    b.png("escuela-intro.png");
    b.focus_last();
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(300);
    b.expect("status~ phase=countdown");
    b.png("escuela-countdown.png");
    b.run(900);
    b.expect("status~ phase=playing");
    b.png("escuela-first.png");
    b.line("mark");
    // (the I flat against the left wall, then two columns left: the fewest keys; a picture once the stats and the
    // key line have come, a pass or two after the board)
    assert!(b.drill(DrillPlay::Fewest));
    assert!(b.drill(DrillPlay::Fewest));
    b.expect("status~ drills=2 fewest=2");
    b.run(600);
    b.png("escuela-fewest.png");
    // (one column left, with a stray tap: four keys for two)
    assert!(b.drill(DrillPlay::Extra));
    b.expect("status~ drills=3 fewest=2");
    b.run(600);
    b.png("escuela-extra.png");
    // (where it enters: the drop alone; then one column right, dropped where it enters: the wrong place)
    assert!(b.drill(DrillPlay::Fewest));
    assert!(b.drill(DrillPlay::Drop));
    b.expect("status~ drills=5 fewest=3");
    b.run(600);
    b.png("escuela-wrong.png");
    // (on a controller: the next drill's keys are the controller's)
    assert!(b.drill(DrillPlay::Pad));
    assert!(b.drill(DrillPlay::Pad));
    b.expect("status~ drills=7 fewest=5");
    b.run(600);
    b.png("escuela-pad.png");
    b.live_checks();
    // A pause, the app left and opened again: Continue, Resume, and the drill goes on.
    b.press(keys::F1);
    b.run(400);
    assert_eq!(b.screen(), Screen::Pause);
    b.relaunch();
    assert_eq!(b.screen(), Screen::Title);
    b.focus(0);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Pause);
    b.press(keys::F1);
    assert_eq!(b.screen(), Screen::Play);
    // (the resume's pass at full depth, its settle and the pass that shows the piece, behind the relaunch's own
    // refreshes on the panel: live play from there)
    b.run(1_000);
    b.line("mark");
    assert!(b.drill(DrillPlay::Fewest));
    b.expect("status~ drills=8 fewest=6");
    b.live_checks();
    // Quit: the intro's program goes on from the ninth place, and a new run starts there.
    b.quit();
    b.expect("text~ from drill 9/162");
    b.png("escuela-intro-after.png");
    b.focus_last();
    b.begin();
    assert!(b.drill(DrillPlay::Fewest));
    b.expect("status~ drills=1 fewest=1");
    b.live_checks();
    b.quit();
    back_to_title(&mut b);
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// The Arcade style (DESIGN.md 6.3): chosen on the Handling page; Rules, which says the two things it decides; a level
/// climb played in it for four levels; its board on the records page; and the coach's first drills in it,
/// with a relaunch between two.
fn arcade() -> Vec<String> {
    let mut b = Bot::new("The Arcade style: its settings, a climb played in it, its records, and the coach in it.");
    open_page(&mut b, 0);
    focus_setting(&mut b, SettingId::ControlStyle);
    b.press(keys::RIGHT);
    b.run(400);
    b.expect("text~ Arcade: its own turns");
    b.png("arcade-handling.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    b.focus(1);
    b.press(keys::ENTER);
    b.run(400);
    // (the row after the two)
    focus_setting(&mut b, SettingId::Randomizer);
    b.run(400);
    b.expect("text~ Kicks: a column right");
    b.png("arcade-rules.png");
    back_to_title(&mut b);
    b.intro(ModeId::Vigilia as usize);
    b.expect("text~ Arcade rules");
    b.png("arcade-intro.png");
    b.focus_last();
    b.begin();
    for _ in 0..4 {
        assert!(b.piece());
    }
    b.wait_piece();
    b.run(300);
    b.png("arcade-play.png");
    while b.level() < 5 {
        assert!(b.piece(), "the climb ended at level {}", b.level());
    }
    b.live_checks();
    b.expect("status~ level=5");
    // (given up: hard drop alone, and each piece waits on the floor for its lock)
    b.line("mark");
    while b.drop_here() {}
    b.await_results();
    b.expect("text~ Arcade rules");
    b.png("arcade-results.png");
    // (Records from the last item up: on a small screen the words are a page of their own, a press more on the way down)
    b.focus_last();
    b.press(keys::DOWN);
    b.press(keys::UP);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!((b.screen(), b.app.board.rules), (Screen::Records, RuleSet::Arcade));
    b.png("arcade-records.png");
    back_to_title(&mut b);
    b.intro(ModeId::Escuela as usize);
    // (there and back: on a small screen the intro's words are pages of their own, over its Start)
    b.press(keys::UP);
    b.press(keys::UP);
    b.run(400);
    b.expect("text~ from drill 1/162");
    b.png("arcade-escuela-intro.png");
    b.focus_last();
    b.press(keys::DOWN);
    b.press(keys::DOWN);
    b.begin();
    b.png("arcade-escuela.png");
    for how in [DrillPlay::Fewest, DrillPlay::Fewest, DrillPlay::Extra, DrillPlay::Fewest, DrillPlay::Pad] {
        assert!(b.drill(how));
    }
    b.expect("status~ drills=5 fewest=4");
    b.live_checks();
    b.press(keys::F1);
    b.run(400);
    b.relaunch();
    b.focus(0);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::F1);
    b.run(1_000);
    b.line("mark");
    assert!(b.drill(DrillPlay::Fewest));
    b.expect("status~ drills=6 fewest=5");
    b.live_checks();
    b.quit();
    b.script
}

/// The coach's whole default program, every place in order, with a few mistakes, to its results (the most missed
/// with their keys); then Again: the next program drills the places missed, the most missed first, to its results.
fn escuela_program() -> Vec<String> {
    let mut b = Bot::new(
        "The finesse coach's whole program with a few mistakes, its results, then Again: the places missed come first.",
    );
    b.start(ModeId::Escuela as usize);
    let mut k = 0;
    loop {
        // (mistakes at a few places: a stray tap at the third and the fortieth, the wrong place at the fifth, twice
        // more at T places)
        let how = match k {
            2 | 39 => DrillPlay::Extra,
            4 | 30 | 31 => DrillPlay::Drop,
            _ => DrillPlay::Fewest,
        };
        if !b.drill(how) {
            break;
        }
        k += 1;
        if k == 60 {
            b.run(600);
            b.png("escuela-program-t.png");
        }
    }
    assert_eq!(k, game_play::finesse::SPOTS);
    b.await_results();
    b.expect("text~ Most missed:");
    b.png("escuela-results.png");
    // (Again: the places missed, each until three right in a row, then a few to review)
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(1_200);
    b.line("mark");
    let drills = b.session().and_then(|s| s.coach()).map_or(0, |c| c.program.drills.len());
    assert!(drills >= 15, "the program of places missed: {drills}");
    while b.drill(DrillPlay::Fewest) {}
    b.await_results();
    b.png("escuela-results-again.png");
    b.script
}

/// From any menu, Back until the Title.
fn back_to_title(b: &mut Bot) {
    for _ in 0..6 {
        if b.screen() == Screen::Title {
            return;
        }
        b.press(keys::BACKSPACE);
        b.run(400);
    }
    assert_eq!(b.screen(), Screen::Title);
}

/// From the Title to a settings page (`row` of Settings: 0 Handling, 2 Looks), its first setting focused.
fn open_page(b: &mut Bot, row: usize) {
    assert_eq!(b.screen(), Screen::Title);
    b.focus(2);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Settings);
    b.focus(row);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::SettingsPage);
    b.expect("status screen=settings-page focus=0");
}

/// The focus on a setting of the page open.
fn focus_setting(b: &mut Bot, id: SettingId) {
    let label = crate::screens::settings::setting_label(b.app.lang, game_play::settings::setting_def(id));
    let items = crate::screens::items(&b.app, &mut b.h);
    let i = items.iter().position(|it| it.label == label).unwrap_or_else(|| panic!("{id:?} is not on the page"));
    b.focus(i);
}

/// A choice stepped on (Right) until it is `v`.
fn choose(b: &mut Bot, id: SettingId, v: u32) {
    focus_setting(b, id);
    for _ in 0..8 {
        if b.app.save.settings.get(id) == v {
            return;
        }
        b.press(keys::RIGHT);
    }
    assert_eq!(b.app.save.settings.get(id), v, "{id:?}");
}

/// The screens of 0.3.0 for the pictures: the number pad (and a value it refuses), the Title in each wallpaper,
/// and runs in the Symbols skin with hold at each of its places and sizes; then Leave.
fn ui() -> Vec<String> {
    let mut b = Bot::new(
        "The number pad and a value it refuses, the Title in each wallpaper, the Symbols skin with hold at each place.",
    );
    b.expect_status();
    // The number pad: DAS's field, Enter; 20 is under DAS's least (50), so OK is refused; 150 is set.
    open_page(&mut b, 0);
    b.png("handling.png");
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Keypad);
    b.expect_status();
    b.png("keypad.png");
    b.press(3);
    b.press(11);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Keypad);
    b.expect("text~ Out of range: 50 to 500 ms");
    b.png("keypad-refused.png");
    b.press(keys::BACKSPACE);
    b.press(keys::BACKSPACE);
    for code in [2, 6, 11] {
        b.press(code);
    }
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::SettingsPage);
    assert_eq!(b.app.save.settings.get(SettingId::Das), 150);
    b.expect("text~ 150 ms");
    b.png("handling-typed.png");
    back_to_title(&mut b);
    // The Title in each wallpaper (Marigolds is the default; None first).
    let names = ["none", "marigolds", "papel-picado", "candles", "talavera", "petals"];
    for (k, name) in names.iter().enumerate() {
        open_page(&mut b, 2);
        choose(&mut b, SettingId::Wallpaper, k as u32);
        if k == 4 {
            b.png("looks-wallpaper.png");
        }
        back_to_title(&mut b);
        b.expect_status();
        b.png(&format!("title-{name}.png"));
    }
    open_page(&mut b, 2);
    choose(&mut b, SettingId::Wallpaper, 1);
    // The Symbols skin, and a run with hold at each place and size: hold a piece, place a few more, a picture.
    choose(&mut b, SettingId::Skin, 3);
    let looks =
        [(0, 1, "small-left-bottom"), (2, 2, "large-right-above"), (3, 3, "cell-right-below"), (1, 0, "left-top")];
    for (size, place, name) in looks {
        choose(&mut b, SettingId::HoldSize, size);
        choose(&mut b, SettingId::HoldPlace, place);
        back_to_title(&mut b);
        b.press(keys::ENTER);
        b.run(400);
        b.focus(2 * ModeId::Carrera as usize);
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!(b.screen(), Screen::ModeIntro);
        b.begin();
        for _ in 0..3 {
            assert!(b.piece());
        }
        b.press(46);
        b.run(300);
        for _ in 0..3 {
            assert!(b.piece());
        }
        b.png(&format!("play-symbols-hold-{name}.png"));
        if place == 0 {
            b.press(keys::F1);
            b.run(400);
            assert_eq!(b.screen(), Screen::Pause);
            b.press(keys::DOWN);
            b.run(400);
            b.expect("status screen=pause focus=1");
            b.png("pause-focus-restart.png");
            b.press(keys::DOWN);
            b.press(keys::ENTER);
            b.run(400);
            assert_eq!(b.screen(), Screen::ModeIntro);
            b.press(keys::UP);
            b.run(400);
            b.png("intro-focus-off-start.png");
            // (up to the variants: the chosen one filled, as the focus is on it)
            let variants = crate::screens::items(&b.app, &mut b.h)
                .iter()
                .position(|it| matches!(it.kind, crate::ui::Kind::Chips { .. }))
                .expect("the variants");
            b.focus(variants);
            b.run(400);
            b.png("intro-focus-on-variants.png");
        } else {
            b.quit();
        }
        back_to_title(&mut b);
        if place != 0 {
            open_page(&mut b, 2);
        }
    }
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// The screen borders for the pictures (DESIGN.md 8.8), each in turn (None, then the three, Verja the default):
/// the Looks page at its row, the Title, a level climb's results after a top out (once the grays held back after
/// play have come), the climb's records, and the number pad; then Leave. (`make sim` runs it at host-sim's own
/// size; the owner's pictures at every size of 8.4 come from running it with `--size`.)
fn borders() -> Vec<String> {
    let mut b = Bot::new("The screen borders: with each, the Looks page, the Title, a top out's results, the records and the number pad.");
    b.expect_status();
    for (k, name) in ["none", "verja", "catedral", "traceria"].iter().enumerate() {
        open_page(&mut b, 2);
        choose(&mut b, SettingId::ScreenBorder, k as u32);
        b.expect_status();
        b.png(&format!("looks-{name}.png"));
        back_to_title(&mut b);
        b.expect_status();
        b.png(&format!("title-{name}.png"));
        // (a level climb dropped where each piece appears: a top out, and its place on the records)
        b.start(ModeId::Vigilia as usize);
        while b.drop_here() {}
        b.await_results();
        b.run(2_500);
        b.png(&format!("results-{name}.png"));
        back_to_title(&mut b);
        b.focus(1);
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!(b.screen(), Screen::Records);
        b.expect_status();
        // (Left on the modes to Vigilia's board, the climbs' records: Records keeps the board last shown)
        for _ in 0..8 {
            if b.app.board.mode == ModeId::Vigilia {
                break;
            }
            b.press(keys::LEFT);
            b.run(400);
        }
        assert_eq!(b.app.board.mode, ModeId::Vigilia);
        b.expect_status();
        b.png(&format!("records-{name}.png"));
        back_to_title(&mut b);
        // (Handling's first field, DAS: Enter opens the pad on its value; Esc leaves it as it was)
        open_page(&mut b, 0);
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!(b.screen(), Screen::Keypad);
        b.expect_status();
        b.png(&format!("keypad-{name}.png"));
        b.press(keys::ESC);
        b.run(400);
        assert_eq!(b.screen(), Screen::SettingsPage);
        back_to_title(&mut b);
    }
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
}

/// The variant chosen on a mode's intro.
fn play_variant(b: &Bot, m: ModeId) -> u8 {
    crate::screens::play::variant_of(&b.app.save.settings, m)
}

/// Every menu screen drawn, in English and in Spanish, for the pictures: the Title, Mode select, each mode's intro,
/// the records with none yet, Settings and each of its pages, Controls and a capture, Help, About, the countdown,
/// play and the pause card; then Leave.
fn gallery() -> Vec<String> {
    let mut b = Bot::new("Every menu screen, in English and in Spanish, for the pictures; then Leave.");
    b.expect_status();
    b.png("title.png");
    b.press(keys::ENTER);
    b.run(400);
    b.expect_status();
    b.png("mode-select.png");
    for (k, m) in ModeId::ALL.iter().enumerate() {
        if k > 0 {
            b.press(keys::DOWN);
        }
        b.press(keys::ENTER);
        b.run(400);
        assert_eq!(b.screen(), Screen::ModeIntro);
        b.expect_status();
        b.png(&format!("intro-{}.png", crate::screens::play::mode_name(game_play::i18n::Lang::En, *m).to_lowercase()));
        b.press(keys::BACKSPACE);
        b.run(400);
        assert_eq!(b.screen(), Screen::ModeSelect);
    }
    b.press(keys::BACKSPACE);
    b.run(400);
    // (Records, none yet)
    b.focus(1);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Records);
    b.png("records-empty.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    // (Settings and its pages)
    b.focus(2);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Settings);
    b.expect_status();
    b.png("settings.png");
    let pages = ["handling", "rules", "looks", "screen", "controls", "general", "about"];
    for (k, name) in pages.iter().enumerate() {
        if k > 0 {
            b.press(keys::DOWN);
        }
        b.press(keys::ENTER);
        b.run(400);
        b.expect_status();
        b.png(&format!("{name}.png"));
        if *name == "rules" {
            // (the page's second half: the focus down to its foot; Page Down would step a number by its big step)
            b.focus_last();
            b.run(400);
            b.png("rules-2.png");
        }
        if *name == "looks" {
            // (the page's second half: the focus down to its foot; Page Down would step a number by its big step)
            b.focus_last();
            b.run(400);
            b.png("looks-2.png");
        }
        if *name == "controls" {
            b.press(keys::ENTER);
            b.run(400);
            assert_eq!(b.screen(), Screen::Capture);
            b.expect_status();
            b.png("capture.png");
            // (six seconds of nothing cancel a capture)
            b.run(6_500);
            assert_eq!(b.screen(), Screen::Controls);
            b.expect("status~ screen=controls");
        }
        b.press(keys::BACKSPACE);
        b.run(400);
        assert_eq!(b.screen(), Screen::Settings);
    }
    b.press(keys::BACKSPACE);
    b.run(400);
    // (Help)
    b.focus(3);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Help);
    b.expect_status();
    b.png("help.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    // (the countdown, play and the pause card)
    b.press(keys::ENTER);
    b.run(400);
    b.focus(2 * ModeId::Carrera as usize);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::ENTER);
    b.run(300);
    b.expect("status~ phase=countdown");
    b.png("countdown.png");
    b.run(1_200);
    b.press(keys::F1);
    b.run(400);
    assert_eq!(b.screen(), Screen::Pause);
    b.expect_status();
    b.png("pause.png");
    b.press(keys::DOWN);
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Title);
    // (Spanish: Settings > General > Language)
    b.focus(2);
    b.press(keys::ENTER);
    b.run(400);
    b.focus(5);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::RIGHT);
    b.run(400);
    assert_eq!(b.app.lang, game_play::i18n::Lang::Es);
    b.png("general-es.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    b.png("settings-es.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    b.png("title-es.png");
    b.press(keys::ENTER);
    b.run(400);
    b.png("mode-select-es.png");
    b.focus(2 * ModeId::Carrera as usize);
    b.press(keys::ENTER);
    b.run(400);
    b.png("intro-carrera-es.png");
    b.press(keys::ENTER);
    b.run(1_500);
    for _ in 0..3 {
        assert!(b.piece());
    }
    b.png("play-es.png");
    b.press(keys::F1);
    b.run(400);
    b.png("pause-es.png");
    b.press(keys::DOWN);
    b.press(keys::DOWN);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Title);
    b.focus(3);
    b.press(keys::ENTER);
    b.run(400);
    assert_eq!(b.screen(), Screen::Help);
    b.png("help-es.png");
    b.press(keys::BACKSPACE);
    b.run(400);
    // (back to English, then Leave)
    b.focus(2);
    b.press(keys::ENTER);
    b.run(400);
    b.focus(5);
    b.press(keys::ENTER);
    b.run(400);
    b.press(keys::LEFT);
    b.run(400);
    assert_eq!(b.app.lang, game_play::i18n::Lang::En);
    // (looking changed nothing: every rule is still standard)
    for m in ModeId::ALL {
        assert_eq!(b.app.save.settings.rule_set(m, ENGINE_VERSION), RuleSet::Standard, "{m:?}");
    }
    b.press(keys::BACKSPACE);
    b.run(400);
    b.press(keys::BACKSPACE);
    b.run(400);
    assert_eq!(b.screen(), Screen::Title);
    b.focus(4);
    b.press(keys::ENTER);
    b.expect("closed");
    b.script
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

    /// With "Screen clean" every 10 lines, the rest starts with the first key after the clear that passes ten
    /// lines, before the next pass: that key is not played, every key is let go and the game clock stops; the rest
    /// ends `REST_MS` later and play goes on.
    #[test]
    fn a_cleaning_rest_starts_at_the_first_key_after_its_clear() {
        let mut b = Bot::new("clean");
        b.app.save.settings.set(SettingId::CleanEvery, 1);
        b.start(ModeId::Carrera as usize);
        let mut seen = false;
        for _ in 0..200 {
            let before = b.lines();
            // (one piece, as the player places it, without the wait after it)
            assert!(b.piece_then(0), "the run ended at {} lines", b.lines());
            if before / 10 == b.lines() / 10 {
                b.run(100);
                continue;
            }
            // (no pass since the drop: the drop's own release, the first event after the clear, started the rest
            // at that moment; a key now is not played)
            let run = b.app.run.as_ref().unwrap();
            assert_eq!(
                run.rest_until,
                Some(b.now as u32 + crate::screens::play::REST_MS),
                "the rest starts with the key"
            );
            assert!(run.keys.is_empty());
            let at = b.active();
            b.down(keys::LEFT);
            assert!(b.app.run.as_ref().unwrap().keys.is_empty());
            assert_eq!(b.active(), at, "a key during the rest is not played");
            let t = b.seconds();
            b.up(keys::LEFT);
            b.run(crate::screens::play::REST_MS as u64 - 100);
            assert!(b.app.run.as_ref().unwrap().rest_until.is_some());
            assert_eq!(b.seconds(), t, "the game clock stands during the rest");
            b.run(200);
            assert!(b.app.run.as_ref().unwrap().rest_until.is_none(), "the rest ends");
            assert!(b.piece(), "play goes on");
            seen = true;
            break;
        }
        assert!(seen, "ten lines were never cleared");
    }

    /// On a computer's screen (a host whose floor is 8 ms) Screen clean rests nothing: the run goes on through the
    /// clear that passes ten lines, and the next key is played.
    #[test]
    fn no_cleaning_rest_on_a_computer_screen() {
        let mut b = Bot::new("clean, instant");
        b.h.redraw_min = 8;
        b.app.save.settings.set(SettingId::CleanEvery, 1);
        b.start(ModeId::Carrera as usize);
        let mut passed = false;
        for _ in 0..200 {
            let before = b.lines();
            assert!(b.piece_then(0), "the run ended at {} lines", b.lines());
            assert!(b.app.run.as_ref().unwrap().rest_until.is_none(), "no rest at {} lines", b.lines());
            if before / 10 != b.lines() / 10 {
                passed = true;
                b.run(100);
                assert!(b.piece(), "play goes on");
                assert!(b.app.run.as_ref().unwrap().rest_until.is_none());
                break;
            }
            b.run(100);
        }
        assert!(passed, "ten lines were never cleared");
    }

    /// Writes the play scripts into `tools/host-sim/scripts/` (`make scripts`).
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
