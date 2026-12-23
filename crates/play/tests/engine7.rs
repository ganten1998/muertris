//! What engine 7 plays, as its own code recorded it (0.3.11, before engine 8): for every mode a run in
//! the Standard style and one in the Arcade style as it was, about 30 s of a busy player, some with rubble from
//! outside. `data/engine7` keeps each run's replay, the run as it was suspended half way, and in `ends.txt` a line on
//! how it ended.
//!
//! An old run stays as it was, to the bit: its replay ends on its digest and is written back the same, and the
//! suspended run resumes, is written back the same, and goes on to the same end. But for finesse in the Arcade style:
//! what that style's fewest keys were is no longer known (0.3.12, DESIGN.md 7.14), so its runs show no count, are
//! written back without the one they were suspended with, and its coach's are not resumed.

mod common;

use std::path::PathBuf;

use common::*;
use game_core::{Micros, MS, SECOND};
use game_handling::Action;
use game_play::modes::{mode, ModeId};
use game_play::replay::Replay;
use game_play::session::{Session, Start, Status};
use game_play::settings::{SettingId, Settings};

const ENGINE: u16 = 7;
/// When each run was suspended, and when it was left.
const HALF: Micros = 15 * SECOND;
const END: Micros = 30 * SECOND;

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/engine7").join(name)
}

/// Every run recorded: its name, mode and style.
fn runs() -> impl Iterator<Item = (String, ModeId, bool)> {
    let of =
        |m: ModeId| [("standard", false), ("arcade", true)].map(|(s, a)| (format!("{m:?}-{s}").to_lowercase(), m, a));
    ModeId::ALL.into_iter().flat_map(of)
}

/// How a run ended: its digest, and what the player is shown of it.
fn end_line(name: &str, s: &Session) -> String {
    let (st, o) = (s.stats(), s.outcome().expect("it ended"));
    let finesse = st.finesse.map_or("none".into(), |f| format!("{}/{}", f.faults, f.judged));
    format!(
        "{name} {:?} digest {:08x} time {} pieces {} lines {} score {} attack {} presses {} finesse {finesse}\n",
        o.end,
        s.game().digest(),
        o.time,
        st.pieces,
        st.lines,
        st.score,
        st.attack,
        st.presses,
    )
}

/// The run `name` as it was suspended, resumed and played on from the replay's keys and rubble after that.
fn play_on(name: &str, suspended: &[u8], r: &Replay) -> Session {
    let mut s = Session::decode(suspended).unwrap_or_else(|| panic!("{name} resumes"));
    let back = s.encode();
    if r.header.settings.arcade() {
        // (as a run suspended before 0.3.11, which ends where the count begins; and so from then on)
        assert!(back.len() < suspended.len() && suspended.starts_with(&back), "{name}: written back without its count");
        let again = Session::decode(&back).unwrap_or_else(|| panic!("{name} resumes again"));
        assert!(again.encode() == back, "{name}: written back a second time as the first");
    } else {
        assert!(back == suspended, "{name}: the suspended run written back as it was");
    }
    let from = s.now();
    let mut outside = r.outside.iter().filter(|e| e.t > from).peekable();
    for (i, e) in r.events.iter().enumerate().filter(|(_, e)| e.t > from) {
        while let Some(o) = outside.next_if(|o| o.after as usize <= i) {
            assert!(s.add_rubble(o.t, o.rows, o.hole));
        }
        if e.down {
            s.press(e.t, e.action);
        } else {
            s.release(e.t, e.action);
        }
    }
    for o in outside {
        assert!(s.add_rubble(o.t, o.rows, o.hole));
    }
    s.advance(r.header.end_time);
    s.quit(r.header.end_time);
    s
}

#[test]
fn an_engine_7_run_plays_on_to_the_bit() {
    let ends = std::fs::read_to_string(file("ends.txt")).expect("ends.txt");
    let mut ends = ends.lines();
    for (name, m, arcade) in runs() {
        let read = |ext: &str| std::fs::read(file(&format!("{name}.{ext}"))).expect(&name);
        let (replay, suspended) = (read("replay"), read("suspended"));
        let end = ends.next().expect("a line a run");

        let r = Replay::decode(&replay).unwrap_or_else(|| panic!("{name} decodes"));
        assert_eq!((r.header.engine, r.header.mode, r.header.settings.arcade()), (ENGINE, m, arcade), "{name}");
        let mut back = Vec::new();
        r.encode(&mut back);
        assert!(back == replay, "{name}: the replay written back as it was");
        assert!(r.verify(), "{name}: the replay ends on its digest");

        if arcade && m == ModeId::Escuela {
            assert!(Session::decode(&suspended).is_none(), "{name}: no fewest keys to judge its drills by");
            continue;
        }
        let s = play_on(&name, &suspended, &r);
        // (the count of a line recorded in the Arcade style is what engine 7 showed)
        let end = if arcade { end.split(" finesse ").next().unwrap().to_owned() + " finesse none" } else { end.into() };
        assert_eq!(end_line(&name, &s).trim_end(), end, "resumed");
        if s.replay_valid() {
            assert_eq!(s.replay(), &r, "{name}: the resumed run's own replay");
        }
    }
    assert_eq!(ends.next(), None);
}

/// The settings a run was recorded with: a few away from their defaults, different from mode to mode.
fn recorded_start(m: ModeId, arcade: bool, seed: u64) -> Start {
    let sets: [&[(SettingId, u32)]; 4] = [
        &[],
        &[(SettingId::Das, 133), (SettingId::Arr, 33), (SettingId::Sdf, 20), (SettingId::InitialRotation, 1)],
        &[(SettingId::EntryDelay, 100), (SettingId::ClearDelay, 300), (SettingId::InitialHold, 1)],
        &[(SettingId::Dcd, 50), (SettingId::Arr, 16), (SettingId::FieldHeight, 1), (SettingId::Kicks, 1)],
    ];
    let n = m as usize + arcade as usize;
    let mut set = sets[n % 4].to_vec();
    set.push((SettingId::ControlStyle, arcade as u32));
    if m == ModeId::Taller {
        set.push((SettingId::TallerRubble, 3));
    }
    start(m, (n % mode(m).variants.len().max(1)) as u8, 7_000 + seed, &set)
}

/// Writes the files again. They are engine 7's own: what a later engine writes here is no proof of them.
#[test]
#[ignore = "writes data/engine7 again"]
fn record() {
    std::fs::create_dir_all(file("")).unwrap();
    let mut ends = String::new();
    for (name, m, arcade) in runs() {
        // (the first seed whose run is long enough to show something)
        let (suspended, s) = (0..200)
            .find_map(|seed| {
                let mut s = Session::with_engine(recorded_start(m, arcade, seed), ENGINE);
                let rubble = (m as usize + arcade as usize) % 2 == 1 && m != ModeId::Escuela;
                let mut busy = Busy::new(seed, arcade, rubble);
                busy.play(&mut s, HALF);
                s.release_all(HALF);
                // (written by a run that has itself been resumed, whose presses so far are where a resume puts them)
                let suspended = Session::decode(&s.encode()).expect("it resumes").encode();
                let half = s.stats().pieces;
                busy.play(&mut s, END);
                s.quit(END);
                let st = s.stats();
                let long = half >= 10 && st.pieces >= half + 10 && (st.lines >= 3 || m == ModeId::Escuela);
                long.then_some((suspended, s))
            })
            .unwrap_or_else(|| panic!("{name}: no seed plays long enough"));
        let mut replay = Vec::new();
        s.replay().encode(&mut replay);
        std::fs::write(file(&format!("{name}.replay")), replay).unwrap();
        std::fs::write(file(&format!("{name}.suspended")), suspended).unwrap();
        ends.push_str(&end_line(&name, &s));
    }
    std::fs::write(file("ends.txt"), ends).unwrap();
}

/// Soft drop held where each piece is on the stack as it enters, in a mode a full field only restarts: the Arcade style
/// as it was locks piece after piece at one moment, and would for ever. Such a run comes back and its call ends
/// (`Session::drain`); let go, it plays on.
#[test]
fn a_soft_drop_with_no_end_ends() {
    let cases = [(ModeId::Taller, SettingId::TallerGravity, 3), (ModeId::Ofrenda, SettingId::Sdf, 41)];
    for (mode, id, v) in cases {
        let mut settings = Settings::defaults();
        settings.set(SettingId::ControlStyle, 1);
        settings.set(id, v);
        let mut s = Session::with_engine(Start { mode, variant: 0, seed: 3, settings, countdown: true }, ENGINE);
        s.advance(2 * SECOND);
        s.release_all(2 * SECOND);
        let mut s = Session::decode(&s.encode()).expect("it resumes");
        let before = s.stats().pieces;
        s.press(s.now() + 10 * MS, Action::SoftDrop);
        let locked = s.stats().pieces - before;
        assert!((100..1_000).contains(&locked), "{mode:?}: {locked}");
        s.release(s.now() + 10 * MS, Action::SoftDrop);
        let stopped = s.stats().pieces;
        s.advance(s.now() + 100 * MS);
        assert_eq!((s.stats().pieces, s.status()), (stopped, Status::Playing), "{mode:?}");
    }
}
