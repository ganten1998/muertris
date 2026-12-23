//! The audit of the finesse coach's fewest keys (DESIGN.md 7.15).
//!
//! The coach judges a lock's presses as two counts: its moves (left, right, the turns) and its drop (the hard drop
//! key, soft drop). A drill is right when the piece rests on its place with no more moves than the place's fewest and
//! a drop of the style's own (7.13). The claim audited: each place's shown moves are the fewest that put its piece
//! there with keys alone (nothing waits for the lock delay or gravity to do a key's work, and a held direction goes
//! to the wall), in every setting that can change where a piece goes. Proven three ways: a search of the audit's own
//! over every key and every way of holding keys, written from the engine's calls and never the coach's solver
//! (`audit::fewest`); every shown key list played as timed presses through real coach runs; and every timed play of
//! a few presses through the real session. The Arcade style's drop key does not lock, and moves may follow it: they
//! save none on the empty field, so both ways of dropping have the one fewest, and both are proven. What beats the
//! coach's fewest moves (a wait, a hold let go between repeats) is pinned place by place, and the coach judges each
//! such play right.

mod audit;
mod common;

use audit::*;
use game_core::{Kicks, Micros, Piece, Rot, Rules, MS, SECOND};
use game_handling::Action;
use game_play::finesse::{self, Drill, Move, Program, ProgramKind, Step, SPOTS};
use game_play::save::SaveFile;
use game_play::session::Session;

/// The I lying against the left wall (left held, the drop), two columns left of where it enters (two taps), and
/// where it enters (the drop alone).
const I_WALL: u8 = 0;
const I_TWO_LEFT: u8 = 1;
const I_ENTRY: u8 = 3;
/// The T pointing right in columns 3 and 4: a turn (right; in the Arcade style left) and a tap left, or, in the
/// Standard style, one turn on the floor, where it kicks a column left. One column right of it, the turn alone.
const T_RIGHT_3: u8 = 26 + 8 + 3;
const T_RIGHT_4: u8 = T_RIGHT_3 + 1;

/// The places a turn on the floor takes a move under the coach's fewest: the turn kicks the piece a column, a tap's
/// work. With standard kicks and half turns; without half turns, FLOOR_TURNS_QUARTER. (The Arcade style's turns kick
/// nothing on the empty field but at the walls.)
const FLOOR_TURNS: [u8; 20] =
    [10, 13, 36, 37, 41, 52, 55, 56, 104, 105, 109, 120, 123, 124, 138, 139, 143, 154, 157, 158];
const FLOOR_TURNS_QUARTER: [u8; 35] = [
    10, 13, 36, 37, 41, 44, 45, 47, 48, 49, 52, 55, 56, 104, 105, 109, 112, 113, 115, 116, 117, 120, 123, 124, 138,
    139, 143, 146, 147, 149, 150, 151, 154, 157, 158,
];

/// The places whose bound with `free` is under the coach's fewest moves; and that it is never over, nor more than one
/// move under.
fn places_under(rules: &Rules, free: Freedom) -> Vec<u8> {
    let (t, b) = (table(rules), bound_of(rules, free));
    for i in 0..SPOTS {
        assert!(b[i].moves <= t[i] && t[i] <= b[i].moves + 1, "place {i}: {:?} against {}, {free:?}", b[i], t[i]);
    }
    (0..SPOTS as u8).filter(|&i| b[i as usize].moves < t[i as usize]).collect()
}

/// The style's model's own fewest moves of every place (tools/arcade-model, `vectors/arcade/fewest.txt`; the same at
/// both heights): with no drop key, with it, and with holds let go early.
fn models_fewest() -> Vec<[u8; 3]> {
    let mut out = vec![[u8::MAX; 3]; SPOTS];
    for line in include_str!("vectors/arcade/fewest.txt").lines().filter(|l| !l.starts_with('#')) {
        let (place, moves) = line.split_once(" = ").expect("a place = its moves");
        let (piece, cells) = place.split_once(' ').expect("a piece and its cells");
        let piece = Piece::ALL.into_iter().find(|p| format!("{p:?}") == piece).expect("a piece");
        let mut at = cells.split(',').map(|c| {
            let (x, y) = c.split_once('.').expect("a cell");
            (x.parse().unwrap(), y.parse().unwrap())
        });
        let i = finesse::spot_of(piece, &std::array::from_fn(|_| at.next().expect("four cells"))).expect("a place");
        let mut n = moves.split(' ').map(|n| n.parse().unwrap());
        assert_eq!(out[i as usize], [u8::MAX; 3], "each place once");
        out[i as usize] = std::array::from_fn(|_| n.next().expect("three numbers"));
    }
    assert!(out.iter().flatten().all(|&n| n < u8::MAX), "every place");
    out
}

// ---- 1. No shorter way

/// No fewer moves with keys alone, and each of the coach's numbers exact. The audit's search, over every key and every
/// way of holding keys with a drop of the style's own. Standard, in each of the 24 combinations of the rules that can
/// move a piece on the empty field (20, 22 and 24 rows; standard kicks and none; half turns; initial rotation): every
/// place's fewest moves are the coach's, and the drop they need is one key, the hard drop (with keys alone nothing else
/// locks). Arcade, at both heights, with initial rotation and without: the coach's by each way of dropping, soft drop
/// alone (one key) and the drop key, which moves may follow, then soft drop (two).
#[test]
fn moves_alone_never_beat_the_coachs_fewest() {
    let mut checked = 0;
    for rules in every_rules() {
        let b = bound_of(&rules, Freedom::keys(false));
        assert!(b.iter().all(|l| l.drops == 1), "{rules:?}");
        assert_eq!(places_under(&rules, Freedom::keys(false)), [], "{rules:?}");
        assert_eq!(bound_of(&rules, Freedom::keys(false).way(true)), b, "Standard: the hard drop's");
        checked += SPOTS;
    }
    for rules in every_arcade_rules() {
        for (drop_key, drops) in [(false, 1), (true, 2)] {
            let free = Freedom::keys(true).way(drop_key);
            assert!(bound_of(&rules, free).iter().all(|l| l.drops == drops), "drop key {drop_key}, {rules:?}");
            assert_eq!(places_under(&rules, free), [], "drop key {drop_key}, {rules:?}");
            checked += SPOTS;
        }
    }
    assert_eq!(checked, (24 + 8) * SPOTS);
}

/// The Arcade style's fewest are its model's, place by place, the coach's and the audit's own search's alike: with no
/// drop key and with it, the same, and with holds let go early.
#[test]
fn arcades_fewest_are_the_models() {
    let model = models_fewest();
    for rules in every_arcade_rules() {
        let keys = Freedom::keys(true);
        let ways = [keys.way(false), keys.way(true), Freedom { partial: true, ..keys }].map(|f| bound_of(&rules, f));
        for (i, (want, coach)) in model.iter().zip(table(&rules)).enumerate() {
            assert_eq!(coach, want[0], "place {i}, {rules:?}");
            assert_eq!([0, 1, 2].map(|w| ways[w][i].moves), *want, "place {i}, {rules:?}");
        }
    }
}

/// What else beats the coach's fewest moves, place by place, and by one move at most (7.15). Standard: the lock delay
/// after a turn on the floor (FLOOR_TURNS; FLOOR_TURNS_QUARTER without half turns; none without kicks, which turn
/// nothing on the floor); Slow gravity, the same places (gravity brings the piece to the floor, where it turns), with
/// no drop key at all; a hold let go between two repeats (ARR over 0): 50 places. Arcade: no wait saves a move, as no
/// turn on the floor kicks; a hold let go early does at 57 places. The coach judges each such play right (fewer moves
/// are right, 7.13), as the timed search shows in coach runs.
#[test]
fn waits_and_short_holds_beat_the_coachs_fewest_at_known_places() {
    let under = |rules: &Rules| {
        let keys = Freedom::keys(rules.arcade);
        let wait = Freedom { lock_wait: true, ..keys };
        let slow = Freedom { gravity: true, ..wait };
        assert!(bound_of(rules, slow).iter().all(|l| l.drops == 0), "gravity and the lock delay drop the piece");
        let short = places_under(rules, Freedom { partial: true, ..keys }).len();
        (places_under(rules, wait), places_under(rules, slow), short)
    };
    for (half, floor) in [(true, &FLOOR_TURNS[..]), (false, &FLOOR_TURNS_QUARTER)] {
        let (wait, slow, short) = under(&coach_rules(22, Kicks::Standard, half, false));
        assert_eq!((&wait[..], &slow[..]), (floor, floor), "half turns {half}");
        assert!(!half || short == 50, "{short}");
        assert_eq!(under(&coach_rules(22, Kicks::None, half, false)), (vec![], vec![], 50));
    }
    for rules in every_arcade_rules() {
        assert_eq!(under(&rules), (vec![], vec![], 57), "{rules:?}");
    }
}

// ---- 2. The shown keys work

/// Plays every place of a whole coach run with its shown keys and checks each drill: its place, right, and counted
/// at exactly as many presses as shown; the shown moves the coach's fewest, every one before the drop, and the style's
/// drop as the coach shows it: Standard the hard drop, Arcade the drop key and then soft drop.
fn check_program(setup: &Setup) -> Vec<Played> {
    let table = table(&setup.rules());
    let plays = play_program(setup);
    for (i, p) in plays.iter().enumerate() {
        let d = p.drill;
        let n = p.keys.count();
        assert_eq!((d.spot as usize, d.right_spot, d.keys, d.fewest), (i, true, n, n), "{setup:?} {:?}", p.keys);
        assert!(d.correct());
        let (moves, drop) = p.keys.steps().split_at(table[i] as usize);
        assert!(moves.iter().all(|s| matches!(s, Step::Move(_))), "{setup:?} place {i}: {moves:?}");
        assert_eq!(drop, if setup.arcade { &[Step::Drop, Step::Lock][..] } else { &[Step::Drop] }, "place {i}");
    }
    plays
}

/// DAS and ARR at the fastest and slowest each allows, and the defaults.
const HANDLING: [(u32, u32); 5] = [(100, 0), (50, 0), (500, 0), (50, 200), (500, 200)];

/// The shown keys work on the real game: every place's shown key list, played through a real coach run as a player
/// presses it (a tap let go before DAS; a hold held until the piece stands at the wall; the drop key tapped; soft drop
/// let go a while after the piece locks, the next one in play), lands its piece in its place in exactly that many
/// presses, judged right. Standard:
/// every combination of half turns, initial rotation, kicks and height, at each DAS and ARR of HANDLING, with no
/// gravity and with Slow: 160 runs of 162 drills. Then DCD at its longest, soft drop at its slowest and instant, an
/// entry delay with the turns marked as held pressed before each piece enters, and the shortest lock delay with no
/// move resets: 6 runs more. Arcade: the same, half turns and kicks each at both of its choices but one with the other,
/// as neither does anything there: 85 runs.
#[test]
fn every_shown_key_list_lands_its_piece_in_as_many_presses() {
    let d = Setup::DEFAULT;
    let mut setups = vec![
        Setup { dcd: 200, das: 50, arr: 33, ..d },
        Setup { sdf: 1, ..d },
        Setup { sdf: 41, ..d },
        Setup { entry_delay: 300, ir: true, ..d },
        Setup { entry_delay: 300, ir: true, half: false, slow: true, ..d },
        Setup { lock_delay: 100, resets: 0, slow: true, das: 500, arr: 200, ..d },
    ];
    for bits in 0..32u32 {
        let bit = |k: u32| bits & (1 << k) != 0;
        let with = |(das, arr)| Setup {
            slow: bit(0),
            half: bit(1),
            ir: bit(2),
            no_kicks: bit(3),
            tall: bit(4),
            das,
            arr,
            ..d
        };
        setups.extend(HANDLING.map(with));
    }
    assert_eq!(setups.len(), 166);
    let arcade = setups.iter().filter(|s| s.half != s.no_kicks);
    let arcade: Vec<Setup> = arcade.map(|s| Setup { arcade: true, ..*s }).collect();
    assert_eq!(arcade.len(), 85);
    for setup in setups.iter().chain(&arcade) {
        check_program(setup);
    }
}

// ---- 3. Timing cannot beat the model

/// Every timed play of up to `most` presses of `setup` (`audit::timed_search`), its presses counted by kind as the
/// session counts them, those with a drop of the style's own: none comes under the audit's bound in moves (with the
/// waits and short holds the setup allows); each under the coach's fewest moves is played again in a coach run,
/// which finds the same place and the same presses, and judges it right; and every place whose bound is within the
/// search's reach is reached at its bound. The plays run.
fn check_timed(setup: &Setup, most: usize) -> usize {
    let rules = setup.rules();
    let t = table(&rules);
    let b = Bounds::of(&rules, setup.freedom());
    let r = timed_search(setup, most, &t, &b);
    assert!(r.under_model.is_empty(), "{setup:?}: under the bound: {:?}", r.under_model.first());
    for w in &r.under_table {
        let d = coach_timed(setup, w.place, &w.presses).expect("the coach's piece locks too");
        assert_eq!((d.spot, d.right_spot, d.keys as u32), (w.place, true, w.counted.total()), "{setup:?} {w:?}");
        assert!(d.correct(), "{setup:?} {w:?}");
    }
    for (i, (bound, real)) in b.either.iter().zip(&r.real).enumerate() {
        if bound.presses() <= most as u32 {
            assert_eq!(real.moves, bound.moves, "{setup:?}: place {i} not reached at its bound {bound:?}");
        }
    }
    // (each way of dropping reaches its own bound too: with the drop key, and with none; but soft drop Instant,
    // which leaves no moment to turn while it brings the piece down, where the model's bound with no drop key is
    // only a bound)
    for (way, (bounds, reals)) in b.by_way.iter().zip(&r.real_by_way).enumerate() {
        if way == 0 && setup.sdf >= 41 {
            continue;
        }
        for (i, (bound, real)) in bounds.iter().zip(reals).enumerate() {
            if bound.presses() <= most as u32 {
                assert_eq!(real.moves, bound.moves, "{setup:?}: place {i}, drop key {way}: {bound:?}");
            }
        }
    }
    r.plays
}

/// `check_timed` of each setup, each on a thread of its own: the plays of each.
fn check_all(setups: &[Setup], most: usize) -> Vec<usize> {
    std::thread::scope(|sc| {
        let runs: Vec<_> = setups.iter().map(|s| sc.spawn(move || check_timed(s, most))).collect();
        runs.into_iter().map(|r| r.join().expect("a setup's search")).collect()
    })
}

/// The setups the gate searches: each style at the defaults, and one or two settings moved at a time.
fn gate_timed() -> Vec<Setup> {
    let d = Setup::DEFAULT;
    let mut setups = vec![
        d,
        Setup { arr: 33, ..d },
        Setup { slow: true, ..d },
        Setup { half: false, ir: true, ..d },
        Setup { no_kicks: true, tall: true, ..d },
        Setup { das: 500, dcd: 200, ..d },
        Setup { sdf: 41, ..d },
    ];
    setups.extend(setups.clone().into_iter().map(|s| Setup { arcade: true, ..s }));
    setups
}

/// Timing cannot beat the model, up to two presses (the gate's bound; three in the test below): every play of up
/// to two presses, each a turn, the drop key, or a direction or soft drop tapped, held to each later moment or to the
/// end, at each of the moments `audit::moments` names (before the piece enters, as it enters, during DAS, at each
/// column of a hold's travel, one row over the floor and on it), two at one moment in either order.
#[test]
fn no_timed_play_of_two_presses_comes_under_the_bound() {
    let plays: usize = check_all(&gate_timed(), 2).iter().sum();
    println!("{plays} timed plays of up to two presses in {} setups", gate_timed().len());
    assert!(plays > 100_000, "{plays}");
}

/// The same up to three presses, in more setups. Slow in a debug build: `cargo test --release -p game-play --test
/// finesse_audit -- --ignored --nocapture`.
#[test]
#[ignore]
fn no_timed_play_of_three_presses_comes_under_the_bound() {
    let d = Setup::DEFAULT;
    let mut setups = gate_timed();
    setups.extend([
        Setup { half: false, ..d },
        Setup { ir: true, ..d },
        Setup { no_kicks: true, ..d },
        Setup { tall: true, ..d },
        Setup { das: 50, ..d },
        Setup { sdf: 1, ..d },
        Setup { lock_delay: 100, resets: 0, ..d },
    ]);
    let start = std::time::Instant::now();
    let each = check_all(&setups, 3);
    for (n, s) in each.iter().zip(&setups) {
        println!("{n} plays: {s:?}");
    }
    let plays: usize = each.iter().sum();
    println!("{plays} timed plays of up to three presses in {} setups, {:?}", setups.len(), start.elapsed());
}

// ---- 4. Counting

fn coach_of(setup: &Setup, drills: &[u8]) -> Session {
    let mut s = setup.coach();
    assert!(s.set_program(Program { kind: ProgramKind::Weak, drills: drills.to_vec() }));
    s
}

fn tap(s: &mut Session, t: Micros, a: Action) {
    key(s, t, a, t + TAP);
}

fn drills(s: &Session) -> Vec<Drill> {
    s.coach().unwrap().done.clone()
}

fn counts(s: &Session) -> Vec<(u8, u8, bool)> {
    drills(s).iter().map(|d| (d.keys, d.fewest, d.correct())).collect()
}

/// The moment the next drill's piece is in play, from `t`.
fn next_piece(s: &mut Session, t: Micros) -> Micros {
    until(s, t, 5 * SECOND, |s| s.game().active().is_some())
}

/// The moment a drill more is done, from `t`.
fn next_done(s: &mut Session, t: Micros) -> Micros {
    let n = drills(s).len();
    until(s, t, 60 * SECOND, |s| drills(s).len() > n)
}

/// Soft drop pressed at `t` and held until a drill more is done (and let go at that moment): the moment.
fn soft_until_lock(s: &mut Session, t: Micros) -> Micros {
    let n = drills(s).len();
    s.press(t, Action::SoftDrop);
    let at = until(s, t, 60 * SECOND, |s| drills(s).len() > n);
    s.release(at, Action::SoftDrop);
    at
}

/// Drops and locks the piece in play at `t`, as the shown keys end in each style: the hard drop; the drop key, then
/// soft drop. The moment it locked.
fn drop_now(s: &mut Session, setup: &Setup, t: Micros) -> Micros {
    tap(s, t, Action::HardDrop);
    if setup.arcade {
        soft_until_lock(s, t + 50 * MS)
    } else {
        t
    }
}

/// Plays each drill of `s` with one of `plays`, from the moment its piece is in play; each returns the moment of its
/// last key, which locks the piece or leaves it to the lock delay. The moment the last is done.
/// A drill's play: its keys from the moment its piece is in play, and the moment of its last key.
type Play<'a> = &'a dyn Fn(&mut Session, Micros) -> Micros;

fn play_each(s: &mut Session, plays: &[Play]) -> Micros {
    let mut t = ENTRY;
    for p in plays {
        t = next_piece(s, t);
        let n = drills(s).len();
        let end = p(s, t);
        t = until(s, end, 60 * SECOND, |s| drills(s).len() > n) + 50 * MS;
    }
    t
}

/// Left held to the wall from `t`: let go 300 ms later, past DAS.
fn wall_left(s: &mut Session, t: Micros) {
    key(s, t, Action::Left, t + 300 * MS);
}

/// A tap at `t`: the moment after it.
fn tapped(s: &mut Session, t: Micros, a: Action) -> Micros {
    tap(s, t, a);
    t + TAP
}

/// The drops of each style, as the session counts and judges them, on the I against the left wall (left held, one
/// move). Standard, clean: the hard drop; soft drop held and the lock delay's wait. At fault: soft drop then the hard
/// drop; soft drop twice; one wasted move with either clean drop. Arcade (shown: the drop key, then soft drop),
/// clean: the drop key then soft drop; soft drop held alone; the drop key and the lock delay's wait. At fault: soft
/// drop twice; the drop key twice; one wasted move with either of the first two. A drill's `fewest` is the fewest
/// keys with the drop it used when that drop is the style's own.
#[test]
fn the_drops_of_each_style() {
    let at = |ms: u64| ms * MS;
    let wasted = |s: &mut Session, t: Micros| tap(s, t + at(350), Action::Left);
    let mut s = coach_of(&Setup::DEFAULT, &[I_WALL; 6]);
    assert_eq!(s.view().coach.unwrap().target.unwrap().1.steps(), [Step::Move(Move::LeftWall), Step::Drop]);
    play_each(
        &mut s,
        &[
            &|s, t| {
                wall_left(s, t);
                tapped(s, t + at(400), Action::HardDrop)
            },
            &|s, t| {
                wall_left(s, t);
                soft_until_lock(s, t + at(400))
            },
            &|s, t| {
                wall_left(s, t);
                tap(s, t + at(400), Action::SoftDrop);
                tapped(s, t + at(450), Action::HardDrop)
            },
            &|s, t| {
                wall_left(s, t);
                tap(s, t + at(400), Action::SoftDrop);
                soft_until_lock(s, t + at(450))
            },
            &|s, t| {
                wall_left(s, t);
                wasted(s, t);
                tapped(s, t + at(400), Action::HardDrop)
            },
            &|s, t| {
                wall_left(s, t);
                wasted(s, t);
                soft_until_lock(s, t + at(400))
            },
        ],
    );
    let clean = (2, 2, true);
    assert_eq!(counts(&s), [clean, clean, (3, 2, false), (3, 2, false), (3, 2, false), (3, 2, false)]);

    let mut s = coach_of(&Setup { arcade: true, ..Setup::DEFAULT }, &[I_WALL; 7]);
    let shown = s.view().coach.unwrap().target.unwrap().1;
    assert_eq!(shown.steps(), [Step::Move(Move::LeftWall), Step::Drop, Step::Lock]);
    play_each(
        &mut s,
        &[
            &|s, t| {
                wall_left(s, t);
                tap(s, t + at(400), Action::HardDrop);
                soft_until_lock(s, t + at(450))
            },
            &|s, t| {
                wall_left(s, t);
                soft_until_lock(s, t + at(400))
            },
            &|s, t| {
                wall_left(s, t);
                tapped(s, t + at(400), Action::HardDrop)
            },
            &|s, t| {
                wall_left(s, t);
                tap(s, t + at(400), Action::SoftDrop);
                soft_until_lock(s, t + at(450))
            },
            &|s, t| {
                wall_left(s, t);
                tap(s, t + at(400), Action::HardDrop);
                tapped(s, t + at(450), Action::HardDrop)
            },
            &|s, t| {
                wall_left(s, t);
                wasted(s, t);
                tap(s, t + at(400), Action::HardDrop);
                soft_until_lock(s, t + at(450))
            },
            &|s, t| {
                wall_left(s, t);
                wasted(s, t);
                soft_until_lock(s, t + at(400))
            },
        ],
    );
    assert_eq!(counts(&s)[..3], [(3, 3, true), (2, 2, true), (2, 2, true)]);
    assert_eq!(counts(&s)[3..], [(3, 2, false), (3, 2, false), (4, 3, false), (3, 2, false)]);
}

/// Keys pressed around the piece's entry, as the session counts them. A key pressed during the countdown or an
/// entry delay counts for the drill to come. A direction still held as the piece enters moves it a column at once
/// (6.2). A tap let go before the piece entered counts and moves nothing (6.2: a press for a piece not yet seen does
/// not place it). The hold key is off in the coach: a press counts as a move, and does nothing.
#[test]
fn keys_around_the_entry_and_the_hold_key() {
    for arcade in [false, true] {
        let setup = Setup { arcade, entry_delay: 300, ..Setup::DEFAULT };
        let mut s = coach_of(&setup, &[2, 2, I_ENTRY]);
        // The countdown: left pressed before the first piece and held into its entry, the drop. The fewest.
        s.press(ENTRY - 50 * MS, Action::Left);
        s.release(ENTRY + 10 * MS, Action::Left);
        let t = drop_now(&mut s, &setup, ENTRY + 100 * MS);
        // The entry delay: a tap let go before the piece entered, then a tap after, the drop: one over.
        let t = t + 100 * MS;
        tap(&mut s, t, Action::Left);
        let t = next_piece(&mut s, t);
        tap(&mut s, t + 50 * MS, Action::Left);
        let t = drop_now(&mut s, &setup, t + 100 * MS);
        // The hold key, then the drop: one over.
        let t = next_piece(&mut s, t);
        tap(&mut s, t, Action::Hold);
        drop_now(&mut s, &setup, t + 100 * MS);
        let k: Vec<(u8, u8, u8, bool)> = drills(&s).iter().map(|d| (d.spot, d.keys, d.fewest, d.correct())).collect();
        let n = arcade as u8;
        assert_eq!(k, [(2, 2 + n, 2 + n, true), (2, 3 + n, 2 + n, false), (I_ENTRY, 2 + n, 1 + n, false)]);
    }
}

/// A key held from the drill before into the next counts for the next too, once, when it acts on its piece: a turn
/// held into the entry that turns it; a direction that moves it; soft drop that locks it. So left held through
/// a lock takes the next I to the wall, one move: with a needless tap at the wall, two moves, at fault; with the drop
/// alone, clean. Soft drop held through a lock drops and locks the next I where it enters: one soft drop, clean.
#[test]
fn a_key_held_into_the_next_drill() {
    for arcade in [false, true] {
        let setup = Setup { arcade, ..Setup::DEFAULT };
        // (the keys of the shown drop)
        let n = 1 + arcade as u8;
        let mut s = coach_of(&setup, &[I_WALL, I_WALL, I_ENTRY]);
        // Left held through the first lock: the next I goes to the left wall as it enters.
        let t = next_piece(&mut s, ENTRY);
        s.press(t, Action::Left);
        let t = drop_now(&mut s, &setup, t + 300 * MS);
        let t = next_piece(&mut s, t);
        assert_eq!(s.game().active().unwrap().x, 0, "the next I against the left wall at once");
        // Left let go, a needless tap left at the wall, then soft drop held through this lock and the next.
        s.release(t + 10 * MS, Action::Left);
        tap(&mut s, t + 50 * MS, Action::Left);
        s.press(t + 150 * MS, Action::SoftDrop);
        let end = until(&mut s, t + 150 * MS, 60 * SECOND, |s| s.outcome().is_some());
        s.release(end, Action::SoftDrop);
        assert_eq!(drills(&s)[2].spot, I_ENTRY);
        assert_eq!(counts(&s), [(1 + n, 1 + n, true), (3, 2, false), (1, 1, true)]);

        // Left held through the lock, and the drop alone: clean.
        let mut s = coach_of(&setup, &[I_WALL, I_WALL]);
        let t = next_piece(&mut s, ENTRY);
        s.press(t, Action::Left);
        let t = drop_now(&mut s, &setup, t + 300 * MS);
        let t = next_piece(&mut s, t);
        s.release(t + 10 * MS, Action::Left);
        drop_now(&mut s, &setup, t + 50 * MS);
        assert_eq!(counts(&s), [(1 + n, 1 + n, true); 2]);
    }
}

/// A turn held through a lock turns the next Arcade piece and counts for it, on either of the two keys that turn left.
#[test]
fn either_left_key_turns_an_arcade_piece_as_it_enters() {
    let setup = Setup { arcade: true, ir: true, ..Setup::DEFAULT };
    let mut s = coach_of(&setup, &[T_RIGHT_4; 4]);
    let mut t = ENTRY;
    for a in [Action::RotateCcw, Action::Rotate180] {
        t = next_piece(&mut s, t);
        s.press(t, a);
        t = drop_now(&mut s, &setup, t + 50 * MS);
        t = next_piece(&mut s, t);
        assert_eq!(s.game().active().unwrap().rot, Rot::Right, "{a:?}: turned as it entered");
        s.release(t + 10 * MS, a);
        t = drop_now(&mut s, &setup, t + 50 * MS);
    }
    assert_eq!(counts(&s), [(3, 3, true); 4]);
}

// ---- 5. Ties

/// The drills of the two tests of ties: the I two columns left, the T pointing right a column left of where it turns
/// to, and there.
const TIES: [u8; 7] = [I_TWO_LEFT, I_TWO_LEFT, T_RIGHT_3, T_RIGHT_3, T_RIGHT_3, T_RIGHT_4, T_RIGHT_4];

/// The keys shown for the drill in play.
fn shown(s: &Session) -> Vec<Step> {
    s.view().coach.unwrap().target.unwrap().1.steps().to_vec()
}

/// The run's count and the save's book: every drill of TIES right, nothing missed.
fn all_right(s: &Session) {
    assert_eq!(s.coach().unwrap().fewest_count(), TIES.len());
    let mut f = SaveFile::new();
    f.finish_run(s, 1);
    let book = f.coach.book(s.game().rules());
    assert!(book.weak().is_empty());
    assert_eq!((book.misses(I_TWO_LEFT), book.streak(I_TWO_LEFT), book.streak(T_RIGHT_3)), (0, 2, 3));
}

/// Where two key lists are as short, a player using either is judged right, in the drill, the run's count and the
/// book the save keeps: the coach judges the counts and the place, never the list. The I two columns left: two taps
/// (shown), or left held and a tap back. The T pointing right in columns 3 and 4: rotate right and a tap left (shown),
/// or a tap left and the turn; with fewer moves, the piece taken to the floor by soft drop, the turn there (where it
/// kicks a column left) and the lock delay. A turn held while the piece enters, or pressed after.
#[test]
fn either_of_two_lists_as_short_is_right() {
    let setup = Setup { ir: true, entry_delay: 300, ..Setup::DEFAULT };
    let mut s = coach_of(&setup, &TIES);
    let t = next_piece(&mut s, ENTRY);
    assert_eq!(shown(&s), [Step::Move(Move::Left), Step::Move(Move::Left), Step::Drop]);
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::Left);
    let t = drop_now(&mut s, &setup, t + 100 * MS);
    let t = next_piece(&mut s, t);
    wall_left(&mut s, t);
    tap(&mut s, t + 350 * MS, Action::Right);
    let t = drop_now(&mut s, &setup, t + 400 * MS);
    let t = next_piece(&mut s, t);
    assert_eq!(shown(&s), [Step::Move(Move::Cw), Step::Move(Move::Left), Step::Drop]);
    tap(&mut s, t, Action::RotateCw);
    tap(&mut s, t + 50 * MS, Action::Left);
    let t = drop_now(&mut s, &setup, t + 100 * MS);
    let t = next_piece(&mut s, t);
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::RotateCw);
    let t = drop_now(&mut s, &setup, t + 100 * MS);
    // To the floor, the turn there, the lock delay.
    let t = next_piece(&mut s, t);
    s.press(t, Action::SoftDrop);
    let floor = until(&mut s, t, 5 * SECOND, |s| s.game().grounded());
    tap(&mut s, floor + 10 * MS, Action::RotateCw);
    let t = next_done(&mut s, floor + 50 * MS);
    s.release(t, Action::SoftDrop);
    // The T pointing right where it turns: rotate right pressed in the entry delay and held as it enters.
    s.press(t + 50 * MS, Action::RotateCw);
    let t = next_piece(&mut s, t + 50 * MS);
    assert_eq!(s.game().active().unwrap().rot, Rot::Right, "turned as it entered");
    s.release(t + 10 * MS, Action::RotateCw);
    let t = drop_now(&mut s, &setup, t + 50 * MS);
    let t = next_piece(&mut s, t);
    tap(&mut s, t, Action::RotateCw);
    drop_now(&mut s, &setup, t + 50 * MS);
    let (two, three) = ((2, 2, true), (3, 3, true));
    assert_eq!(counts(&s), [three, three, three, three, (2, 3, true), two, two]);
    all_right(&s);
}

/// The same in the Arcade style: the shown moves, the others as short, some of them after the drop key, the 180 key
/// for the left turn, and a turn held into the entry or pressed after.
#[test]
fn either_of_two_arcade_lists_as_short_is_right() {
    let setup = Setup { arcade: true, ir: true, entry_delay: 300, ..Setup::DEFAULT };
    let mut s = coach_of(&setup, &TIES);
    let t = next_piece(&mut s, ENTRY);
    assert_eq!(shown(&s), [Step::Move(Move::Left), Step::Move(Move::Left), Step::Drop, Step::Lock]);
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::Left);
    let t = drop_now(&mut s, &setup, t + 100 * MS);
    let t = next_piece(&mut s, t);
    wall_left(&mut s, t);
    tap(&mut s, t + 350 * MS, Action::Right);
    let t = drop_now(&mut s, &setup, t + 400 * MS);
    let t = next_piece(&mut s, t);
    assert_eq!(shown(&s), [Step::Move(Move::Ccw), Step::Move(Move::Left), Step::Drop, Step::Lock]);
    tap(&mut s, t, Action::RotateCcw);
    tap(&mut s, t + 50 * MS, Action::Left);
    let t = soft_until_lock(&mut s, t + 100 * MS);
    let t = next_piece(&mut s, t);
    tap(&mut s, t, Action::HardDrop);
    tap(&mut s, t + 50 * MS, Action::Left);
    tap(&mut s, t + 100 * MS, Action::RotateCcw);
    let t = soft_until_lock(&mut s, t + 150 * MS);
    let t = next_piece(&mut s, t);
    tap(&mut s, t, Action::Rotate180);
    tap(&mut s, t + 50 * MS, Action::HardDrop);
    tap(&mut s, t + 100 * MS, Action::Left);
    let t = next_done(&mut s, t + 100 * MS);
    s.press(t + 50 * MS, Action::Rotate180);
    let t = next_piece(&mut s, t + 50 * MS);
    assert_eq!(s.game().active().unwrap().rot, Rot::Right, "turned as it entered");
    s.release(t + 10 * MS, Action::Rotate180);
    let t = drop_now(&mut s, &setup, t + 50 * MS);
    let t = next_piece(&mut s, t);
    tap(&mut s, t, Action::RotateCcw);
    drop_now(&mut s, &setup, t + 50 * MS);
    let (three, four) = ((3, 3, true), (4, 4, true));
    assert_eq!(counts(&s), [four, four, three, four, three, three, three]);
    all_right(&s);
}

/// The audit's drop rule is the session's: a play of each kind of drop the coach judges as `drop_allowed` says
/// (the drills above), and the rule itself, written out.
#[test]
fn the_drop_rule() {
    for (arcade, hard, soft, ok) in [
        (false, 1, 0, true),
        (false, 0, 1, true),
        (false, 0, 0, true),
        (false, 1, 1, false),
        (false, 0, 2, false),
        (true, 1, 1, true),
        (true, 0, 1, true),
        (true, 1, 0, true),
        (true, 0, 2, false),
        (true, 2, 0, false),
        (true, 2, 1, false),
    ] {
        assert_eq!(drop_allowed(arcade, hard, soft), ok, "Arcade {arcade}: {hard} {soft}");
    }
}
