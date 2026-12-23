//! Finesse in every mode (DESIGN.md 7.14): every lock judged against the fewest keys on the board as it is, counted
//! as the coach counts them; what is judged and what is not, hold, the drop keys, rubble, practice's undo, and a
//! replay's playback.

mod common;

use common::*;
use game_core::{Gravity, Micros, Rng, Rules, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::finesse::Finesse;
use game_play::modes::ModeId;
use game_play::session::{Session, Start, Status};
use game_play::settings::{SettingId, Settings};

/// A key pressed and let go at `t`.
fn key(s: &mut Session, t: Micros, a: Action) {
    s.press(t, a);
    s.release(t, a);
}

/// The Arcade style's drop from `t`: the drop key, then soft drop, which locks the piece.
fn arcade_drop(s: &mut Session, t: Micros) {
    key(s, t, Action::HardDrop);
    key(s, t + 40 * MS, Action::SoftDrop);
}

const ARCADE: (SettingId, u32) = (SettingId::ControlStyle, 1);

fn count(judged: u32, faults: u32) -> Option<Finesse> {
    Some(Finesse { judged, faults })
}

/// A run of `mode` at its first piece.
fn at_first_piece(mode: ModeId, set: &[(SettingId, u32)]) -> Session {
    let mut s = Session::new(start(mode, 0, 5, set));
    s.advance(SECOND);
    assert_eq!(s.status(), Status::Playing);
    s
}

#[test]
fn every_mode_but_the_coach_judges_its_locks() {
    for m in ModeId::ALL {
        let mut s = Session::new(start(m, 0, 11, &[]));
        if m == ModeId::Escuela {
            // (the coach keeps its own count and display, 7.13)
            assert_eq!((s.stats().finesse, s.view().hud.finesse), (None, None));
            continue;
        }
        assert_eq!((s.stats().finesse, s.view().hud.finesse), (count(0, 0), count(0, 0)), "{m:?}");
        assert_eq!(count(0, 0).unwrap().clean_percent(), None, "a dash before the first judged piece");
        s.advance(SECOND);
        let instant = s.game().timing().gravity == Gravity::Instant;
        // A straight drop where the piece enters: the drop's one key, the fewest.
        key(&mut s, SECOND + 10 * MS, Action::HardDrop);
        // Two taps that take each other back, then the drop: three keys where one does.
        let t = 2 * SECOND;
        s.advance(t);
        key(&mut s, t, Action::Left);
        key(&mut s, t + 10 * MS, Action::Right);
        key(&mut s, t + 20 * MS, Action::HardDrop);
        // (at instant gravity the piece is on the stack as it enters: nothing is judged)
        let want = if instant { count(0, 0) } else { count(2, 1) };
        assert_eq!(s.stats().finesse, want, "{m:?}");
        assert_eq!(s.view().hud.finesse, want, "{m:?}");
        if !instant {
            assert_eq!(want.unwrap().clean_percent(), Some(50));
        }
    }
}

#[test]
fn every_mode_judges_the_arcade_style_too() {
    for m in ModeId::ALL.into_iter().filter(|&m| m != ModeId::Escuela) {
        let mut s = Session::new(start(m, 0, 11, &[ARCADE]));
        assert_eq!((s.stats().finesse, s.view().hud.finesse), (count(0, 0), count(0, 0)), "{m:?}");
        s.advance(SECOND);
        let instant = s.game().timing().gravity == Gravity::Instant;
        arcade_drop(&mut s, SECOND + 10 * MS);
        // Two taps that take each other back, then the drop: two moves where none does.
        let t = 2 * SECOND;
        s.advance(t);
        key(&mut s, t, Action::Left);
        key(&mut s, t + 40 * MS, Action::Right);
        arcade_drop(&mut s, t + 80 * MS);
        assert_eq!(s.stats().pieces, 2, "{m:?}");
        assert_eq!(s.stats().finesse, if instant { count(0, 0) } else { count(2, 1) }, "{m:?}");
    }
}

#[test]
fn hold_is_no_key_and_a_kept_pieces_keys_stay_with_it() {
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    let t = SECOND + 10 * MS;
    key(&mut s, t, Action::Left);
    key(&mut s, t + 10 * MS, Action::RotateCw);
    key(&mut s, t + 20 * MS, Action::Hold);
    // The piece out of the queue: its drop alone, one key, clean.
    key(&mut s, t + 30 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(1, 0));
    // Hold refused (once a piece): still no key of the piece's.
    key(&mut s, 2 * SECOND, Action::Hold);
    key(&mut s, 2 * SECOND + 10 * MS, Action::Hold);
    key(&mut s, 2 * SECOND + 20 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(2, 0));
    // With hold off it does nothing: a key wasted, a move, as the coach counts it (7.13).
    let mut s = at_first_piece(ModeId::Vigilia, &[(SettingId::Hold, 0)]);
    key(&mut s, SECOND + 10 * MS, Action::Hold);
    key(&mut s, SECOND + 20 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(1, 1));
    // The Arcade style's hold, in play and held into an entry.
    let mut s = at_first_piece(ModeId::Vigilia, &[ARCADE]);
    key(&mut s, t, Action::Left);
    key(&mut s, t + 40 * MS, Action::RotateCw);
    key(&mut s, t + 80 * MS, Action::Hold);
    arcade_drop(&mut s, t + 120 * MS);
    assert_eq!(s.stats().finesse, count(1, 0));
    s.press(t + 300 * MS, Action::Hold);
    s.advance(2 * SECOND);
    s.release(2 * SECOND, Action::Hold);
    assert!(!s.game().hold_available(), "it was swapped as it entered");
    arcade_drop(&mut s, 2 * SECOND + 10 * MS);
    assert_eq!(s.stats().finesse, count(2, 0));
}

/// One count for the coach and every mode (7.13, 7.14): a key held from one piece into the next counts for the next
/// when it acts on it. Left held to the wall through a lock takes the next piece to the wall as it enters, one move;
/// a needless tap there makes two, a fault (where counting the presses since the lock alone would find one).
#[test]
fn a_key_held_into_the_next_piece_counts_for_it_as_in_the_coach() {
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    let t = SECOND + 10 * MS;
    s.press(t, Action::Left);
    key(&mut s, t + 300 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(1, 0), "left held to the wall, the drop");
    let t = t + 400 * MS;
    s.advance(t);
    assert_eq!(s.game().active().map(|a| s.game().rules().fits(s.game().board(), &a.moved(-1, 0))), Some(false));
    s.release(t, Action::Left);
    key(&mut s, t + 10 * MS, Action::Left);
    key(&mut s, t + 20 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(2, 1));
}

#[test]
fn the_drop_keys_count_as_the_coach_counts_them() {
    // Standard: a soft drop before the drop is a key more than the fewest.
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    s.press(SECOND + 10 * MS, Action::SoftDrop);
    s.release(SECOND + 30 * MS, Action::SoftDrop);
    key(&mut s, SECOND + 40 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(1, 1));
    // The Arcade style: soft drop held alone, or the drop key and the wait on the floor, one key; either twice is one
    // too many.
    for (keys, fault) in [
        (&[Action::SoftDrop][..], 0),
        (&[Action::HardDrop], 0),
        (&[Action::HardDrop, Action::SoftDrop], 0),
        (&[Action::HardDrop, Action::HardDrop], 1),
    ] {
        let mut s = at_first_piece(ModeId::Vigilia, &[ARCADE]);
        for (k, &a) in keys.iter().enumerate() {
            s.press(SECOND + (10 + 50 * k as u64) * MS, a);
            if a == Action::HardDrop {
                s.release(SECOND + (50 + 50 * k as u64) * MS, a);
            }
        }
        while s.stats().pieces == 0 {
            s.advance(s.now() + MS);
        }
        assert_eq!((s.stats().pieces, s.stats().finesse), (1, count(1, fault)), "{keys:?}");
    }
}

/// The press that locks an Arcade piece is still down as the next one enters, and may take it some rows down: that is
/// no drop of the next one's, which has its own press to come. Held on until it locks the next one too, it is its one.
#[test]
fn the_press_that_locks_an_arcade_piece_is_not_the_next_ones_drop() {
    for (level, sdf, press) in [(1, 20, 50), (1, 20, 90), (1, 40, 50), (5, 20, 50), (5, 40, 90)] {
        let set = [ARCADE, (SettingId::VigiliaStartLevel, level), (SettingId::Sdf, sdf)];
        let mut s = at_first_piece(ModeId::Vigilia, &set);
        let mut lowered = 0;
        for n in 1..=5 {
            let t = SECOND + n as Micros * 250 * MS;
            s.press(t, Action::HardDrop);
            s.release(t + 30 * MS, Action::HardDrop);
            s.press(t + 50 * MS, Action::SoftDrop);
            let entry = s.game().active().map(|a| a.y);
            s.release(t + (50 + press) * MS, Action::SoftDrop);
            lowered += (s.game().active().map(|a| a.y) < entry) as u32;
            assert_eq!((s.stats().pieces, s.stats().finesse), (n, count(n, 0)), "level {level}, {sdf} x, {press} ms");
        }
        assert_eq!(lowered, 5, "level {level}, {sdf} x, {press} ms: the press moves the next piece");
        if level == 1 {
            // Two presses of a piece's own are still one too many.
            let t = SECOND + 1400 * MS;
            s.press(t, Action::SoftDrop);
            s.release(t + 10 * MS, Action::SoftDrop);
            arcade_drop(&mut s, t + 20 * MS);
            assert_eq!((s.stats().pieces, s.stats().finesse), (6, count(6, 1)), "{sdf} x, {press} ms");
        }
    }
    let mut s = at_first_piece(ModeId::Vigilia, &[ARCADE]);
    s.press(SECOND + 10 * MS, Action::SoftDrop);
    while s.stats().pieces < 2 {
        s.advance(s.now() + MS);
    }
    assert_eq!(s.stats().finesse, count(2, 0));
}

#[test]
fn the_arcade_style_of_engine_7_counts_none() {
    let mut s = Session::with_engine(start(ModeId::Vigilia, 0, 5, &[(SettingId::ControlStyle, 1)]), OLD_ARCADE);
    s.advance(SECOND);
    key(&mut s, SECOND + 10 * MS, Action::HardDrop);
    key(&mut s, SECOND + 20 * MS, Action::SoftDrop);
    assert_eq!((s.stats().pieces, s.stats().finesse, s.view().hud.finesse), (1, None, None));
    assert!(s.learned().is_none());
}

#[test]
fn rubble_under_the_piece_in_play_leaves_it_unjudged() {
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    assert!(s.add_rubble(SECOND + 100 * MS, 2, 0));
    key(&mut s, SECOND + 200 * MS, Action::HardDrop);
    assert_eq!((s.stats().pieces, s.stats().finesse), (1, count(0, 0)));
    // The next piece enters on the rubble and is judged on it.
    s.advance(2 * SECOND);
    key(&mut s, 2 * SECOND, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(1, 0));
}

#[test]
fn practice_undo_goes_back_to_the_count_as_it_was() {
    for style in [0, 1] {
        let mut s = at_first_piece(ModeId::Taller, &[(SettingId::TallerUndo, 1), (SettingId::ControlStyle, style)]);
        let drop = if style == 0 { |s: &mut Session, t| key(s, t, Action::HardDrop) } else { arcade_drop };
        let t = SECOND + 10 * MS;
        key(&mut s, t, Action::Left);
        key(&mut s, t + 40 * MS, Action::Right);
        drop(&mut s, t + 80 * MS);
        assert_eq!(s.stats().finesse, count(1, 1));
        // (the soft drop that locked an Arcade piece has taken the next one down a row: back to its entry first)
        for back in 0..=style as u64 {
            assert!(s.undo(t + (200 + back) * MS));
        }
        assert_eq!((s.stats().pieces, s.stats().finesse), (0, count(0, 0)));
        // The keys before the undo are not this piece's.
        drop(&mut s, t + 300 * MS);
        assert_eq!(s.stats().finesse, count(1, 0));
    }
}

#[test]
fn a_replay_plays_back_the_same_count() {
    let mut s = Session::new(start(ModeId::Vigilia, 0, 21, &[]));
    let end = bot_play(&mut s, 0, 40 * SECOND, 70 * MS);
    s.quit(end + 10 * MS);
    let f = s.stats().finesse.unwrap();
    // The bot drops straight: each of its locks is judged but a twist's.
    let st = s.stats();
    assert_eq!(f.judged + st.twists + st.mini_twists, st.pieces, "{f:?} {st:?}");
    assert!(f.judged > 30, "{f:?}");
    let mut p = s.replay().player().expect("it plays back");
    p.advance(s.replay().header.end_time);
    assert_eq!(p.session().stats().finesse, Some(f));
}

#[test]
fn random_keys_never_judge_more_than_lock() {
    for (m, style) in ModeId::ALL.into_iter().flat_map(|m| [(m, 0), (m, 1)]) {
        for seed in 0..3u64 {
            let set = [(SettingId::ControlStyle, style)];
            let mut s = Session::new(start(m, (seed % 2) as u8, 300 + seed, &set));
            random_play(&mut s, seed, 60 * SECOND, seed == 1);
            s.quit(60 * SECOND);
            if s.replay_valid() {
                let mut p = s.replay().player().expect("it plays back");
                p.advance(s.replay().header.end_time);
                assert_eq!(p.session().stats().finesse, s.stats().finesse, "{m:?} {style} {seed}");
            }
            let st = s.stats();
            match (m, st.finesse) {
                (ModeId::Escuela, f) => assert_eq!(f, None),
                (_, Some(f)) => assert!(f.faults <= f.judged && f.judged <= st.pieces, "{m:?} {seed}: {f:?}"),
                (_, None) => panic!("{m:?} counts"),
            }
        }
    }
}

#[test]
fn a_suspended_run_keeps_its_count_and_one_suspended_before_resumes_without() {
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    key(&mut s, SECOND + 10 * MS, Action::HardDrop);
    // Paused with the next piece's count begun: a tap that is its key.
    s.advance(2 * SECOND);
    key(&mut s, 2 * SECOND, Action::Left);
    key(&mut s, 2 * SECOND + 10 * MS, Action::Right);
    let bytes = s.encode();
    let mut back = Session::decode(&bytes).expect("it resumes");
    assert_eq!(back.stats().finesse, count(1, 0));
    for r in [&mut s, &mut back] {
        key(r, 3 * SECOND, Action::HardDrop);
        assert_eq!(r.stats().finesse, count(2, 1), "the keys before the pause are the piece's");
    }
    // The Arcade style's.
    let mut s = at_first_piece(ModeId::Vigilia, &[ARCADE]);
    key(&mut s, SECOND + 10 * MS, Action::Left);
    key(&mut s, SECOND + 60 * MS, Action::Right);
    let mut back = Session::decode(&s.encode()).expect("it resumes");
    for r in [&mut s, &mut back] {
        arcade_drop(r, SECOND + 100 * MS);
        assert_eq!(r.stats().finesse, count(1, 1), "the keys before the pause are the piece's");
    }
    // The same run as an engine 7 run suspended before 0.3.11 counted (the layout ends at the versus flag): it
    // resumes, and shows no count. Exactly one cut of the end is that layout.
    let old: Vec<Session> = (1..24).filter_map(|k| Session::decode(&bytes[..bytes.len() - k])).collect();
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].stats().finesse, None);
    assert_eq!(old[0].view().hud.finesse, None);
}

#[test]
fn what_finesse_shows_is_in_no_replay_and_no_suspended_run() {
    let run = |shown: u32| {
        let mut s = Session::new(start(ModeId::Carrera, 0, 9, &[(SettingId::Finesse, shown)]));
        let end = bot_play(&mut s, 0, 15 * SECOND, 90 * MS);
        let suspended = s.encode();
        s.quit(end);
        let mut bytes = Vec::new();
        s.replay().encode(&mut bytes);
        (bytes, suspended, s.stats().finesse)
    };
    let both = run(0);
    for shown in 1..=3 {
        // (the same keys, the same count, the same bytes: what is shown is the watcher's choice)
        assert_eq!(run(shown), both, "Finesse {shown}");
    }
    assert!(both.2.is_some_and(|f| f.judged > 0));
}

/// Play teaches the coach (7.14): each place judged by the table goes into the book of the run's half turns, clean
/// or a fault, as a drill of it would; when the run ends, or before, as it is suspended (a suspended run carries
/// none of it). The book's file is as it was.
#[test]
fn the_places_judged_by_the_table_go_into_the_coachs_book() {
    use game_play::finesse::SPOTS;
    use game_play::save::SaveFile;
    let mut f = SaveFile::new();
    let mut s = at_first_piece(ModeId::Vigilia, &[]);
    let rules = *s.game().rules();
    // Clean: the drop where the piece enters. A fault: a tap there and back, then the drop.
    key(&mut s, SECOND + 10 * MS, Action::HardDrop);
    let t = 2 * SECOND;
    s.advance(t);
    key(&mut s, t, Action::Left);
    key(&mut s, t + 10 * MS, Action::Right);
    key(&mut s, t + 20 * MS, Action::HardDrop);
    assert_eq!(s.stats().finesse, count(2, 1));
    // (both pieces where they entered: an O's place, then the next piece's; each place's faults, and clean pieces
    // since its last)
    let l = s.learned().expect("judged").clone();
    let taught: Vec<(u8, (u16, u8))> = (0..SPOTS as u8).map(|i| (i, l.of(i))).filter(|&(_, t)| t != (0, 0)).collect();
    let (faults, cleans): (u16, u16) = taught.iter().fold((0, 0), |a, &(_, (f, c))| (a.0 + f, a.1 + c as u16));
    assert_eq!((faults, cleans), (1, 1), "{taught:?}");
    // Suspended: what it taught so far goes into the book then, and is no longer the run's.
    let taken = s.take_learned();
    f.learn(&rules, taken.as_ref());
    assert!(s.learned().unwrap().is_empty());
    let mut r = Session::decode(&s.encode()).expect("the suspended run resumes");
    assert!(r.learned().unwrap().is_empty());
    let book = f.coach.book(&rules);
    for &(i, (f, c)) in &taught {
        assert_eq!((book.misses(i), book.streak(i)), (f, c), "place {i}");
        assert_eq!(book.is_weak(i), f > 0);
    }
    // The rest when it ends.
    key(&mut r, 3 * SECOND, Action::HardDrop);
    assert!(!r.learned().unwrap().is_empty());
    r.quit(3 * SECOND + 10 * MS);
    f.finish_run(&r, 1);
    let missed: u16 = (0..SPOTS as u8).map(|i| f.coach.book(&rules).misses(i)).sum();
    assert_eq!(missed, 1, "nothing twice (the third piece dropped where it entered, clean)");
    for other in [Rules { half_turns: !rules.half_turns, ..rules }, Rules { arcade: true, ..rules }] {
        assert!(f.coach.book(&other).weak().is_empty(), "each has its own book: {other:?}");
    }
    // What a run of the Arcade style teaches goes into that style's.
    let mut s = at_first_piece(ModeId::Vigilia, &[ARCADE]);
    key(&mut s, SECOND + 10 * MS, Action::Left);
    key(&mut s, SECOND + 60 * MS, Action::Right);
    arcade_drop(&mut s, SECOND + 110 * MS);
    let mut g = SaveFile::new();
    let taken = s.take_learned();
    g.learn(s.game().rules(), taken.as_ref());
    assert_eq!((g.coach.book(s.game().rules()).weak().len(), g.coach.book(&rules).weak().len()), (1, 0));
    assert_eq!(SaveFile::decode(&f.encode()).coach, f.coach);
    // The coach's own runs judge nothing more (7.13): nothing of theirs is learned twice.
    let s = Session::new(start(ModeId::Escuela, 0, 7, &[]));
    assert!(s.learned().is_none());
}

/// A run of engine 7 in the Standard style at speeds and over stacks that leave a piece no time: level 15 or 20 of
/// Vigilia, or practice at a level over rubble, initial rotation on; a minute of random keys, a drop every few.
fn fast_run(engine: u16, seed: u64) -> Session {
    let practice = seed % 2 == 1;
    let set: &[(SettingId, u32)] = if practice {
        &[(SettingId::TallerGravity, 2), (SettingId::TallerRubble, 18), (SettingId::InitialRotation, 1)]
    } else {
        &[(SettingId::VigiliaStartLevel, 15)]
    };
    let mut settings = Settings::defaults();
    for &(id, v) in set {
        settings.set(id, v);
    }
    settings.set(SettingId::TallerLevel, 8 + seed as u32);
    settings.set(SettingId::VigiliaCurve, if seed % 4 == 2 { 2 } else { 0 });
    let m = if practice { ModeId::Taller } else { ModeId::Vigilia };
    let mut s = Session::with_engine(Start { mode: m, variant: 0, seed, settings, countdown: false }, engine);
    let mut rng = Rng::new(seed, 8);
    let mut t = 0;
    while t < 60 * SECOND && s.outcome().is_none() {
        let keys = [Action::Left, Action::Right, Action::RotateCw, Action::RotateCcw, Action::HardDrop];
        let a = keys[rng.below(5) as usize];
        t += (5 + rng.below(60)) as Micros * MS;
        s.press(t, a);
        let most = if rng.below(4) == 0 { 200 } else { 40 };
        t += (20 + rng.below(most)) as Micros * MS;
        s.release(t, a);
    }
    s
}

/// Older engines' runs keep the counts they had: these are 0.3.11's, by its own code. Engine 9 leaves out the pieces
/// that had no time for their fewest moves.
#[test]
fn engine_7_counts_what_it_counted() {
    let of = |engine, seed| fast_run(engine, seed).stats().finesse.map(|f| (f.judged, f.faults)).unwrap();
    let was: [(u32, u32); 10] =
        [(22, 15), (116, 72), (21, 9), (132, 79), (17, 9), (128, 70), (24, 14), (126, 73), (26, 16), (110, 66)];
    assert_eq!(std::array::from_fn::<_, 10, _>(|i| of(7, i as u64)), was);
    for (seed, (judged, faults)) in was.into_iter().enumerate() {
        let now = of(ENGINE_VERSION, seed as u64);
        assert!(now.0 < judged && now.1 <= faults, "{seed}: {now:?} of {judged}, {faults}");
    }
}
