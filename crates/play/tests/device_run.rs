//! The owner's run on the Supernote Manta (2026-12-14, Muertris 0.2.0): "pieces seem to slide out of control even
//! with different handling settings". Its replay (`data/manta-2026-12-14.replay`, taken from the device's save) is
//! every key as the game heard it.
//!
//! What it shows: the keys arrived as pressed (each press has its release, no repeats, times on the keyboard's
//! 11.25 ms radio interval), and the run was played at DAS 50 ms (the lowest the setting goes) with ARR instant.
//! An ordinary tap lasts longer than 50 ms (this player's turns and drops: 59 to 101 ms), so a tap of Left or
//! Right charged DAS and ARR instant sent the piece to the wall; the first presses of the run were held 166 to
//! 427 ms, about the time the panel takes to show a piece's first step, so at any DAS under that they crossed the
//! board too. The tests replay the same presses at the old handling and at the defaults of 0.2.1, 0.3.4 and 0.3.7:
//! the older ones on engine 4, the last to time DAS to the microsecond, and 0.3.7's on engine 5, which counts frames.

use game_core::{Micros, MS};
use game_handling::Action;
use game_play::replay::{InputEvent, Replay};
use game_play::session::{Session, Start};
use game_play::settings::{SettingId, Settings};

const RUN: &[u8] = include_bytes!("data/manta-2026-12-14.replay");

/// The last engine that timed DAS and ARR to the microsecond: the engine of the tests of 0.3.6 and before.
const EXACT: u16 = 4;

fn run() -> Replay {
    Replay::decode(RUN).expect("the device's replay decodes")
}

/// One press of Left or Right: how long it was held, the columns the piece went, and whether it ended at the wall.
#[derive(Debug)]
struct Move {
    held: Micros,
    cols: i8,
    wall: bool,
}

/// The run's presses played on a session of `engine` with `settings` (the run's seed, mode and variant), each Left
/// and Right measured from its press to its release.
fn moves(r: &Replay, settings: Settings, engine: u16) -> Vec<Move> {
    let h = &r.header;
    let start = Start { mode: h.mode, variant: h.variant, seed: h.seed, settings, countdown: h.countdown };
    let mut s = Session::with_engine(start, engine);
    let place = |s: &Session| s.view().active.map(|a| (a.x, a.cells()));
    let mut down: [Option<(Micros, i8)>; 2] = [None, None];
    let mut out = Vec::new();
    for &InputEvent { t, action, down: d } in &r.events {
        s.advance(t);
        let side = match action {
            Action::Left => Some(0),
            Action::Right => Some(1),
            _ => None,
        };
        if d {
            if let (Some(k), Some((x, _))) = (side, place(&s)) {
                down[k] = Some((t, x));
            }
            s.press(t, action);
        } else {
            if let (Some(k), Some((x, cells))) = (side, place(&s)) {
                if let Some((t0, x0)) = down[k].take() {
                    let wall = cells.iter().any(|c| c.0 == if k == 0 { 0 } else { 9 });
                    out.push(Move { held: t - t0, cols: (x - x0).abs(), wall });
                }
            }
            s.release(t, action);
        }
    }
    out
}

#[test]
fn the_device_run_plays_back_as_it_was_played() {
    let r = run();
    // (it was written by 0.2.0, which left the handling values at its own defaults out: ARR instant among them)
    assert_eq!(r.header.settings.get(SettingId::Das), 50);
    assert_eq!(r.header.settings.get(SettingId::Arr), 0);
    assert!(r.verify(), "the replay of 0.2.0 still plays to its digest");
    // Every press has its release, and no key went down twice without one: no repeats reached the game.
    let mut held = [false; Action::COUNT];
    for e in &r.events {
        assert_ne!(held[e.action.index()], e.down, "{e:?}: a press of a held key, or a release of one not held");
        held[e.action.index()] = e.down;
    }
}

#[test]
fn at_das_50_and_arr_instant_a_tap_crosses_the_board() {
    let r = run();
    let m = moves(&r, r.header.settings.clone(), EXACT);
    let walls: Vec<&Move> = m.iter().filter(|m| m.wall && m.cols > 1).collect();
    let taps_to_wall = walls.iter().filter(|m| m.held < 100 * MS).count();
    assert_eq!(m.len(), 54);
    assert_eq!(walls.len(), 27, "{walls:#?}");
    assert_eq!(taps_to_wall, 10, "taps of 53 to 91 ms that went to the wall");
    // (the second press of the run: Right, held 372 ms, went from the left wall to the right one)
    assert_eq!((m[1].held / MS, m[1].cols, m[1].wall), (372, 8, true));
    // (and a tap of 55 ms right after it crossed back)
    assert_eq!((m[2].held / MS, m[2].cols, m[2].wall), (55, 8, true));
}

#[test]
fn at_0_2_1_s_defaults_a_tap_is_one_column_and_a_press_held_until_seen_goes_a_column_or_two() {
    // (DAS 300 and ARR 100, the defaults from 0.2.1 to 0.3.2)
    let r = run();
    let mut settings = r.header.settings.clone();
    settings.reset_page(game_play::settings::Page::Handling);
    settings.set(SettingId::Das, 300);
    settings.set(SettingId::Arr, 100);
    let m = moves(&r, settings, EXACT);
    for mv in &m {
        if mv.held < 300 * MS {
            assert!(mv.cols <= 1, "{mv:?}: held under DAS, at most one column");
        } else {
            assert!(mv.cols <= 3, "{mv:?}: held past DAS, a column or two more, not across the board");
        }
    }
    assert!(m.iter().filter(|mv| mv.cols > 1).count() <= 6, "{m:#?}");
}

#[test]
fn at_the_defaults_of_0_3_4_a_tap_under_das_is_one_column() {
    // DAS 70 and ARR instant (the owner's ruling of 2026-12-16, after 0.3.3's 100 and 10). A press shorter than DAS
    // is one column at most. On e-ink that is a trade-off: this run's taps lasted 59 to 101 ms, and one held past
    // 70 ms goes on to the wall, as do the first presses held until the panel showed the first step (166 to
    // 427 ms). On e-ink, a DAS of 100 or more keeps such taps to one column.
    let r = run();
    let mut settings = r.header.settings.clone();
    settings.reset_page(game_play::settings::Page::Handling);
    settings.set(SettingId::Das, 70);
    let m = moves(&r, settings, EXACT);
    for mv in &m {
        if mv.held < 70 * MS {
            assert!(mv.cols <= 1, "{mv:?}: held under DAS, at most one column");
        }
    }
    let taps = m.iter().filter(|mv| mv.held < 110 * MS).count();
    let slid = m.iter().filter(|mv| mv.held < 110 * MS && mv.cols > 1).count();
    assert!(slid > 0, "the trade-off: a tap past DAS slides ({slid} of {taps})");
}

#[test]
fn at_the_defaults_of_0_3_7_counted_in_frames_a_tap_under_das_is_one_column_whenever_it_began() {
    // DAS 100 (six frames) and ARR instant on engine 5 (the owner's ruling of 2026-12-17). Counted in frames, a
    // press shorter than 100 ms never charges, whatever part of a frame it began in: every tap of this run (59 to
    // 101 ms) is one column but one of 100 ms or more, and the presses held until the panel showed the first step
    // (166 to 427 ms) still cross the board.
    let r = run();
    let mut settings = r.header.settings.clone();
    settings.reset_page(game_play::settings::Page::Handling);
    assert_eq!((settings.get(SettingId::Das), settings.get(SettingId::Arr)), (100, 0));
    let m = moves(&r, settings, game_core::ENGINE_VERSION);
    for mv in &m {
        if mv.held < 100 * MS {
            assert!(mv.cols <= 1, "{mv:?}: held under DAS, at most one column");
        }
        if mv.held >= 117 * MS && mv.cols > 0 {
            assert!(mv.wall, "{mv:?}: held a frame past DAS, at the wall");
        }
    }
    let slid: Vec<&Move> = m.iter().filter(|mv| mv.held < 150 * MS && mv.cols > 1).collect();
    assert!(slid.iter().all(|mv| mv.held >= 100 * MS), "{slid:#?}");
    // (and fewer taps slide than at 0.3.4's 70 ms)
    let mut at_70 = r.header.settings.clone();
    at_70.reset_page(game_play::settings::Page::Handling);
    at_70.set(SettingId::Das, 70);
    let then = moves(&r, at_70, EXACT).iter().filter(|mv| mv.held < 150 * MS && mv.cols > 1).count();
    assert!(slid.len() < then, "{} taps slide now, {then} at 70 ms", slid.len());
}
