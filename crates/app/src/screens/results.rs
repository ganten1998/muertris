//! The results of a run (DESIGN.md 8.3): the end in words, the big number, the statistics, a new best and its
//! place, and Again (also R and Enter), Watch replay, Records, Menu.

use game_play::modes::{mode, Metric};
use game_play::records::{BoardKey, RuleSet};
use game_play::replay::Replay;
use game_play::session::{End, Outcome};
use game_play::stats::Stats;

use crate::abi::Host;
use crate::render::digits::Num;
use crate::screens::modes::rules_line;
use crate::screens::records::grade_words;
use crate::screens::{play, records, Screen};
use crate::text::{text, Str};
use crate::ui::{self, Ev, Item};
use crate::App;

/// A run that ended, as the results show it.
#[derive(Clone, Debug)]
pub struct Finished {
    pub outcome: Outcome,
    pub stats: Stats,
    /// Its place on its board (0 the best), when it made it.
    pub rank: Option<usize>,
    /// The run's replay, when it plays the run back (not after a practice undo).
    pub replay: Option<Replay>,
    /// The coach's drills (Escuela).
    pub coach: Option<CoachResult>,
}

/// What the results show of the coach's run (DESIGN.md 7.13): drills done of the program's, how many with the
/// fewest keys, and the three places missed most with their keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoachResult {
    pub done: usize,
    pub drills: usize,
    pub fewest: usize,
    /// (place, mistakes, its fewest keys)
    pub missed: Vec<(u8, u16, game_play::finesse::Keys)>,
    /// The keys are named for a controller.
    pub pad: bool,
}

impl CoachResult {
    pub fn of(s: &game_play::session::Session, pad: bool) -> Option<CoachResult> {
        let c = s.coach()?;
        let missed =
            c.top_mistakes(3).into_iter().filter_map(|(spot, n)| Some((spot, n, s.coach_keys(spot)?))).collect();
        Some(CoachResult { done: c.done.len(), drills: c.program.drills.len(), fewest: c.fewest_count(), missed, pad })
    }
}

/// The four buttons, counted from the first of them (the items end with them).
const AGAIN: usize = 0;
const WATCH: usize = 1;
const RECORDS: usize = 2;
const MENU: usize = 3;
const BUTTONS: usize = 4;

/// The mode's name: the result's, or with none (a results page no run left, Menu alone on it) the mode last chosen.
pub fn title(app: &App) -> String {
    let m = app.result.as_ref().map_or(app.mode, |f| f.outcome.mode);
    play::mode_name(app.lang, m).to_string()
}

/// The big number: what the mode's board ranks by (the coach's: its drills with the fewest keys, of those done).
fn big(app: &App, f: &Finished) -> String {
    let o = &f.outcome;
    if let Some(c) = &f.coach {
        return format!("{}/{}", c.fewest, c.done);
    }
    match mode(o.mode).metric {
        Metric::TimeLow | Metric::SurvivalHigh => Num::clock_ms(o.time).as_str().to_string(),
        Metric::ScoreHigh => Num::of_u64(o.score).as_str().to_string(),
        Metric::GradeHigh => grade_words(app, o.grade.map_or(0, |g| g.0)),
        Metric::None => {
            format!("{} {}", Num::of_u64(o.lines as u64).as_str(), text(app.lang, Str::StatLines).to_lowercase())
        }
    }
}

fn stat_lines(app: &App, f: &Finished) -> String {
    let l = app.lang;
    let s = &f.stats;
    let mut v: Vec<String> = Vec::new();
    if let Some(c) = &f.coach {
        // (the coach's: its time, the drills of the program, the keys a piece)
        v.push(format!("{} {}", text(l, Str::StatTime).to_lowercase(), Num::clock_ms(s.time).as_str()));
        v.push(format!("{} {}/{}", text(l, Str::CoachDrills), c.done, c.drills));
        v.push(format!("{} {}", text(l, Str::StatKpp).to_lowercase(), Num::hundredths(s.kpp_x100()).as_str()));
        return v.join(ui::SEP);
    }
    v.push(format!("{} {}", text(l, Str::StatTime).to_lowercase(), Num::clock_ms(s.time).as_str()));
    v.push(format!("{} {}", text(l, Str::StatLines).to_lowercase(), s.lines));
    v.push(format!("{} {}", text(l, Str::Pieces).to_lowercase(), s.pieces));
    v.push(format!("{} {}", text(l, Str::StatPps).to_lowercase(), Num::hundredths(s.pps_x100()).as_str()));
    v.push(format!("{} {}", text(l, Str::StatKpp).to_lowercase(), Num::hundredths(s.kpp_x100()).as_str()));
    // (finesse as Looks > Finesse says, and of how many pieces: not every one is judged, DESIGN.md 7.14)
    if let Some(fin) = s.finesse {
        let shown = app.save.settings.looks().finesse;
        let of = format!("{} {}", text(l, Str::Of), fin.judged);
        if shown.percent() {
            let p = fin.clean_percent().map_or_else(|| "-".to_string(), |p| format!("{p}% {of}"));
            v.push(format!("{} {}", text(l, Str::StatFinesse).to_lowercase(), p));
        }
        if shown.faults() {
            let n = if shown.percent() { fin.faults.to_string() } else { format!("{} {of}", fin.faults) };
            v.push(format!("{} {}", text(l, Str::StatFaults).to_lowercase(), n));
        }
    }
    if s.score > 0 {
        v.push(format!("{} {}", text(l, Str::StatScore).to_lowercase(), s.score));
    }
    v.push(format!("{} {} ({}/min)", text(l, Str::Attack).to_lowercase(), s.attack, Num::tenths(s.apm_x10()).as_str()));
    v.push(format!("{} {}", text(l, Str::Quads).to_lowercase(), s.quads));
    v.push(format!("{} {} + {}", text(l, Str::Twists).to_lowercase(), s.twists, s.mini_twists));
    v.push(format!("{} {}", text(l, Str::MaxCombo).to_lowercase(), s.max_combo));
    v.push(format!("{} {}", text(l, Str::MaxStreak).to_lowercase(), s.max_streak));
    v.push(format!("{} {}", text(l, Str::CleanBoards).to_lowercase(), s.clean_boards));
    // (joined by the parts' joint, so no statistic is broken between two lines: `ui::packed`)
    v.join(ui::SEP)
}

pub fn items(app: &App) -> Vec<Item> {
    let l = app.lang;
    let mut v = Vec::with_capacity(10);
    let Some(f) = &app.result else {
        v.push(Item::button(text(l, Str::Menu), true));
        return v;
    };
    let end = match f.outcome.end {
        End::Goal => Str::EndedGoal,
        End::TimeUp => Str::EndedTime,
        End::ToppedOut => Str::EndedOver,
        End::Quit => Str::EndedQuit,
    };
    v.push(Item::heading(text(l, end)).centred());
    v.push(Item::big(big(app, f)));
    if let Some(c) = &f.coach {
        v.push(Item::small(text(l, Str::CoachWithFewest)).centred());
        if !c.missed.is_empty() {
            let b = &app.save.settings.bindings;
            let mut lines = vec![text(l, Str::CoachMostMissed).to_string()];
            for (spot, n, k) in &c.missed {
                lines.push(crate::coach::missed_line(b, *spot, *n, k, c.pad));
            }
            v.push(Item::note(lines.join("\n")).centred());
        }
    }
    match f.rank {
        Some(0) => v.push(Item::heading(text(l, Str::NewBest)).centred()),
        Some(k) => v.push(Item::note(format!("{}{}", text(l, Str::Rank), k + 1)).centred()),
        None => {}
    }
    if f.outcome.rules != RuleSet::Standard && mode(f.outcome.mode).metric != Metric::None {
        v.push(Item::small(text(l, rules_line(f.outcome.rules))).centred());
    }
    v.push(Item::small(stat_lines(app, f)).centred());
    // (the four buttons last: Again, Watch replay, Records, Menu)
    v.push(Item::button(text(l, Str::Again), true));
    let watch = Item::button(text(l, Str::WatchReplay), false);
    v.push(if f.replay.is_some() { watch } else { watch.disabled() });
    v.push(Item::button(text(l, Str::Records), false));
    v.push(Item::button(text(l, Str::Menu), false));
    v
}

/// Plays the same mode again, with the settings as they are now.
pub fn again(app: &mut App, host: &mut dyn Host) {
    let m = app.result.as_ref().map_or(app.mode, |f| f.outcome.mode);
    play::start(app, host, m);
}

pub fn on(app: &mut App, host: &mut dyn Host, ev: Ev) -> i32 {
    let Some(f) = &app.result else {
        if matches!(ev, Ev::Act(_) | Ev::Back) {
            app.go(Screen::ModeSelect);
            return 1;
        }
        return 0;
    };
    let first = items(app).len() - BUTTONS;
    let ev = match ev {
        Ev::Act(i) if i >= first => Ev::Act(i - first),
        Ev::Act(_) => return 0,
        other => other,
    };
    match ev {
        Ev::Act(AGAIN) => {
            again(app, host);
            1
        }
        Ev::Act(WATCH) => {
            let Some(r) = f.replay.clone() else { return 0 };
            records::open(app, host, &r, Screen::Results)
        }
        Ev::Act(RECORDS) => {
            let o = &f.outcome;
            app.board = BoardKey { mode: o.mode, variant: o.variant, rules: o.rules };
            app.records_from = Screen::Results;
            app.go(Screen::Records);
            1
        }
        Ev::Act(MENU) | Ev::Back => {
            app.run = None;
            app.go(Screen::ModeSelect);
            1
        }
        _ => 0,
    }
}
