//! The records (DESIGN.md 7.8, 8.3): a board per mode, variant and rules (Standard, Arcade, custom), five records each
//! with their dates; a record with a replay opens it. Also how a finished run enters the records and which
//! replays the save keeps (7.9): the last run of each mode, and the best of each board.

use game_play::modes::{mode, modes, Metric, ModeId};
use game_play::records::{BoardKey, Record, RuleSet};
use game_play::replay::Replay;

use crate::abi::Host;
use crate::render::digits::Num;
use crate::screens::modes::variant_label;
use crate::screens::play::{self, Driver, Run};
use crate::screens::Screen;
use crate::text::{text, Str};
use crate::ui::{Ev, Item};
use crate::App;

/// A record's number, as its board orders them.
pub fn record_value(app: &App, metric: Metric, r: &Record) -> String {
    let us = r.time_ms as u64 * 1_000;
    match metric {
        Metric::TimeLow | Metric::SurvivalHigh => Num::clock_ms(us).as_str().to_string(),
        Metric::ScoreHigh => Num::of_u64(r.score).as_str().to_string(),
        Metric::GradeHigh => grade_words(app, r.grade),
        Metric::None => Num::of_u64(r.lines as u64).as_str().to_string(),
    }
}

/// "Grade 12", or the Catrina title.
pub fn grade_words(app: &App, grade: u8) -> String {
    if grade >= 19 {
        text(app.lang, Str::CatrinaTitle).to_string()
    } else {
        format!("{} {}", text(app.lang, Str::Grade), grade)
    }
}

/// "Best: 1:23.456" for a board, if it has a record.
pub fn best_line(app: &App, key: BoardKey) -> Option<String> {
    let m = mode(key.mode);
    if m.metric == Metric::None {
        return None;
    }
    let best = app.save.records.best(key)?;
    Some(format!("{}: {}", text(app.lang, Str::Best), record_value(app, m.metric, best)))
}

/// A date from epoch seconds, as year-month-day (UTC; the civil calendar from days).
pub fn date(secs: u32) -> String {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let mut n = Num::default();
    n.push_u64(y as u64, 4);
    n.push(b'-');
    n.push_u64(m as u64, 2);
    n.push(b'-');
    n.push_u64(d as u64, 2);
    n.as_str().to_string()
}

pub fn items(app: &App) -> Vec<Item> {
    let lang = app.lang;
    let key = app.board;
    let info = mode(key.mode);
    let names = modes().iter().map(|m| play::mode_name(lang, m.id).to_string()).collect();
    let mut v = vec![Item::chips("", names, Some(key.mode as usize))];
    let variants = (0..info.variants.len()).map(|k| variant_label(app, key.mode, k)).collect();
    v.push(Item::chips("", variants, Some(key.variant as usize)));
    v.push(Item::chips(
        "",
        [Str::Standard, Str::Arcade, Str::Custom].map(|s| text(lang, s).to_string()).to_vec(),
        Some(key.rules as usize),
    ));
    let board = app.save.records.board(key);
    if board.is_empty() || info.metric == Metric::None {
        v.push(Item::note(text(lang, Str::EmptyBoard)).centred());
    }
    for (k, r) in board.iter().enumerate() {
        let line = format!("{}.  {}   {}", k + 1, record_value(app, info.metric, r), date(r.date));
        // (a record whose replay is kept, and plays, opens it; one without is drawn disabled)
        let row = Item::row(line);
        v.push(if r.watchable().is_some() { row } else { row.disabled() });
    }
    v
}

pub fn on(app: &mut App, host: &mut dyn Host, ev: Ev, items: &[Item]) -> i32 {
    let _ = items;
    let key = app.board;
    let info = mode(key.mode);
    match ev {
        Ev::Back => {
            app.go(app.records_from);
            1
        }
        Ev::Step(0, _) | Ev::Part(0, _) => {
            let n = ModeId::ALL.len() as i32;
            let to = pick(ev, key.mode as i32, n);
            let m = ModeId::from_index(to as u8).unwrap_or(key.mode);
            app.board = BoardKey { mode: m, variant: mode(m).default_variant, rules: key.rules };
            1
        }
        Ev::Step(1, _) | Ev::Part(1, _) => {
            let n = info.variants.len().max(1) as i32;
            app.board.variant = pick(ev, key.variant as i32, n) as u8;
            1
        }
        Ev::Step(2, _) | Ev::Part(2, _) => {
            app.board.rules = RuleSet::ALL[pick(ev, key.rules as i32, RuleSet::ALL.len() as i32) as usize];
            1
        }
        Ev::Act(i) => {
            let board = app.save.records.board(key);
            let first = 3 + usize::from(board.is_empty() || info.metric == Metric::None);
            let Some(r) = i.checked_sub(first).and_then(|k| board.get(k)) else { return 0 };
            let Some(id) = r.watchable() else { return 0 };
            open_stored(app, host, id, Screen::Records)
        }
        _ => 0,
    }
}

/// The chip a line of chips moves to: the one tapped, or a step either way (wrapping).
fn pick(ev: Ev, cur: i32, n: i32) -> i32 {
    match ev {
        Ev::Part(_, k) => (k as i32).clamp(0, n - 1),
        Ev::Step(_, d) => (cur + d).rem_euclid(n),
        _ => cur,
    }
}

/// Opens a replay the save keeps.
pub fn open_stored(app: &mut App, host: &mut dyn Host, id: u16, from: Screen) -> i32 {
    match app.save.replays.get(id).and_then(Replay::decode) {
        Some(r) => open(app, host, &r, from),
        None => {
            host.toast(text(app.lang, Str::CannotReplay), 3_000);
            0
        }
    }
}

/// Opens the replay screen on a replay.
pub fn open(app: &mut App, host: &mut dyn Host, r: &Replay, from: Screen) -> i32 {
    match r.player() {
        Some(p) => {
            let now = host.clock_ms() as u32;
            app.replay = Some(Run::new(Driver::Replay(Box::new(p)), now, 0).watched_with(&app.save.settings));
            app.replay_from = from;
            app.go(Screen::Replay);
            1
        }
        None => {
            host.toast(text(app.lang, Str::CannotReplay), 3_000);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_play::session::{End, Outcome};
    use game_play::stats::Stats;

    /// Every board key there is (each mode's variants, by each rule set).
    fn all_boards() -> impl Iterator<Item = BoardKey> {
        modes().iter().flat_map(|m| {
            (0..m.variants.len() as u8)
                .flat_map(move |v| RuleSet::ALL.map(|rules| BoardKey { mode: m.id, variant: v, rules }))
        })
    }

    #[test]
    fn dates_read_as_the_calendar() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_797_033_600), "2026-12-12");
    }

    #[test]
    fn every_board_is_listed_once() {
        let keys: Vec<BoardKey> = all_boards().collect();
        let want: usize = modes().iter().map(|m| 3 * m.variants.len()).sum();
        assert_eq!(keys.len(), want);
    }

    /// The page's third line chooses the board: its chips, and a step along them.
    #[test]
    fn the_third_line_chooses_whose_board() {
        let (mut app, mut h) = (App::new(), crate::abi::RecHost::new(1404, 1872));
        let shown = |app: &App| match &items(app)[2].kind {
            crate::ui::Kind::Chips { chips, sel, .. } => chips[sel.expect("one is chosen")].clone(),
            k => panic!("{k:?}"),
        };
        for (ev, want) in [
            (Ev::Step(2, 1), "Arcade"),
            (Ev::Step(2, 1), "Custom"),
            (Ev::Step(2, 1), "Standard"),
            (Ev::Part(2, 1), "Arcade"),
            (Ev::Step(0, 1), "Arcade"),
        ] {
            let list = items(&app);
            assert_eq!(on(&mut app, &mut h, ev, &list), 1);
            assert_eq!(shown(&app), want);
        }
    }

    /// A record of an engine whose runs no longer play stays on its board, and offers no replay to watch.
    #[test]
    fn a_record_of_an_engine_that_no_longer_plays_offers_no_replay() {
        let (mut app, mut h) = (App::new(), crate::abi::RecHost::new(1404, 1872));
        app.board = BoardKey { mode: ModeId::Vigilia, variant: 0, rules: RuleSet::Arcade };
        for (score, engine) in [(300, 9), (200, 8)] {
            let outcome = Outcome {
                mode: ModeId::Vigilia,
                variant: 0,
                end: End::ToppedOut,
                time: 60_000_000,
                score,
                lines: 10,
                grade: None,
                rules: RuleSet::Arcade,
                ranked: true,
            };
            assert!(app.save.records.insert_of(engine, &outcome, &Stats::default(), 0, Some(1)).is_some());
        }
        let list = items(&app);
        assert_eq!(list[3..].iter().map(|i| i.focusable()).collect::<Vec<_>>(), [true, false]);
        assert_eq!(on(&mut app, &mut h, Ev::Act(4), &list), 0);
        assert!(app.replay.is_none() && h.toasts.is_empty());
        // (the save here holds no replay 1: the first row tries to open it)
        on(&mut app, &mut h, Ev::Act(3), &list);
        assert_eq!(h.toasts.len(), 1);
    }
}
