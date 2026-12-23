//! The finesse coach in play (DESIGN.md 7.13): its drills on an empty field, the keys each counts, the program,
//! the run's end, a suspended run, and the books the save keeps.

mod common;

use common::*;
use game_core::{Micros, Piece, Rules, MS, SECOND};
use game_handling::Action;
use game_play::finesse::{self, Drill, Move, Program, ProgramKind, Step, SPOTS};
use game_play::modes::ModeId;
use game_play::save::SaveFile;
use game_play::session::{End, Session, Status};
use game_play::settings::SettingId;

fn coach(set: &[(SettingId, u32)]) -> Session {
    let mut s = Session::new(start(ModeId::Escuela, 0, 7, set));
    s.advance(SECOND);
    assert_eq!(s.status(), Status::Playing);
    s
}

/// A key pressed and let go at `t`.
fn tap(s: &mut Session, t: Micros, a: Action) {
    s.press(t, a);
    s.release(t, a);
}

/// A direction held past DAS (to the wall: ARR is instant) and let go.
fn held(s: &mut Session, t: Micros, a: Action) {
    s.press(t, a);
    s.release(t + 300 * MS, a);
}

fn last(s: &Session) -> Drill {
    s.coach().unwrap().done.last().copied().unwrap()
}

/// The columns the piece in play covers, left and right.
fn span(s: &Session) -> (i8, i8) {
    let a = s.view().active.expect("a piece in play");
    let xs = a.cells().map(|c| c.0);
    (*xs.iter().min().unwrap(), *xs.iter().max().unwrap())
}

#[test]
fn the_first_program_is_the_long_piece_in_every_place_then_the_rest_in_order() {
    let mut s = Session::new(start(ModeId::Escuela, 0, 7, &[]));
    let v = s.view();
    let c = v.coach.unwrap();
    assert_eq!((c.drill, c.drills, c.last), (0, SPOTS as u16, None));
    // (the first drill's place shows during the countdown: the I flat against the left wall)
    let (cells, keys) = c.target.unwrap();
    assert_eq!(cells, [(0, 0), (1, 0), (2, 0), (3, 0)]);
    assert_eq!(keys.steps(), [Step::Move(Move::LeftWall), Step::Drop]);
    // The previews are the drills to come: the I for its 17 places.
    assert!(v.next.iter().flatten().all(|&p| p == Piece::I));
    assert_eq!((v.hud.drill, v.hud.drills, v.hud.fewest), (Some(1), Some(SPOTS as u16), Some(0)));
    s.advance(SECOND);
    assert_eq!(s.view().active.map(|a| a.piece), Some(Piece::I));
    // The default program goes I, O, T, S, Z, J, L, each piece's places in order.
    let p = &s.coach().unwrap().program;
    assert_eq!(p.kind, ProgramKind::Default { from: 0 });
    let pieces: Vec<Piece> = p.drills.iter().map(|&i| finesse::spot(i).unwrap().0).collect();
    let mut runs: Vec<(Piece, usize)> = Vec::new();
    for q in pieces {
        match runs.last_mut() {
            Some((r, n)) if *r == q => *n += 1,
            _ => runs.push((q, 1)),
        }
    }
    assert_eq!(
        runs,
        [(Piece::I, 17), (Piece::O, 9), (Piece::T, 34), (Piece::S, 17), (Piece::Z, 17), (Piece::J, 34), (Piece::L, 34)]
    );
}

/// The coach shows no ghost, in any ghost style, though the setting is on and a run of another mode with the same
/// settings shows one: the place's outline is what the piece is read against (the owner's words of 2026-12-21).
/// Its intro page says the mode sets the ghost.
#[test]
fn the_coach_shows_no_ghost_whatever_the_setting() {
    for style in 0..3 {
        let set = [(SettingId::Ghost, 1), (SettingId::GhostStyle, style)];
        let s = coach(&set);
        assert!(s.view().active.is_some(), "style {style}: a piece in play");
        assert_eq!(s.view().ghost, None, "style {style}: no ghost in the coach");
        let mut other = Session::new(start(ModeId::Vigilia, 0, 7, &set));
        other.advance(SECOND);
        assert!(other.view().ghost.is_some(), "style {style}: Vigilia's ghost");
    }
    assert!(game_play::modes::mode(ModeId::Escuela).fixed.contains(&SettingId::Ghost));
}

#[test]
fn a_drill_counts_its_keys_and_each_starts_on_an_empty_field() {
    let mut s = coach(&[]);
    let t = SECOND + 100 * MS;
    // Drill 1, the I against the left wall: left held to the wall is one key, the drop another. The fewest.
    held(&mut s, t, Action::Left);
    tap(&mut s, t + 400 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 0, keys: 2, fewest: 2, right_spot: true });
    assert!(last(&s).correct());
    // The field is empty again, the next I where it enters, the next drill's place shown.
    assert!(s.view().board.is_empty());
    assert_eq!(span(&s), (3, 6));
    let c = s.view().coach.unwrap();
    assert_eq!(c.drill, 1);
    assert_eq!(c.target.unwrap().0, [(1, 0), (2, 0), (3, 0), (4, 0)]);
    assert_eq!(c.last.unwrap().0, last(&s));
    assert_eq!(s.view().hud.fewest, Some(1));

    // Drill 2, two columns left: two taps and the drop.
    let t = t + SECOND;
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::Left);
    tap(&mut s, t + 100 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 1, keys: 3, fewest: 3, right_spot: true });

    // Drill 3, one column left: a stray tap right and back is a mistake, though the piece rests in its place.
    let t = t + SECOND;
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::Right);
    tap(&mut s, t + 100 * MS, Action::Left);
    tap(&mut s, t + 150 * MS, Action::HardDrop);
    let d = last(&s);
    assert_eq!(d, Drill { spot: 2, keys: 4, fewest: 2, right_spot: true });
    assert!(!d.correct());

    // Drill 4, where it enters: the drop alone; a tap right puts it in the wrong place.
    let t = t + SECOND;
    tap(&mut s, t, Action::Right);
    tap(&mut s, t + 50 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 3, keys: 2, fewest: 1, right_spot: false });

    // Drill 5, one column right: right held into auto shift is one key however far it goes (here to the wall: the
    // wrong place, in two keys).
    let t = t + SECOND;
    held(&mut s, t, Action::Right);
    tap(&mut s, t + 400 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 4, keys: 2, fewest: 2, right_spot: false });

    // Soft drop in the Standard style is a key too: drill 6 (two columns right) in four.
    let t = t + SECOND;
    tap(&mut s, t, Action::Right);
    tap(&mut s, t + 50 * MS, Action::Right);
    tap(&mut s, t + 100 * MS, Action::SoftDrop);
    tap(&mut s, t + 150 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 5, keys: 4, fewest: 3, right_spot: true });
    // Two keys at the same moment are two keys: drill 7 (right held, the drop at its release) is the fewest.
    let t = t + SECOND;
    s.press(t, Action::Right);
    s.press(t + 300 * MS, Action::HardDrop);
    s.release(t + 300 * MS, Action::Right);
    s.release(t + 300 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: 6, keys: 2, fewest: 2, right_spot: true });
    let c = s.coach().unwrap();
    assert_eq!((c.done.len(), c.fewest_count()), (7, 3));
    assert_eq!(c.top_mistakes(3), [(2, 1), (3, 1), (4, 1)]);
    // (no lines, no records: a drill is a piece)
    assert_eq!((s.stats().pieces, s.stats().lines), (7, 0));
}

#[test]
fn the_arcade_style_drops_then_locks_with_soft_drop() {
    let mut s = coach(&[(SettingId::ControlStyle, 1)]);
    let c = s.view().coach.unwrap();
    assert_eq!(c.target.unwrap().1.steps(), [Step::Move(Move::LeftWall), Step::Drop, Step::Lock]);
    let t = SECOND + 100 * MS;
    held(&mut s, t, Action::Left);
    tap(&mut s, t + 400 * MS, Action::HardDrop);
    // (dropped, not locked: the drill is still in play)
    s.advance(t + 440 * MS);
    assert!(s.game().grounded() && s.coach().unwrap().done.is_empty());
    tap(&mut s, t + 450 * MS, Action::SoftDrop);
    s.advance(t + 500 * MS);
    assert_eq!(last(&s), Drill { spot: 0, keys: 3, fewest: 3, right_spot: true });
    // Soft drop held alone: the piece falls at its speed, and locks as it lands. A key fewer, right too.
    let mut t = t + SECOND;
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::Left);
    t += 100 * MS;
    s.press(t, Action::SoftDrop);
    while s.coach().unwrap().done.len() < 2 {
        t += 10 * MS;
        s.advance(t);
    }
    s.release(t, Action::SoftDrop);
    assert_eq!(last(&s), Drill { spot: 1, keys: 3, fewest: 3, right_spot: true });
    // The drop key and the wait on the floor, half a second: right too.
    let t = t + SECOND;
    tap(&mut s, t, Action::Left);
    tap(&mut s, t + 50 * MS, Action::HardDrop);
    s.advance(t + 500 * MS);
    assert_eq!(s.coach().unwrap().done.len(), 2);
    s.advance(t + 600 * MS);
    let d = last(&s);
    assert_eq!(d, Drill { spot: 2, keys: 2, fewest: 2, right_spot: true });
    assert!(d.correct());
}

#[test]
fn a_turn_held_into_the_next_entry_counts_as_the_turn_it_replaces() {
    // Two drills of the T pointing right where it turns (rotate right, the drop), initial rotation on.
    let t_right = (finesse::first_of(Piece::T) + 8 + 4) as u8;
    let mut s = Session::new(start(ModeId::Escuela, 0, 7, &[(SettingId::InitialRotation, 1)]));
    assert!(s.set_program(Program { kind: ProgramKind::Weak, drills: vec![t_right, t_right, t_right] }));
    s.advance(SECOND);
    let keys = s.view().coach.unwrap().target.unwrap().1;
    assert_eq!(keys.steps(), [Step::Move(Move::Cw), Step::Drop]);
    assert!(keys.held_turn, "the turn may be held while the piece enters");
    let t = SECOND + 100 * MS;
    // Rotate right held, the drop: the next T enters turned by the same key, still held.
    s.press(t, Action::RotateCw);
    tap(&mut s, t + 50 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: t_right, keys: 2, fewest: 2, right_spot: true });
    assert_eq!(s.view().active.map(|a| a.rot), Some(game_core::Rot::Right));
    s.release(t + 100 * MS, Action::RotateCw);
    // Its drop alone: the held turn counts for it once, so two keys, the fewest.
    tap(&mut s, t + 150 * MS, Action::HardDrop);
    assert_eq!(last(&s), Drill { spot: t_right, keys: 2, fewest: 2, right_spot: true });
    // The turn pressed again, not held across: counted once.
    tap(&mut s, t + 200 * MS, Action::RotateCw);
    tap(&mut s, t + 250 * MS, Action::HardDrop);
    assert_eq!(s.outcome().map(|o| o.end), Some(End::Goal));
    assert_eq!(last(&s), Drill { spot: t_right, keys: 2, fewest: 2, right_spot: true });
}

#[test]
fn a_program_comes_before_the_first_piece_and_the_last_drill_ends_the_run() {
    let mut s = Session::new(start(ModeId::Escuela, 0, 7, &[]));
    let o = finesse::first_of(Piece::O) as u8;
    assert!(!s.set_program(Program { kind: ProgramKind::Review, drills: vec![] }), "an empty program");
    assert!(s.set_program(Program { kind: ProgramKind::Review, drills: vec![o + 4, o, 3] }));
    // (the previews: the program's pieces, and none past its end)
    assert_eq!(s.view().next[..4], [Some(Piece::O), Some(Piece::O), Some(Piece::I), None]);
    s.advance(SECOND);
    assert_eq!(s.view().next[..3], [Some(Piece::O), Some(Piece::I), None]);
    assert!(!s.set_program(Program::default_from(0)), "too late once a piece has entered");
    let t = SECOND + 100 * MS;
    tap(&mut s, t, Action::HardDrop);
    held(&mut s, t + 100 * MS, Action::Left);
    tap(&mut s, t + 500 * MS, Action::HardDrop);
    assert_eq!(s.status(), Status::Playing);
    assert_eq!(s.view().active.map(|a| a.piece), Some(Piece::I));
    tap(&mut s, t + 600 * MS, Action::HardDrop);
    let out = s.outcome().unwrap();
    assert_eq!((out.end, out.ranked), (End::Goal, false));
    assert!(s.view().coach.unwrap().target.is_none());
    assert!(!s.replay_valid(), "the program is the save's: no replay");
    assert_eq!(s.coach().unwrap().fewest_count(), 3);
}

#[test]
fn a_suspended_coach_resumes_mid_program_and_counts_on() {
    for style in [0, 1] {
        let mut s = coach(&[(SettingId::ControlStyle, style)]);
        // (the drop key's lock: at once, or by soft drop after it in the Arcade style)
        let (drop, dropped): (fn(&mut Session, Micros), u8) = if style == 0 {
            (|s, t| tap(s, t, Action::HardDrop), 1)
        } else {
            let both = |s: &mut Session, t| {
                tap(s, t, Action::HardDrop);
                tap(s, t + 40 * MS, Action::SoftDrop);
            };
            (both, 2)
        };
        let t = SECOND + 100 * MS;
        s.press(t, Action::Left);
        s.release(t + 400 * MS, Action::Left);
        drop(&mut s, t + 450 * MS);
        let t = t + 2 * SECOND;
        tap(&mut s, t, Action::Left);
        s.release_all(t + 100 * MS);
        let bytes = s.encode();
        let mut r = Session::decode(&bytes).expect("resumes");
        assert_eq!(r.coach(), s.coach());
        assert_eq!(r.view().coach, s.view().coach);
        assert_eq!(r.view().active, s.view().active);
        // (the tap before the suspension counts with the one after it)
        tap(&mut r, t + 200 * MS, Action::Left);
        drop(&mut r, t + 300 * MS);
        let keys = 2 + dropped;
        assert_eq!(last(&r), Drill { spot: 1, keys, fewest: keys, right_spot: true });
    }
}

#[test]
fn the_save_keeps_the_book_and_the_next_program_follows_it() {
    let mut f = SaveFile::new();
    // A first run left after three drills, one of them a mistake.
    let mut s = coach(&[]);
    let t = SECOND + 100 * MS;
    held(&mut s, t, Action::Left);
    tap(&mut s, t + 400 * MS, Action::HardDrop);
    tap(&mut s, t + 500 * MS, Action::HardDrop);
    tap(&mut s, t + 600 * MS, Action::Left);
    tap(&mut s, t + 700 * MS, Action::HardDrop);
    s.quit(t + SECOND);
    f.finish_run(&s, 1);
    assert_eq!(f.lifetime.games[ModeId::Escuela as usize], 1);
    let rules = *s.game().rules();
    let book = f.coach.book(&rules);
    assert_eq!((book.next, book.misses(1), book.weak()), (3, 1, vec![1]));
    for other in [Rules { half_turns: false, ..rules }, Rules { arcade: true, ..rules }] {
        assert_eq!(f.coach.book(&other).next, 0, "half turns off and the Arcade style keep their own");
    }
    // Kept in the file.
    let g = SaveFile::decode(&f.encode());
    assert_eq!(g.coach, f.coach);
    // The next run goes on from the fourth place.
    let p = Program::next_for(g.coach.book(&rules), 9);
    assert_eq!((p.kind, p.drills.first()), (ProgramKind::Default { from: 3 }, Some(&3)));
    let mut s = Session::new(start(ModeId::Escuela, 0, 7, &[]));
    assert!(s.set_program(p));
    s.advance(SECOND);
    assert_eq!(s.view().coach.unwrap().target.unwrap().0, finesse::spot(3).unwrap().1);
}

/// With soft drop at Instant the press that locks an Arcade drill is done with: the next drill's piece waits where it
/// enters, as it would with the key up, until soft drop is pressed again, on a second key too.
#[test]
fn at_instant_a_soft_drop_held_past_a_lock_leaves_the_next_drill_alone() {
    use Action::{HardDrop, Left, SoftDrop};
    let mut s = coach(&[(SettingId::ControlStyle, 1), (SettingId::Sdf, 41)]);
    let entry = s.view().active.map(|a| a.cells());
    let t = SECOND + 10 * MS;
    let done = |s: &Session| s.coach().unwrap().done.len();
    s.press(t, SoftDrop);
    s.advance(t + SECOND);
    assert_eq!((done(&s), s.view().active.map(|a| a.cells())), (1, entry), "locked, and the next is where it enters");
    // The drop key takes it down, and the key held since before locks nothing: the lock delay does.
    tap(&mut s, t + SECOND, HardDrop);
    assert!(s.game().grounded() && done(&s) == 1);
    s.advance(t + 2 * SECOND);
    assert_eq!((done(&s), last(&s).keys), (2, 1));
    // A second key on soft drop is a press again: it takes the next one down and locks it, one key.
    held(&mut s, t + 2 * SECOND, Left);
    s.press(t + 3 * SECOND, SoftDrop);
    assert_eq!((done(&s), last(&s).keys), (3, 2));
    s.release(t + 3 * SECOND + 50 * MS, SoftDrop);
    s.release(t + 3 * SECOND + 60 * MS, SoftDrop);
    // Let go and pressed once more it works as ever.
    tap(&mut s, t + 4 * SECOND, SoftDrop);
    assert_eq!((done(&s), last(&s).keys), (4, 1));
}
