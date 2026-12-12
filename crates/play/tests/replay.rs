//! Replays and determinism (DESIGN.md 7.9, the determinism contract of section 3): 200 random sessions per mode,
//! each with random settings, random inputs (bot placements and key mashing) at random times and random extra
//! `advance` calls. Each must play back from its log to the same digest, survive the codec, and give the same game
//! as a session driven in fixed steps.

mod common;

use common::*;
use game_core::{Micros, Rng, MS, SECOND};
use game_play::modes::{mode, ModeId};
use game_play::replay::{Replay, KEEP_MAX};
use game_play::session::{Session, Start};
use game_play::settings::SettingId;

/// Settings a random run may change, with the values it picks from.
const KNOBS: &[(SettingId, &[u32])] = &[
    (SettingId::Das, &[50, 100, 133, 200]),
    (SettingId::Arr, &[0, 0, 16, 33]),
    (SettingId::Sdf, &[5, 20, 41]),
    (SettingId::Dcd, &[0, 0, 50]),
    (SettingId::LockDelay, &[100, 500, 1000]),
    (SettingId::MoveResets, &[0, 15, 31]),
    (SettingId::EntryDelay, &[0, 0, 100]),
    (SettingId::ClearDelay, &[0, 0, 300]),
    (SettingId::Hold, &[0, 1, 1]),
    (SettingId::Previews, &[0, 3, 5, 6]),
    (SettingId::InitialRotation, &[0, 1]),
    (SettingId::InitialHold, &[0, 1]),
    (SettingId::HalfTurns, &[0, 1]),
    (SettingId::Kicks, &[0, 0, 1]),
    (SettingId::Randomizer, &[0, 1, 2]),
    (SettingId::Twists, &[0, 1, 2]),
    (SettingId::FieldHeight, &[0, 1]),
    (SettingId::VigiliaStartLevel, &[1, 1, 5, 12]),
    (SettingId::VigiliaCurve, &[0, 1, 2]),
    (SettingId::CarreraGravity, &[0, 1, 2, 3]),
    (SettingId::OfrendaGravity, &[0, 1, 2]),
    (SettingId::TallerGravity, &[0, 1, 2, 3]),
    (SettingId::TallerLevel, &[1, 10, 20]),
    (SettingId::TallerRubble, &[0, 5, 18]),
];

fn random_start(m: ModeId, i: u64) -> Start {
    let seed = (m as u64) << 32 | i;
    let mut r = Rng::new(seed, 5);
    let variant = r.below(mode(m).variants.len() as u32) as u8;
    let mut set = Vec::new();
    for &(id, values) in KNOBS {
        if r.below(3) == 0 {
            set.push((id, values[r.below(values.len() as u32) as usize]));
        }
    }
    let mut st = start(m, variant, seed.wrapping_mul(0x9e37_79b9_7f4a_7c15), &set);
    st.countdown = r.below(4) != 0;
    st
}

/// Runs `s` from its log alone, advancing in fixed steps between events, and returns its final digest.
fn drive_in_steps(replay: &Replay, step: Micros) -> u32 {
    let h = &replay.header;
    let mut s = Session::new(Start {
        mode: h.mode,
        variant: h.variant,
        seed: h.seed,
        settings: h.settings.clone(),
        countdown: h.countdown,
    });
    let mut t = 0;
    for e in &replay.events {
        while t + step < e.t {
            t += step;
            s.advance(t);
        }
        if e.down {
            s.press(e.t, e.action);
        } else {
            s.release(e.t, e.action);
        }
    }
    while t + step < h.end_time {
        t += step;
        s.advance(t);
    }
    s.advance(h.end_time);
    if s.outcome().is_none() {
        s.quit(h.end_time);
    }
    s.game().digest()
}

fn check_mode(m: ModeId, runs: u64) {
    let mut bytes_total = 0usize;
    let mut longest = 0usize;
    let mut ended = 0;
    for i in 0..runs {
        let st = random_start(m, i);
        let mut s = Session::new(st.clone());
        random_play(&mut s, st.seed ^ 0x55, 25 * SECOND, true);
        if s.outcome().is_none() {
            let t = s.now() + 300 * MS;
            s.quit(t);
        } else {
            ended += 1;
        }
        let r = s.replay().clone();
        assert_eq!(r.header.digest, s.game().digest(), "{m:?} run {i}");
        assert!(r.verify(), "{m:?} run {i} does not play back: {st:?}");

        let mut enc = Vec::new();
        r.encode(&mut enc);
        let back = Replay::decode(&enc).unwrap_or_else(|| panic!("{m:?} run {i} does not decode"));
        assert_eq!(back, r, "{m:?} run {i}");
        bytes_total += enc.len();
        longest = longest.max(enc.len());

        // The same log driven in fixed steps (a quarter of the runs, to keep the suite quick).
        if i % 4 == 0 {
            let step = [7, 33, 100][(i / 4 % 3) as usize] * MS;
            assert_eq!(drive_in_steps(&r, step), r.header.digest, "{m:?} run {i} in steps");
        }
    }
    assert!(longest < KEEP_MAX);
    eprintln!(
        "{m:?}: {runs} runs, {ended} ended on their own, replays {} bytes on average, {longest} at most",
        bytes_total / runs as usize
    );
}

#[test]
fn vigilia_replays() {
    check_mode(ModeId::Vigilia, 200);
}

#[test]
fn carrera_replays() {
    check_mode(ModeId::Carrera, 200);
}

#[test]
fn vela_replays() {
    check_mode(ModeId::Vela, 200);
}

#[test]
fn ofrenda_replays() {
    check_mode(ModeId::Ofrenda, 200);
}

#[test]
fn cripta_replays() {
    check_mode(ModeId::Cripta, 200);
}

#[test]
fn catrina_replays() {
    check_mode(ModeId::Catrina, 200);
}

#[test]
fn tierra_replays() {
    check_mode(ModeId::Tierra, 200);
}

/// Practice keeps no replay (an undo breaks it), but a practice run with no undo still plays back.
#[test]
fn taller_replays() {
    check_mode(ModeId::Taller, 200);
}

#[test]
fn a_replay_ends_where_the_run_ended() {
    let mut s = Session::new(start(ModeId::Carrera, 0, 3, &[]));
    bot_play(&mut s, 0, 10 * MINUTE, 50 * MS);
    let r = s.replay().clone();
    let mut p = r.player().unwrap();
    let mut t = 0;
    while !p.done() {
        t += 100 * MS;
        p.advance(t);
        assert!(p.session().now() <= r.header.end_time);
    }
    assert_eq!(p.session().outcome(), s.outcome());
    assert_eq!(p.session().stats(), s.stats());
    // A tampered log no longer verifies.
    let mut bad = r.clone();
    let i = bad.events.iter().position(|e| e.down).unwrap();
    bad.events.remove(i);
    assert!(!bad.verify());
}
