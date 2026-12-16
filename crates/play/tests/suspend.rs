//! Suspending a run (DESIGN.md 7.11 SUSPEND, 8.6): a paused session encoded, decoded and played on is the same run
//! as the one that never left, its replay included.

mod common;

use common::*;
use game_core::{Micros, Rng, ENGINE_OLDEST, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::modes::ModeId;
use game_play::save::SaveFile;
use game_play::session::{Session, Status};
use game_play::settings::SettingId;

/// Bot play on two sessions at once: the plan comes from the first, and both get the same keys.
fn twin_play(a: &mut Session, b: &mut Session, from: Micros, until: Micros, every: Micros) {
    let mut t = from;
    while t <= until && a.status() != Status::Finished {
        a.advance(t);
        b.advance(t);
        if let Some(keys) = plan(a.game(), t) {
            tap(a, t, &keys);
            tap(b, t, &keys);
        }
        t += every;
    }
}

fn same(a: &Session, b: &Session, what: &str) {
    assert_eq!(a.game().digest(), b.game().digest(), "{what}: game");
    assert_eq!(a.stats(), b.stats(), "{what}: stats");
    assert_eq!(a.view().hud, b.view().hud, "{what}: hud");
    assert_eq!(a.view().notice, b.view().notice, "{what}: notice");
    assert_eq!(a.status(), b.status(), "{what}: status");
    assert_eq!(a.now(), b.now(), "{what}: clock");
    assert_eq!(a.outcome(), b.outcome(), "{what}: outcome");
    if b.replay_valid() {
        assert_eq!(a.replay().events, b.replay().events, "{what}: log");
    }
    assert_eq!(a.next_deadline(), b.next_deadline(), "{what}: next deadline");
}

#[test]
fn a_suspended_run_goes_on_as_if_it_never_left() {
    for m in ModeId::ALL {
        for seed in 0..6u64 {
            let mut set = vec![];
            if m == ModeId::Taller {
                set.push((SettingId::TallerRubble, 4));
            }
            let st = start(m, (seed % 2) as u8, 1000 + seed, &set);
            let mut a = Session::new(st.clone());
            let mut r = Rng::new(seed, 9);
            let pause = (1_000 + r.below(20_000)) as Micros * MS;
            bot_play(&mut a, 0, pause, (40 + 20 * seed) * MS);
            if a.status() == Status::Finished {
                continue;
            }
            a.release_all(pause + MS);
            let bytes = a.encode();
            let mut b = Session::decode(&bytes).unwrap_or_else(|| panic!("{m:?} seed {seed} decodes"));
            same(&a, &b, "after decode");
            assert_eq!(a.replay_valid(), b.replay_valid());
            assert_eq!(b.start().settings, st.settings);
            twin_play(&mut a, &mut b, pause + 500 * MS, pause + 20 * SECOND, 60 * MS);
            if a.outcome().is_none() {
                let t = a.now() + 10 * MS;
                a.quit(t);
                b.quit(t);
            }
            same(&a, &b, "after play");
            if a.replay_valid() {
                assert!(b.replay().verify(), "{m:?} seed {seed}: the resumed run's replay plays back");
            }
        }
    }
}

/// A run suspended by 0.3.1 (engine 2, its pieces entering in the top visible rows) comes back under its own rule
/// and goes on as if it never left; a new run is engine 3, entering above the field.
#[test]
fn an_engine_2_run_comes_back_by_its_own_entry_rule() {
    for m in [ModeId::Carrera, ModeId::Cripta, ModeId::Ofrenda] {
        let st = start(m, 0, 77, &[]);
        let mut a = Session::with_engine(st.clone(), ENGINE_OLDEST);
        assert!(!a.game().rules().enter_above);
        bot_play(&mut a, 0, 8 * SECOND, 60 * MS);
        if a.status() == Status::Finished {
            continue;
        }
        a.release_all(8 * SECOND + MS);
        let bytes = a.encode();
        assert_eq!(bytes[..2], ENGINE_OLDEST.to_le_bytes(), "{m:?}: suspended as engine 2");
        let mut b = Session::decode(&bytes).expect("an engine 2 run decodes");
        assert!(!b.game().rules().enter_above, "{m:?}: by the old rule");
        same(&a, &b, "after decode");
        twin_play(&mut a, &mut b, 8 * SECOND + 500 * MS, 30 * SECOND, 60 * MS);
        if a.outcome().is_none() {
            let t = a.now() + 10 * MS;
            a.quit(t);
            b.quit(t);
        }
        same(&a, &b, "after play");
        if b.replay_valid() {
            assert_eq!(b.replay().header.engine, ENGINE_OLDEST);
            assert!(b.replay().verify(), "{m:?}: its replay plays back by the old rule");
        }
    }
    assert!(Session::new(start(ModeId::Carrera, 0, 77, &[])).game().rules().enter_above);
    // (the game inside must agree with the engine outside: an engine 2 run whose game enters above is refused)
    let mut a = Session::new(start(ModeId::Carrera, 0, 77, &[]));
    bot_play(&mut a, 0, 3 * SECOND, 60 * MS);
    a.release_all(3 * SECOND + MS);
    let mut bytes = a.encode();
    bytes[..2].copy_from_slice(&ENGINE_OLDEST.to_le_bytes());
    assert!(Session::decode(&bytes).is_none());
}

#[test]
fn a_run_left_with_keys_held_comes_back_with_none() {
    let mut a = Session::new(start(ModeId::Carrera, 1, 5, &[]));
    a.advance(SECOND);
    a.press(SECOND + 10 * MS, Action::Left);
    a.press(SECOND + 20 * MS, Action::SoftDrop);
    assert!(a.game().soft_drop().is_some());
    let bytes = a.encode();
    let mut b = Session::decode(&bytes).unwrap();
    assert!(!b.replay_valid() && a.replay_valid());
    assert_eq!(b.game().soft_drop(), None, "no soft drop the fresh keys could not let go of");
    assert_eq!(b.view().active, a.view().active);
    // Letting go of the keys the decoded run does not hold changes nothing.
    let mut c = Session::decode(&bytes).unwrap();
    b.release(SECOND + 30 * MS, Action::Left);
    b.release(SECOND + 30 * MS, Action::SoftDrop);
    c.advance(SECOND + 30 * MS);
    assert_eq!(b.replay().events.len(), 0);
    assert_eq!(b.game().digest(), c.game().digest());
}

#[test]
fn a_finished_run_round_trips_too() {
    let mut a = Session::new(start(ModeId::Carrera, 0, 3, &[]));
    bot_play(&mut a, 0, 10 * MINUTE, 50 * MS);
    assert!(a.outcome().is_some());
    let b = Session::decode(&a.encode()).unwrap();
    same(&a, &b, "finished");
    assert_eq!(b.replay().header, a.replay().header);
}

#[test]
fn practice_comes_back_after_an_undo_without_its_undo_entries() {
    let mut a = Session::new(start(ModeId::Taller, 0, 6, &[]));
    bot_play(&mut a, 0, 3 * SECOND, 100 * MS);
    let t = a.now() + 50 * MS;
    assert!(a.undo(t));
    a.release_all(t + 10 * MS);
    let mut b = Session::decode(&a.encode()).unwrap();
    same(&a, &b, "after undo");
    assert!(!b.can_undo(), "undo entries are not suspended");
    twin_play(&mut a, &mut b, t + 100 * MS, t + 5 * SECOND, 100 * MS);
    same(&a, &b, "after play");
    assert!(b.can_undo(), "new entries gather again");
}

#[test]
fn damaged_or_foreign_bytes_are_refused() {
    let mut a = Session::new(start(ModeId::Vela, 1, 5, &[]));
    bot_play(&mut a, 0, 5 * SECOND, 100 * MS);
    a.release_all(5 * SECOND);
    let bytes = a.encode();
    assert!(Session::decode(&bytes).is_some());
    assert!(Session::decode(&[]).is_none());
    for cut in [1, 2, 3, 10, bytes.len() / 2, bytes.len() - 1] {
        assert!(Session::decode(&bytes[..cut]).is_none(), "cut at {cut}");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(Session::decode(&longer).is_none());
    let mut other = bytes.clone();
    other[..2].copy_from_slice(&(ENGINE_VERSION + 1).to_le_bytes());
    assert!(Session::decode(&other).is_none(), "another engine's run is refused");
    other[..2].copy_from_slice(&(ENGINE_OLDEST - 1).to_le_bytes());
    assert!(Session::decode(&other).is_none(), "and one older than the oldest that still plays");
}

#[test]
fn a_suspended_run_survives_the_save_file() {
    let mut a = Session::new(start(ModeId::Cripta, 1, 8, &[]));
    bot_play(&mut a, 0, 4 * SECOND, 60 * MS);
    a.release_all(4 * SECOND);
    let mut f = SaveFile::new();
    f.suspended = Some(a.encode());
    let g = SaveFile::decode(&f.encode());
    let b = Session::decode(g.suspended.as_deref().unwrap()).unwrap();
    same(&a, &b, "through the save file");
}

#[test]
fn the_app_resumes_a_run_on_a_clock_that_goes_on_from_it() {
    use game_play::clock::GameClock;
    // The app plays, pauses (the run suspended), leaves, and comes back with the app clock elsewhere.
    let mut clock = GameClock::new(u32::MAX - 3_000);
    let mut a = Session::new(start(ModeId::Vela, 0, 5, &[]));
    let mut app = u32::MAX - 3_000;
    for _ in 0..300 {
        app = app.wrapping_add(16);
        let t = clock.read(app);
        a.advance(t);
    }
    clock.pause(app);
    let t = clock.read(app);
    a.release_all(t);
    let bytes = a.encode();
    let left = a.view().hud.time_left.unwrap();

    let mut b = Session::decode(&bytes).unwrap();
    let mut clock = GameClock::continuing(123_456, b.now());
    assert_eq!(clock.read(200_000), b.now(), "paused on the pause screen");
    clock.resume(200_000);
    let t = clock.read(200_016);
    b.advance(t);
    assert_eq!(b.view().hud.time_left, Some(left - 16 * MS));
}
