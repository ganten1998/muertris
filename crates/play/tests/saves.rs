//! A run's results into the save file (DESIGN.md 7.8, 8.6, 8.7): lifetime counts, records boards, the replays a
//! record or a mode's newest run keeps, pins on the bests, and all of it through the file and back.

mod common;

use common::*;
use game_core::{MS, SECOND};
use game_play::modes::ModeId;
use game_play::records::BoardKey;
use game_play::replay::Replay;
use game_play::save::SaveFile;
use game_play::session::{End, Session};
use game_play::settings::SettingId;

fn race(seed: u64, every_ms: u64) -> Session {
    let mut s = Session::new(start(ModeId::Carrera, 0, seed, &[]));
    bot_play(&mut s, 0, 10 * MINUTE, every_ms * MS);
    assert_eq!(s.outcome().unwrap().end, End::Goal, "seed {seed}");
    s
}

#[test]
fn records_keep_the_five_best_runs_and_their_replays() {
    let mut f = SaveFile::new();
    let key = BoardKey { mode: ModeId::Carrera, variant: 0, standard: true };
    let mut times = Vec::new();
    for (i, every) in [90u64, 70, 110, 50, 130, 60, 150, 40].into_iter().enumerate() {
        let s = race(3, every);
        let o = s.outcome().unwrap().clone();
        times.push(o.time);
        let saved = f.finish_run(&s, 100 + i as u32);
        let mut sorted = times.clone();
        sorted.sort();
        let place = sorted.iter().position(|&t| t == o.time).unwrap();
        if place < 5 {
            assert_eq!(saved.rank, Some(place), "run {i}");
        } else {
            assert_eq!(saved.rank, None, "run {i}");
        }
        assert!(saved.replay.is_some(), "the newest run's replay is always kept");
        // Every record's replay is in the store, and plays back.
        for r in f.records.board(key) {
            let id = r.replay.expect("a record keeps its replay");
            let bytes = f.replays.get(id).unwrap();
            assert!(Replay::decode(bytes).unwrap().verify());
        }
        assert!(f.replays.len() <= 6);
    }
    let board = f.records.board(key).to_vec();
    assert_eq!(board.len(), 5);
    assert!(board.windows(2).all(|w| w[0].time_ms <= w[1].time_ms));
    assert_eq!(f.lifetime.games[ModeId::Carrera as usize], 8);
    // The best is pinned, the others are not.
    let best = board[0].replay.unwrap();
    assert!(f.records.is_best_replay(best));
    assert!(!f.records.is_best_replay(board[1].replay.unwrap()));

    // Through the file and back, byte for byte.
    let bytes = f.encode();
    let mut g = SaveFile::decode(&bytes);
    assert_eq!(g.records.board(key), &board[..]);
    assert_eq!(g.encode(), bytes);
}

#[test]
fn a_custom_run_goes_on_the_custom_board_and_a_quit_on_none() {
    let mut f = SaveFile::new();
    let mut s = Session::new(start(ModeId::Carrera, 0, 3, &[(SettingId::Previews, 1)]));
    bot_play(&mut s, 0, 10 * MINUTE, 50 * MS);
    let o = s.outcome().unwrap();
    assert!(!o.standard && o.ranked);
    assert_eq!(f.finish_run(&s, 1).rank, Some(0));
    assert_eq!(f.records.board(BoardKey { mode: ModeId::Carrera, variant: 0, standard: false }).len(), 1);
    assert!(f.records.board(BoardKey { mode: ModeId::Carrera, variant: 0, standard: true }).is_empty());
    // A look is not a rule: ghost off stays standard.
    let mut g = Session::new(start(ModeId::Carrera, 0, 3, &[(SettingId::Ghost, 0)]));
    bot_play(&mut g, 0, 10 * MINUTE, 50 * MS);
    assert!(g.outcome().unwrap().standard);
    let mut q = Session::new(start(ModeId::Vela, 0, 3, &[]));
    bot_play(&mut q, 0, 20 * SECOND, 50 * MS);
    q.quit(20 * SECOND);
    assert_eq!(f.finish_run(&q, 2).rank, None);
    assert!(f.records.board(BoardKey { mode: ModeId::Vela, variant: 0, standard: true }).is_empty());
    assert_eq!(f.lifetime.games[ModeId::Carrera as usize], 1);
    assert_eq!(f.lifetime.games[ModeId::Vela as usize], 1);
    assert_eq!(f.lifetime.lines, (s.stats().lines + q.stats().lines) as u64);
    // A run still going saves nothing.
    let live = Session::new(start(ModeId::Vela, 0, 3, &[]));
    assert_eq!(f.finish_run(&live, 3).rank, None);
    assert_eq!(f.lifetime.games[ModeId::Vela as usize], 1);
}

#[test]
fn practice_keeps_no_replay() {
    let mut f = SaveFile::new();
    let mut s = Session::new(start(ModeId::Taller, 0, 3, &[]));
    bot_play(&mut s, 0, 5 * SECOND, 50 * MS);
    s.quit(5 * SECOND);
    let saved = f.finish_run(&s, 1);
    assert_eq!((saved.rank, saved.replay), (None, None));
    assert!(f.replays.is_empty());
}
