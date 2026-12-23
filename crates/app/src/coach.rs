//! The finesse coach's words (DESIGN.md 7.13): its keys named as the player bound them, the play screen's key line
//! and result line, the intro page's program and the results' most missed places.

use game_play::finesse::{self, Book, Drill, Keys, Move, Program, ProgramKind, Step, SPOTS};
use game_play::i18n::Lang;
use game_play::settings::{Bindings, PlayAction};

use crate::keys;
use crate::text::{text, Str};

/// The action a key of the coach's is.
const fn action(step: Step) -> PlayAction {
    match step {
        Step::Move(Move::Cw) => PlayAction::RotateCw,
        Step::Move(Move::Ccw) => PlayAction::RotateCcw,
        Step::Move(Move::Half) => PlayAction::Rotate180,
        Step::Move(Move::Left | Move::LeftWall) => PlayAction::Left,
        Step::Move(Move::Right | Move::RightWall) => PlayAction::Right,
        Step::Drop => PlayAction::HardDrop,
        Step::Lock => PlayAction::SoftDrop,
    }
}

/// The key bound to `a` on the device the player last used (`pad`: a controller's two slots, else the keyboard's
/// two), or on the other when that has none; as Settings > Controls names it, or with `arrows` the arrow keys and
/// the D-pad as arrows (the play screen's pixel words have them).
pub fn key_name(b: &Bindings, a: PlayAction, pad: bool, arrows: bool) -> String {
    let slots = b.slots[a as usize];
    let order = if pad { [2, 3, 0, 1] } else { [0, 1, 2, 3] };
    let code = order.iter().map(|&i| slots[i]).find(|&c| c != 0).unwrap_or(0);
    if arrows {
        let arrow = match code {
            keys::LEFT | keys::PAD_LEFT => Some('\u{2190}'),
            keys::RIGHT | keys::PAD_RIGHT => Some('\u{2192}'),
            keys::UP | keys::PAD_UP => Some('\u{2191}'),
            keys::DOWN | keys::PAD_DOWN => Some('\u{2193}'),
            _ => None,
        };
        if let Some(c) = arrow {
            return c.to_string();
        }
    }
    keys::chip(code)
}

/// A place's fewest keys as the player presses them: "|← X SPACE". A direction held to the wall has `|` on the
/// wall's side; a turn that may be held while the piece enters is in brackets.
pub fn key_line(b: &Bindings, k: &Keys, pad: bool, arrows: bool) -> String {
    let mut parts = Vec::with_capacity(k.steps().len());
    for (i, &s) in k.steps().iter().enumerate() {
        let name = key_name(b, action(s), pad, arrows);
        let held_turn = i == 0 && k.held_turn && matches!(s, Step::Move(m) if m.is_turn());
        parts.push(match s {
            _ if held_turn => format!("[{name}]"),
            Step::Move(Move::LeftWall) => format!("|{name}"),
            Step::Move(Move::RightWall) => format!("{name}|"),
            _ => name,
        });
    }
    parts.join(" ")
}

/// The play screen's coach lines (the Notice zone, in pixel capitals, under the caption "Keys" while a drill is in
/// play): the keys of the drill in play, then how the last drill went and, when it was not the fewest, its place's
/// keys, as many as the line over them says.
pub fn notice_lines(
    lang: Lang,
    b: &Bindings,
    now: Option<&Keys>,
    last: Option<&(Drill, Keys)>,
    pad: bool,
) -> Vec<String> {
    let mut v = Vec::with_capacity(3);
    if let Some(k) = now {
        v.push(key_line(b, k, pad, true));
    }
    if let Some((d, k)) = last {
        let keys = if d.right_spot { k.as_many(d.fewest) } else { Some(*k) }.filter(|_| !d.correct());
        v.push(result_line(lang, d) + if keys.is_some() { ":" } else { "" });
        v.extend(keys.map(|k| key_line(b, &k, pad, true)));
    }
    v
}

/// How a drill went: "Fewest keys", "4 keys, fewest 3", "Wrong spot".
pub fn result_line(lang: Lang, d: &Drill) -> String {
    if d.correct() {
        text(lang, Str::CoachRight).to_string()
    } else if !d.right_spot {
        text(lang, Str::CoachWrongSpot).to_string()
    } else {
        format!("{} {}, {} {}", d.keys, text(lang, Str::CoachKeysWord), text(lang, Str::CoachFewestWord), d.fewest)
    }
}

/// The intro page's line about the program a run would play now (what it says does not hang on the seed, which
/// only picks the places a review adds).
pub fn program_line(lang: Lang, book: &Book) -> String {
    let p = Program::next_for(book, 0);
    match p.kind {
        ProgramKind::Default { from } => {
            format!("{} {}/{}.", text(lang, Str::CoachInOrder), from as usize + 1, SPOTS)
        }
        ProgramKind::Weak => {
            let weak = book.weak().len().min(p.drills.len());
            format!("{} {}.", text(lang, Str::CoachWeak), weak)
        }
        ProgramKind::Review => text(lang, Str::CoachReview).to_string(),
    }
}

/// One of the results' most missed places: "T: X |Left Space (2)".
pub fn missed_line(b: &Bindings, spot: u8, misses: u16, k: &Keys, pad: bool) -> String {
    let piece = finesse::spot(spot).map_or('?', |(p, _)| b"IOTSZJL"[p.index()] as char);
    format!("{piece}: {} ({misses})", key_line(b, k, pad, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::Rules;
    use game_play::finesse::{solve, LockPresses};

    #[test]
    fn keys_are_named_as_the_player_bound_them() {
        let b = Bindings::defaults();
        let r = Rules::default();
        let sol = solve(&r);
        // The I against the left wall: left held, the drop.
        let k = sol.keys(0, &r);
        assert_eq!(key_line(&b, &k, false, true), "|\u{2190} Space");
        assert_eq!(key_line(&b, &k, false, false), "|Left Space");
        // On a controller: the D-pad's, and its drop.
        assert_eq!(key_line(&b, &k, true, false), "|D-Left D-Up");
        assert_eq!(key_line(&b, &k, true, true), "|\u{2190} \u{2191}");
        // A turn that may be held into the entry, in brackets; the Arcade style's drop key, then soft drop. (The T
        // pointing left where it turns: its T enters flat side up.)
        let a = Rules { arcade: true, initial_rotation: true, ..r }.settled();
        let t = (finesse::first_of(game_core::Piece::T) + 8 + 9 + 8 + 3) as u8;
        let k = solve(&a).keys(t, &a);
        assert_eq!(key_line(&b, &k, false, false), "[Up] Space Down");
        assert_eq!(key_line(&b, &k, false, true), "[\u{2191}] Space \u{2193}");
        // Rebound: what the player bound, right held to the wall.
        let mut mine = Bindings::defaults();
        mine.bind(PlayAction::Right, 0, 32);
        let k = sol.keys(6, &r);
        assert_eq!(key_line(&mine, &k, false, true), "D| Space");
    }

    #[test]
    fn a_drill_reads_as_it_went() {
        let d = Drill { spot: 1, keys: 4, fewest: 3, right_spot: true };
        assert_eq!(result_line(Lang::En, &d), "4 keys, fewest 3");
        assert_eq!(result_line(Lang::En, &Drill { right_spot: false, ..d }), "Wrong spot");
        assert_eq!(result_line(Lang::En, &Drill { keys: 3, ..d }), "Fewest keys");
        let b = Bindings::defaults();
        let r = Rules::default();
        let k = solve(&r).keys(1, &r);
        let lines = notice_lines(Lang::En, &b, Some(&k), Some(&(d, k)), false);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines, ["\u{2190} \u{2190} Space", "4 keys, fewest 3:", "\u{2190} \u{2190} Space"]);
        // The list has as many keys as the line says: the Arcade style's by the drop the player used.
        let a = Rules { arcade: true, ..r }.settled();
        let k = solve(&a).keys(0, &a);
        let of = |moves, hard, soft| {
            let d = Drill::judged(0, true, LockPresses { moves, hard, soft }, 1, true);
            notice_lines(Lang::En, &b, None, Some(&(d, k)), false)
        };
        assert_eq!(of(2, 1, 1), ["4 keys, fewest 3:", "|\u{2190} Space \u{2193}"]);
        for (moves, hard, soft) in [(2, 0, 1), (1, 0, 2), (2, 1, 0)] {
            assert_eq!(of(moves, hard, soft), ["3 keys, fewest 2:", "|\u{2190} \u{2193}"]);
        }
        assert_eq!(of(1, 0, 1), ["Fewest keys"]);
        // (soft drop twice on a piece a direction held from the last took there: no list is that short)
        assert_eq!(of(0, 0, 2), ["2 keys, fewest 1"]);
        let wrong = Drill { right_spot: false, ..d };
        assert_eq!(notice_lines(Lang::En, &b, None, Some(&(wrong, k)), false)[0], "Wrong spot:");
    }
}
