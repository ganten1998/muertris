//! Runs in the Arcade style (DESIGN.md 6.3): its two drop rules, at every moment of random play and case by case; in
//! every mode the same from their replays, however often time is told, and suspended at any moment; practice's undo; and
//! nothing of it in the Standard style. (That all else is as in Standard: session.rs's own tests, event for event.)

mod common;

use common::*;
use game_core::{Gravity, Micros, Phase, Rng, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::modes::{mode, ModeId};
use game_play::replay::Replay;
use game_play::session::{End, Session, Start, Status};
use game_play::settings::SettingId;

const ARCADE: (SettingId, u32) = (SettingId::ControlStyle, 1);

fn key(s: &mut Session, t: Micros, a: Action, down: bool) {
    if down {
        s.press(t, a);
    } else {
        s.release(t, a);
    }
}

/// A run in the Arcade style, its options, handling and rules different from seed to seed.
fn arcade_start(m: ModeId, seed: u64) -> Start {
    let options: [&[(SettingId, u32)]; 4] = [
        &[],
        &[(SettingId::FieldHeight, 1), (SettingId::CarreraGravity, 3), (SettingId::TallerGravity, 3)],
        &[(SettingId::Hold, 0), (SettingId::VigiliaStartLevel, 15), (SettingId::OfrendaGravity, 2)],
        &[(SettingId::Randomizer, 2), (SettingId::Twists, 1), (SettingId::EscuelaGravity, 1)],
    ];
    // (each row's ends, its default among them now and then)
    let own: [(SettingId, [u32; 3]); 9] = [
        (SettingId::Das, [50, 133, 500]),
        (SettingId::Arr, [0, 30, 200]),
        (SettingId::Dcd, [0, 40, 200]),
        (SettingId::Sdf, [2, 20, 41]),
        (SettingId::LockDelay, [100, 500, 2000]),
        (SettingId::MoveResets, [0, 15, 31]),
        (SettingId::EntryDelay, [0, 100, 500]),
        (SettingId::ClearDelay, [0, 200, 1000]),
        (SettingId::InitialRotation, [0, 1, 1]),
    ];
    let mut rng = Rng::new(seed, 90);
    let mut set = options[seed as usize % 4].to_vec();
    set.push(ARCADE);
    set.extend(own.map(|(id, v)| (id, v[if seed < 2 { 1 } else { rng.below(3) as usize }])));
    start(m, (seed % mode(m).variants.len() as u64) as u8, 500 + seed, &set)
}

/// A run suspended, and how much of its log was written by then.
struct Kept {
    bytes: Vec<u8>,
    keys: usize,
    outside: usize,
}

/// Half a minute of a busy player, with passes at random moments and the run suspended now and then.
fn busy_run(m: ModeId, seed: u64) -> (Session, Vec<Kept>) {
    let mut s = Session::new(arcade_start(m, seed));
    let mut busy = Busy::new(seed, true, seed % 2 == 1 && m != ModeId::Escuela);
    let mut rng = Rng::new(seed, 91);
    let (mut t, mut kept) = (0, Vec::new());
    while t < 30 * SECOND && s.outcome().is_none() {
        t += 1 + rng.below(50_000) as Micros;
        busy.play(&mut s, t);
        if rng.below(60) == 0 {
            // (as the app leaves: everything let go)
            s.release_all(t);
            let (keys, outside) = (s.replay().events.len(), s.replay().outside.len());
            kept.push(Kept { bytes: s.encode(), keys, outside });
        } else if rng.below(5) < 3 {
            s.advance(t);
        }
    }
    s.quit(t);
    (s, kept)
}

/// The rest of `log`, after its first `keys` key events and `outside` others, played on `s` to its end; `pass` has time
/// told in between.
fn play_on(
    mut s: Session,
    log: &Replay,
    keys: usize,
    outside: usize,
    mut pass: impl FnMut(&mut Session, Micros),
) -> Session {
    let mut rubble = log.outside.iter().skip(outside).peekable();
    for (i, e) in log.events.iter().enumerate().skip(keys) {
        while let Some(o) = rubble.next_if(|o| o.after as usize <= i) {
            assert!(s.add_rubble(o.t, o.rows, o.hole));
        }
        pass(&mut s, e.t);
        key(&mut s, e.t, e.action, e.down);
    }
    for o in rubble {
        assert!(s.add_rubble(o.t, o.rows, o.hole));
    }
    pass(&mut s, log.header.end_time);
    s.quit(log.header.end_time);
    s
}

fn same(a: &Session, b: &Session, what: &str) {
    assert_eq!(a.game().digest(), b.game().digest(), "{what}: game");
    assert_eq!(a.stats(), b.stats(), "{what}: stats");
    assert_eq!(a.view().notice, b.view().notice, "{what}: notice");
    let end = |s: &Session| s.outcome().map(|o| (o.end, o.time, o.score, o.grade));
    assert_eq!(end(a), end(b), "{what}: end");
}

#[test]
fn every_modes_run_is_the_same_from_its_replay_and_after_it_was_suspended() {
    let mut suspended = 0;
    for m in ModeId::ALL {
        let (mut pieces, mut lines) = (0, 0);
        for seed in 0..8u64 {
            let (s, kept) = busy_run(m, seed);
            let (log, what) = (s.replay(), format!("{m:?} {seed}"));
            assert!(log.verify(), "{what}: from its replay");
            pieces += s.stats().pieces;
            lines += s.stats().lines;
            // From its keys alone, and with time told every few milliseconds.
            let again = play_on(Session::new(s.start().clone()), log, 0, 0, |_, _| ());
            same(&s, &again, &what);
            let mut rng = Rng::new(seed, 92);
            let told = play_on(Session::new(s.start().clone()), log, 0, 0, |s, until| {
                while s.now() < until {
                    s.advance((s.now() + 1 + rng.below(9_000) as Micros).min(until));
                }
            });
            same(&s, &told, &what);
            for k in &kept {
                let r = Session::decode(&k.bytes).unwrap_or_else(|| panic!("{what} resumes"));
                assert!(r.held().is_empty());
                let r = play_on(r, log, k.keys, k.outside, |_, _| ());
                same(&s, &r, &format!("{what}, suspended after key {}", k.keys));
                if s.replay_valid() {
                    assert_eq!(r.replay(), log, "{what}: the resumed run's own replay");
                }
                suspended += 1;
            }
        }
        // (the coach's field is emptied after every piece)
        assert!(pieces > 100 && (lines > 20 || m == ModeId::Escuela), "{m:?}: {pieces} pieces, {lines} lines");
    }
    assert!(suspended > 500, "{suspended} suspended");
}

/// The columns and rows of the piece in play.
fn cells(s: &Session) -> [(i8, i8); 4] {
    s.view().active.expect("a piece in play").cells()
}

/// A piece comes down from two rows under the top to the stack within an ordinary press, a tenth of a second, or the
/// run is the expert trial's: soft drop held on from the last piece is guarded. (So it is in the coach at Instant,
/// where it does not even take the piece down.)
fn at_once(s: &Session) -> bool {
    let g = s.game();
    let rows = (g.rules().visible_rows - 2).saturating_sub(g.board().height()) as Micros;
    s.start().mode == ModeId::Catrina
        || s.start().mode == ModeId::Escuela && s.start().settings.get(SettingId::Sdf) > 40
        || match g.speed() {
            Gravity::Every(row) => row * rows <= 100 * MS,
            g => g == Gravity::Instant,
        }
}

/// Every millisecond of random keys under random settings: a press of the drop key locks nothing and leaves the piece at
/// rest, where it stays while the key does; the moment soft drop is held and the piece rests it is locked, but where
/// the guard holds, and there nothing but the lock delay locks until soft drop is pressed again.
#[test]
fn the_drop_key_never_locks_and_soft_drop_locks_what_rests() {
    let (mut drops, mut stayed, mut soft_locks, mut guarded, mut by_delay) = (0, 0, 0, 0, 0);
    for m in ModeId::ALL {
        for seed in 0..10u64 {
            let mut s = Session::new(arcade_start(m, seed));
            let mut rng = Rng::new(seed, 93);
            let mut held = [false; 8];
            // (the drop key pressed since the last lock or hold in play; soft drop held since before the last lock)
            let (mut works, mut spent) = (false, false);
            for t in (0..20 * SECOND).step_by(MS as usize) {
                let what = format!("{m:?} {seed} at {t}");
                let soft = held[Action::SoftDrop.index()];
                let (was, due, guards) = (s.stats().pieces, s.game().lock_due(), at_once(&s));
                s.advance(t);
                let locked = s.stats().pieces - was;
                if locked > 0 {
                    if !soft || spent && guards {
                        let resets = s.start().settings.get(SettingId::MoveResets) < 31;
                        assert!(locked == 1 && (due.is_some_and(|d| d <= t) || resets), "{what}: by the lock delay");
                        by_delay += 1;
                    } else {
                        soft_locks += locked;
                    }
                    assert!(locked == 1, "{what}: {locked} locks at once");
                    (works, spent) = (false, soft);
                }
                if rng.below(40) == 0 {
                    let a = Action::ALL[rng.below(8) as usize];
                    let down = !held[a.index()];
                    held[a.index()] = down;
                    let (was, entries, falling) = (s.stats().pieces, s.game().spawns(), s.game().active().is_some());
                    let guards = at_once(&s);
                    key(&mut s, t, a, down);
                    match a {
                        Action::HardDrop => {
                            works = down;
                            drops += down as u32;
                            // (with soft drop held it is that key that locks)
                            let by_soft = down && soft && !(spent && guards);
                            assert!(s.stats().pieces == was || by_soft, "{what}: the drop key locked");
                        }
                        Action::SoftDrop => spent = false,
                        Action::Hold if falling && s.game().spawns() > entries => works = false,
                        _ => {}
                    }
                    if s.stats().pieces > was {
                        soft_locks += 1;
                        (works, spent) = (false, held[Action::SoftDrop.index()]);
                    }
                }
                if s.outcome().is_some() {
                    break;
                }
                if s.game().phase() == Phase::Falling {
                    let rests = s.game().grounded();
                    assert!(rests || !works, "{what}: the drop key is held");
                    stayed += works as u32;
                    if rests && held[Action::SoftDrop.index()] {
                        assert!(spent && at_once(&s), "{what}: soft drop is held");
                        guarded += 1;
                    }
                }
            }
        }
    }
    let seen = [drops, stayed, soft_locks, guarded, by_delay];
    println!("{seen:?} drops, ms at rest under the key, locks by soft drop, ms guarded, locks by the delay");
    assert!(seen.into_iter().zip([2_000, 100_000, 1_000, 10_000, 200]).all(|(n, least)| n > least), "{seen:?}");
}

/// A key acts as it is pressed, with either drop key held or none, and one key a drop goes with a direction held.
#[test]
fn a_key_acts_as_it_is_pressed() {
    for with in [None, Some(Action::HardDrop), Some(Action::SoftDrop)] {
        for (a, dx) in [(Action::Left, -1), (Action::Right, 1)] {
            let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[ARCADE]));
            let t = SECOND + 101 * MS;
            s.advance(t);
            with.into_iter().for_each(|d| s.press(t, d));
            let before = cells(&s);
            s.press(t, a);
            assert_eq!(cells(&s), before.map(|(x, y)| (x + dx, y)), "{with:?} {a:?}");
        }
    }
    for a in [Action::Left, Action::Right] {
        let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[ARCADE]));
        s.press(SECOND + 100 * MS, a);
        s.press(SECOND + 110 * MS, Action::HardDrop);
        assert!(s.game().grounded() && s.stats().pieces == 0, "{a:?}: down");
        s.press(SECOND + 120 * MS, Action::SoftDrop);
        assert_eq!(s.stats().pieces, 1, "{a:?}: locked");
    }
}

/// The drop key held through a lock, or a hold in play, does nothing to the next piece until it is pressed again.
#[test]
fn the_drop_key_wants_a_press_a_piece() {
    for by in [Action::SoftDrop, Action::Hold] {
        let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[ARCADE, (SettingId::CarreraGravity, 0)]));
        let t = SECOND + 100 * MS;
        s.press(t, Action::HardDrop);
        assert!(s.game().grounded());
        s.press(t + 50 * MS, by);
        s.release(t + 60 * MS, by);
        assert_eq!((s.game().spawns(), s.stats().pieces), (2, (by == Action::SoftDrop) as u32), "{by:?}");
        s.advance(t + SECOND);
        assert!(!s.game().grounded(), "{by:?}: the key is still held");
        s.release(t + SECOND, Action::HardDrop);
        s.press(t + SECOND + 10 * MS, Action::HardDrop);
        assert!(s.game().grounded(), "{by:?}: pressed again");
    }
}

/// The locks of soft drop held from one second in for `held`, no other key pressed.
fn locks_of_soft_drop(m: ModeId, set: &[(SettingId, u32)], held: Micros) -> u32 {
    let mut s = Session::new(start(m, 0, 3, &[&[ARCADE], set].concat()));
    s.press(SECOND, Action::SoftDrop);
    s.advance(SECOND + held);
    s.stats().pieces
}

/// Soft drop held on takes each piece down and locks it as it lands; where a piece would be on the stack within an
/// ordinary press, it locks one, and what comes after it rests for its whole lock delay.
#[test]
fn soft_drop_held_on_goes_piece_after_piece_or_locks_one() {
    use SettingId::{CarreraGravity, EntryDelay, LockDelay, Sdf, VigiliaCurve, VigiliaStartLevel};
    // (twenty rows a second: about a second a piece, less as the stack grows)
    assert_eq!(locks_of_soft_drop(ModeId::Carrera, &[(CarreraGravity, 1), (EntryDelay, 0)], 5 * SECOND), 6);
    let longest = (LockDelay, 2000);
    let level = |l| vec![(VigiliaStartLevel, l), longest];
    let steep = |l| vec![(VigiliaCurve, 2), (VigiliaStartLevel, l), longest];
    // (at level 7, a fifth of a second a piece at first, until the stack is too near)
    assert_eq!(locks_of_soft_drop(ModeId::Vigilia, &level(7), SECOND), 6);
    let once: [(ModeId, Vec<(SettingId, u32)>); 7] = [
        (ModeId::Carrera, vec![(CarreraGravity, 0), (Sdf, 41), (EntryDelay, 0), longest]),
        (ModeId::Carrera, vec![(CarreraGravity, 1), (Sdf, 41), (EntryDelay, 0), longest]),
        (ModeId::Carrera, vec![(CarreraGravity, 3), (Sdf, 1), (EntryDelay, 0), longest]),
        (ModeId::Catrina, vec![]),
        (ModeId::Vigilia, level(9)),
        (ModeId::Vigilia, level(14)),
        (ModeId::Vigilia, steep(14)),
    ];
    for (m, set) in once {
        assert_eq!(locks_of_soft_drop(m, &set, SECOND), 1, "{m:?} {set:?}");
    }
    // The next piece's own lock delay still runs: with the default half second, one more in the second.
    let half = [(CarreraGravity, 1), (Sdf, 41), (EntryDelay, 0)];
    assert_eq!(locks_of_soft_drop(ModeId::Carrera, &half, SECOND - MS), 2);
    // Let go and pressed again it locks at once, a piece a press.
    let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[&[ARCADE], &half[..]].concat()));
    for n in 1..=5 {
        let t = SECOND + n as Micros * 60 * MS;
        s.press(t, Action::SoftDrop);
        assert_eq!(s.stats().pieces, n);
        s.release(t + 20 * MS, Action::SoftDrop);
        assert_eq!(s.stats().pieces, n);
    }
}

/// Practice's undo goes back to a piece's entry with no key held, whatever was held as it entered, in either style: the
/// piece stands where it enters and only gravity takes it down. And the next undo goes a piece further back.
#[test]
fn practices_undo_goes_back_to_an_entry_with_no_key_held() {
    use Action::{HardDrop, Left, Right, RotateCw, SoftDrop};
    for style in [0, 1] {
        for (sdf, held) in [(20, SoftDrop), (41, SoftDrop), (20, Left), (20, RotateCw)] {
            let what = format!("style {style}, soft drop {sdf}, {held:?}");
            let set = [
                (SettingId::ControlStyle, style),
                (SettingId::Sdf, sdf),
                (SettingId::InitialRotation, 1),
                (SettingId::LockDelay, 2000),
            ];
            let new = || Session::new(start(ModeId::Taller, 0, 3, &set));
            // Where the second piece enters with no key held.
            let mut plain = new();
            plain.press(SECOND, HardDrop);
            plain.release(SECOND + 10 * MS, HardDrop);
            while plain.game().spawns() < 2 {
                plain.advance(plain.now() + MS);
            }
            let entry = cells(&plain);

            let mut s = new();
            let t = SECOND + 100 * MS;
            // (with the drop key first, soft drop is what locks an Arcade piece)
            let keys = if style == 1 { [HardDrop, held, SoftDrop] } else { [held, HardDrop, HardDrop] };
            keys.into_iter().enumerate().filter(|&(i, a)| !keys[..i].contains(&a)).for_each(|(_, a)| s.press(t, a));
            assert_eq!((s.stats().pieces, s.game().spawns()), (1, 2), "{what}");
            s.press(t + 200 * MS, Right);
            s.release(t + 210 * MS, Right);
            assert_ne!(cells(&s), entry, "{what}");
            assert!(s.undo(t + 300 * MS), "{what}");
            let mut twice = s.clone();
            assert_eq!((s.stats().pieces, s.held().is_empty(), cells(&s)), (1, true, entry), "{what}");
            let resumed = Session::decode(&s.encode()).expect("it resumes");
            assert_eq!((resumed.next_deadline(), cells(&resumed)), (s.next_deadline(), entry), "{what}");
            let back = s.now();
            s.advance(back + SECOND - MS);
            assert_eq!(cells(&s), entry, "{what}: it falls by itself");
            s.advance(back + SECOND);
            assert_eq!(cells(&s), entry.map(|(x, y)| (x, y - 1)), "{what}: a row a second");
            assert!(twice.undo(t + 310 * MS), "{what}");
            assert_eq!((twice.stats().pieces, twice.game().spawns()), (0, 1), "{what}");
        }
    }
}

/// But for finesse where a piece has no time for its fewest moves (7.14): engine 7 judged it all the same, 9 does not.
#[test]
fn a_standard_run_of_engine_9_is_engine_7s() {
    assert_eq!(ENGINE_VERSION, 9);
    let mut left_out = 0;
    for m in ModeId::ALL {
        for seed in 0..3u64 {
            let mut st = arcade_start(m, seed);
            st.settings.set(SettingId::ControlStyle, 0);
            let mut s = Session::new(st.clone());
            Busy::new(seed, false, seed == 1 && m != ModeId::Escuela).play(&mut s, 20 * SECOND);
            s.release_all(20 * SECOND);
            let half = s.encode();
            s.quit(21 * SECOND);
            let mut old = play_on(Session::with_engine(st.clone(), 7), s.replay(), 0, 0, |_, _| ());
            let judged = |s: &Session| s.stats().finesse.map_or(0, |f| f.judged);
            if judged(&s) != judged(&old) {
                left_out += judged(&old).checked_sub(judged(&s)).expect("no more than engine 7");
                let bare = |s: &Session| (s.game().digest(), game_play::stats::Stats { finesse: None, ..*s.stats() });
                assert_eq!(bare(&s), bare(&old), "{m:?} {seed}");
                continue;
            }
            same(&s, &old, &format!("{m:?} {seed}"));
            // Its bytes but for the engine it names, too.
            old = Session::with_engine(st, 7);
            Busy::new(seed, false, seed == 1 && m != ModeId::Escuela).play(&mut old, 20 * SECOND);
            old.release_all(20 * SECOND);
            assert_eq!((&half[..2], &old.encode()[..2]), (&[9, 0][..], &[7, 0][..]));
            assert!(half[2..] == old.encode()[2..], "{m:?} {seed}: suspended");
        }
    }
    // (Vigilia's from level 15, and stacks up to the field's top)
    assert!((1..200).contains(&left_out), "{left_out}");
}

#[test]
fn a_suspended_arcade_run_with_damaged_bytes_is_refused_or_plays() {
    let (s, kept) = busy_run(ModeId::Vigilia, 2);
    assert_eq!(s.status(), Status::Finished);
    let mut rng = Rng::new(1, 1);
    let mut played = 0;
    for i in 0..4_000 {
        let mut bytes = kept[i % kept.len()].bytes.clone();
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(bytes.len() as u32) as usize;
            bytes[at] = rng.next_u32() as u8;
        }
        let Some(mut r) = Session::decode(&bytes) else { continue };
        if r.outcome().is_some() {
            continue;
        }
        played += 1;
        for a in [Action::RotateCw, Action::Left, Action::SoftDrop] {
            r.press(r.now() + 20 * MS, a);
        }
        r.advance(r.now() + SECOND);
        r.quit(r.now());
        assert_ne!(r.outcome().unwrap().end, End::TimeUp);
    }
    assert!(played > 100, "{played}");
}
