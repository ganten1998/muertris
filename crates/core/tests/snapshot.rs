//! Snapshots (DESIGN.md 5.1, 5.3): `decode(encode(g)) == g` at any moment, every byte string `decode` accepts is
//! the encoding of the game it gives, and damaged bytes are refused rather than misread.

mod common;

use common::*;
use game_core::{Game, Micros, Phase, Rng, SECOND};

fn bytes(g: &Game) -> Vec<u8> {
    let mut buf = [0u8; Game::SNAPSHOT_MAX];
    let n = g.encode(&mut buf);
    buf[..n].to_vec()
}

/// Games at many moments of many random streams, in every phase.
fn sample_games() -> Vec<Game> {
    let mut out = Vec::new();
    for seed in 0..150u64 {
        let s = random_stream(seed, 200);
        let mut g = s.game();
        out.push(g.clone());
        for (i, &(t, op)) in s.steps.iter().enumerate() {
            apply(&mut g, t, op, &mut ());
            if i % 5 == 0 {
                out.push(g.clone());
            }
            if i % 40 == 0 {
                // (stopped in whatever phase it was in, with the piece kept)
                let mut h = g.clone();
                h.stop(t);
                out.push(h);
            }
        }
    }
    out
}

/// Byte offsets in the layout of versions 2 and 3, for the refusals below. (The layout is versioned: a change to it
/// changes SNAPSHOT_VERSION and these together. Version 3 is version 2's layout for a game whose pieces enter above
/// the field: the version byte is the entry rule.)
const VISIBLE_ROWS: usize = 1;
const KICKS: usize = 2;
const RANDOMIZER: usize = 7;
const GRAVITY: usize = 9;
const MOVE_RESETS: usize = 26;
const PHASE: usize = 76;
const BOARD: usize = 78;
const QUEUE: usize = 278;
const ACTIVE: usize = 321;
const HOLD: usize = 326;
const HELD_TURN: usize = 328;
const SOFT: usize = 330;
const CLEARING: usize = 332;
const LAST_TURN: usize = 379;
const ENTERED: usize = 383;
const PENDING_LEN: usize = 400;
const PENDING: usize = 402;
const COMBO: usize = 450;
const LEN: usize = 463;

#[test]
fn a_snapshot_restores_the_same_game_in_every_phase() {
    let games = sample_games();
    let mut phases = [0u32; 6];
    for g in &games {
        let b = bytes(g);
        // (an Arcade game's ends with a byte more: whether its drop key works)
        assert_eq!(b.len(), LEN + g.rules().arcade as usize, "one fixed layout");
        let back = Game::decode(&b).expect("decodes");
        assert_eq!(&back, g);
        assert_eq!(bytes(&back), b);
        assert_eq!(back.digest(), g.digest());
        phases[match g.phase() {
            Phase::Ready => 0,
            Phase::Falling => 1,
            Phase::Entry => 2,
            Phase::Clearing => 3,
            Phase::Over(_) => 4,
            Phase::Stopped => 5,
        }] += 1;
    }
    assert!(phases.iter().all(|&n| n > 20), "games per phase: {phases:?}");
}

#[test]
fn a_restored_game_plays_on_exactly_as_the_original() {
    for seed in 0..100u64 {
        let s = random_stream(seed, 200);
        let mid = s.steps.len() / 2;
        let mut a = s.game();
        let mut log_a = Log::default();
        for &(t, op) in &s.steps[..mid] {
            apply(&mut a, t, op, &mut log_a);
        }
        let mut b = Game::decode(&bytes(&a)).unwrap();
        let mut log_b = Log::default();
        log_a.take();
        for &(t, op) in &s.steps[mid..] {
            apply(&mut a, t, op, &mut log_a);
            apply(&mut b, t, op, &mut log_b);
            assert_eq!(a.digest(), b.digest(), "stream {seed} at {t}");
        }
        assert_eq!(log_a.0, log_b.0, "stream {seed}");
    }
}

#[test]
fn damaged_snapshots_are_refused() {
    let games = sample_games();
    let new = |g: &Game| g.rules().whole_lock_out && !g.rules().arcade;
    let falling = games.iter().find(|g| g.phase() == Phase::Falling && g.hold().is_some() && new(g)).unwrap();
    let good = bytes(falling);
    assert!(Game::decode(&good).is_some());
    let refused = |what: &str, change: &dyn Fn(&mut Vec<u8>)| {
        let mut b = good.clone();
        change(&mut b);
        assert!(Game::decode(&b).is_none(), "{what} was accepted");
    };
    refused("nothing", &|b| b.clear());
    refused("the version before", &|b| b[0] = 1);
    refused("an Arcade game's version", &|b| b[0] = 5);
    refused("another version", &|b| b[0] = 6);
    refused("a trailing byte", &|b| b.push(0));
    for n in 0..LEN {
        assert!(Game::decode(&good[..n]).is_none(), "cut at {n}");
    }
    // (the version byte is the entry and lock out rules: 3 and 2 read the same bytes as a game of engines 3 to 5
    // and one of the old rule, and write them back as they were, so their replays end on the digests they were
    // recorded with)
    assert_eq!(good[0], 4, "a game entering above, locked out wholly above");
    let mut any_cell = good.clone();
    any_cell[0] = 3;
    let g = Game::decode(&any_cell).expect("engines 3 to 5's version");
    assert!(g.rules().enter_above && !g.rules().whole_lock_out);
    assert_eq!(bytes(&g), any_cell);
    let mut classic = good.clone();
    classic[0] = 2;
    let g = Game::decode(&classic).expect("the old rule's version");
    assert!(!g.rules().enter_above && !g.rules().whole_lock_out);
    assert_eq!(bytes(&g), classic);
    refused("19 visible rows", &|b| b[VISIBLE_ROWS] = 19);
    refused("25 visible rows", &|b| b[VISIBLE_ROWS] = 25);
    refused("a third kick table", &|b| b[KICKS] = 2);
    refused("a fourth randomizer", &|b| b[RANDOMIZER] = 3);
    refused("a fourth gravity", &|b| b[GRAVITY] = 3);
    refused("a third kind of reset count", &|b| b[MOVE_RESETS] = 2);
    refused("a seventh phase", &|b| b[PHASE] = 6);
    refused("a fourth top out", &|b| (b[PHASE], b[PHASE + 1]) = (4, 3));
    refused("a cell 9", &|b| b[BOARD + 50] = 0x90);
    refused("a queue on another randomizer", &|b| b[RANDOMIZER] = (b[RANDOMIZER] + 1) % 3);
    refused("an eighth piece in the queue", &|b| b[QUEUE + 18] = 7);
    refused("an eighth piece in play", &|b| b[ACTIVE + 1] = 7);
    refused("a piece in play inside the stack", &|b| b[BOARD..BOARD + 200].fill(0x88));
    // (the same full board with no piece in play is a state decode takes: the overlap was the fault)
    let mut b = good.clone();
    b[BOARD..BOARD + 200].fill(0x88);
    b[ACTIVE..ACTIVE + 5].fill(0);
    b[ENTERED..ENTERED + 17].fill(0);
    b[PHASE] = 2;
    assert!(Game::decode(&b).is_some());
    refused("an entry with no piece in play", &|b| {
        b[ACTIVE..ACTIVE + 5].fill(0);
        b[PHASE] = 2;
    });
    refused("falling with no piece", &|b| b[ACTIVE..ACTIVE + 5].fill(0));
    refused("an eighth piece held", &|b| b[HOLD] = 8);
    refused("a fourth turn held", &|b| b[HELD_TURN] = 4);
    refused("soft drop factor 0", &|b| (b[SOFT], b[SOFT + 1]) = (1, 0));
    refused("soft drop factor 41", &|b| (b[SOFT], b[SOFT + 1]) = (1, 41));
    refused("a row past the top clearing", &|b| b[CLEARING + 5] = 1);
    refused("an eighth kick", &|b| b[LAST_TURN..LAST_TURN + 3].copy_from_slice(&[1, 0, 7]));
    refused("41 rows waiting", &|b| b[PENDING_LEN] = 41);
    refused("a hole past the rows waiting", &|b| b[PENDING + 39] = 3);
    refused("a combo flag 2", &|b| b[COMBO] = 2);
    refused("an entry flag 2", &|b| b[ENTERED] = 2);
    refused("an entry with no flag", &|b| b[ENTERED] = 0);
    refused("an entry of an eighth piece", &|b| b[ENTERED + 9] = 7);
    refused("an entry that settled as another piece", &|b| b[ENTERED + 13] = (b[ENTERED + 9] + 1) % 7);
    // (a piece in play always has its entry, and it is that piece)
    assert_eq!(good[ENTERED], 1);
    assert_eq!(good[ENTERED + 9], good[ACTIVE + 1]);
    refused("an entry of another piece", &|b| {
        let p = (b[ENTERED + 9] + 1) % 7;
        (b[ENTERED + 9], b[ENTERED + 13]) = (p, p);
    });
    // (and a piece in play outside the phases that have one)
    let entry = games.iter().find(|g| g.phase() == Phase::Entry).unwrap();
    let mut b = bytes(entry);
    b[ACTIVE..ACTIVE + 5].copy_from_slice(&good[ACTIVE..ACTIVE + 5]);
    assert!(Game::decode(&b).is_none(), "a piece in play during the entry delay");
}

#[test]
fn whatever_decode_accepts_is_canonical_and_plays_safely() {
    // Random damage to real snapshots: most is refused; what is accepted must encode to the same bytes, and the
    // game must take commands and time without panicking. (Clocks near the end of u64 are out of scope: a host
    // counts microseconds from the start of a game.)
    let games = sample_games();
    let mut r = Rng::new(3, 3);
    let mut accepted = 0;
    for i in 0..20_000 {
        let g = &games[i % games.len()];
        let mut b = bytes(g);
        for _ in 0..1 + r.below(3) {
            let at = r.below(b.len() as u32) as usize;
            b[at] = if r.below(2) == 0 { r.next_u32() as u8 } else { b[at] ^ (1 << r.below(8)) };
        }
        let Some(mut h) = Game::decode(&b) else { continue };
        accepted += 1;
        assert_eq!(bytes(&h), b, "accepted bytes re-encode as they were");
        if h.now() > 1 << 50 {
            continue;
        }
        let mut t: Micros = h.now();
        for _ in 0..30 {
            t += r.below(300_000) as Micros;
            let op = [
                Op::Cmd(game_core::Command::Rotate(game_core::Turn::Cw)),
                Op::Cmd(game_core::Command::Shift(game_core::Dir::Left)),
                Op::Cmd(game_core::Command::HardDrop),
                Op::Cmd(game_core::Command::Hold),
                Op::Garbage(2, 1),
                Op::Advance,
            ][r.below(6) as usize];
            apply(&mut h, t, op, &mut ());
        }
        h.advance(t + 10 * SECOND, &mut ());
    }
    assert!(accepted > 1_000, "{accepted} accepted");
}
