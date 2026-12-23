//! What each zone of the play screen shows (DESIGN.md 8.4, 8.5): a pass builds the target of every zone from the
//! session's `View`, and draws each zone from its target or from what it last showed, as the pacer says.
//!
//! A shot holds exactly what its zone's pixels depend on (the time to the second, a statistic as its digits), so
//! "differs" means "the pixels would change".

use game_core::{Piece, Rules, Spin, PREVIEW_MAX};
use game_play::finesse::{Drill, Finesse, Keys};
use game_play::i18n::Lang;
use game_play::session::View;
use game_play::settings::{Bindings, FinesseShown, Looks};

use crate::abi::{flags, role, Host};
use crate::render::board::{self, Block, BoardLooks, BoardShot, EndWord, Paint, ABOVE, GHOST};
use crate::render::digits::{self, Num};
use crate::render::layout::Layout;
use crate::render::ornaments;
use crate::render::pacer::{pulse_marks, Pacer, Zone, ZONES};
use crate::text::{text, Str};

/// How long the clear words stay, from the clear.
pub const NOTICE_US: u64 = 1_500_000;

/// The words a clear earned, as the Notice zone shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct NoticeShot {
    pub lines: u8,
    /// 0 none, 1 mini, 2 full.
    pub spin: u8,
    pub combo: u16,
    pub streak: u16,
    pub clean: bool,
    /// Counts notices, so the same words again are drawn again.
    pub serial: u32,
    pub shown: bool,
    /// The coach's key line and result line in the clear words' place (Escuela: no lines clear there).
    pub coach: Option<CoachShot>,
}

/// What the coach's lines show (DESIGN.md 7.13): the fewest keys of the drill in play, how the last drill went and
/// its place's keys, named for the device the player last used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoachShot {
    pub now: Option<Keys>,
    pub last: Option<(Drill, Keys)>,
    pub pad: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct NextShot {
    pub pieces: [Option<Piece>; PREVIEW_MAX],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct HoldShot {
    pub enabled: bool,
    pub piece: Option<Piece>,
    pub available: bool,
}

/// A statistic the column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    TimeLeft,
    Rubble,
    Grade,
    Points,
    Falls,
    Time,
    Lines,
    Level,
    Score,
    Pps,
    Kpp,
    Apm,
    /// The coach's drill in play, of the program's.
    Drill,
    /// The coach's drills done with the fewest keys.
    Fewest,
    /// Finesse in every mode (DESIGN.md 7.14): the clean percent, and the faults after it, as Looks > Finesse says.
    Finesse,
    /// Finesse's faults alone.
    Faults,
}

impl Stat {
    pub fn label(self) -> Str {
        match self {
            Stat::TimeLeft => Str::StatLeft,
            Stat::Rubble => Str::StatRubble,
            Stat::Grade => Str::StatGrade,
            Stat::Points => Str::StatPoints,
            Stat::Falls => Str::StatFalls,
            Stat::Time => Str::StatTime,
            Stat::Lines => Str::StatLines,
            Stat::Level => Str::StatLevel,
            Stat::Score => Str::StatScore,
            Stat::Pps => Str::StatPps,
            Stat::Kpp => Str::StatKpp,
            Stat::Apm => Str::StatApm,
            Stat::Drill => Str::StatDrill,
            Stat::Fewest => Str::StatFewest,
            Stat::Finesse => Str::StatFinesse,
            Stat::Faults => Str::StatFaults,
        }
    }
}

pub const STATS_MAX: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatsShot {
    pub items: [(Stat, Num); STATS_MAX],
    pub n: u8,
}

impl Default for StatsShot {
    fn default() -> StatsShot {
        StatsShot { items: [(Stat::Time, Num::default()); STATS_MAX], n: 0 }
    }
}

impl StatsShot {
    pub fn push(&mut self, s: Stat, v: Num, max: usize) {
        if (self.n as usize) < STATS_MAX.min(max) {
            self.items[self.n as usize] = (s, v);
            self.n += 1;
        }
    }

    pub fn get(&self, s: Stat) -> Option<&Num> {
        self.items[..self.n as usize].iter().find(|(k, _)| *k == s).map(|(_, v)| v)
    }
}

/// Every zone's content.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Shots {
    pub board: BoardShot,
    pub notice: NoticeShot,
    pub next: NextShot,
    pub hold: HoldShot,
    pub stats: StatsShot,
}

impl Shots {
    /// Which zones' content differs from `o`'s, in the pacer's order.
    pub fn differs(&self, o: &Shots) -> [bool; ZONES] {
        [
            self.board != o.board,
            self.notice != o.notice,
            self.next != o.next,
            self.hold != o.hold,
            self.stats != o.stats,
        ]
    }

    /// Takes zone `z` from `o`.
    pub fn take(&mut self, z: Zone, o: &Shots) {
        match z {
            Zone::Board => self.board = o.board.clone(),
            Zone::Notice => self.notice = o.notice,
            Zone::Next => self.next = o.next,
            Zone::Hold => self.hold = o.hold,
            Zone::Stats => self.stats = o.stats,
        }
    }
}

/// The targets of a pass, from the session's view. `max_stats` is how many statistics the column holds; `end` is
/// the banner's word once the run has ended; `pad`, that the player last pressed a controller's button (the coach
/// names its keys).
pub fn target(view: &View, looks: &Looks, max_stats: usize, end: Option<EndWord>, pad: bool) -> Shots {
    let rows = view.visible_rows.clamp(1, 24);
    let mut board = BoardShot { rows, ..BoardShot::default() };
    for (y, row) in board.cells.iter_mut().enumerate().take(rows as usize) {
        for (x, v) in row.iter_mut().enumerate() {
            *v = view.board.get(x as i8, y as i8).raw();
        }
    }
    // (the rows over the well: what rubble pushed there, then the piece and its ghost as below)
    for (k, row) in board.above.iter_mut().enumerate() {
        for (x, v) in row.iter_mut().enumerate() {
            *v = view.board.get(x as i8, rows as i8 + k as i8).raw();
        }
    }
    let mut put = |cells: [(i8, i8); 4], v: u8, only_empty: bool| {
        for (x, y) in cells {
            if !(0..10).contains(&x) || y < 0 {
                continue;
            }
            let c = if y < rows as i8 {
                &mut board.cells[y as usize][x as usize]
            } else if ((y - rows as i8) as usize) < ABOVE {
                &mut board.above[(y - rows as i8) as usize][x as usize]
            } else {
                continue;
            };
            if !only_empty || *c == 0 {
                *c = v;
            }
        }
    };
    if let (Some(g), Some(_)) = (view.ghost, looks.ghost) {
        put(g.cells(), GHOST, true);
    }
    if let Some(a) = view.active {
        put(a.cells(), a.piece.index() as u8 + 1, false);
    }
    board.clearing = (view.clearing & ((1u64 << rows) - 1)) as u32;
    board.end = end;
    // (the coach's place for the piece: its outline, while the run is on)
    board.target = view.coach.and_then(|c| c.target).filter(|_| end.is_none()).map(|(cells, _)| cells);

    let notice = match view.notice {
        Some(n) if looks.show.notice && view.now < n.at.saturating_add(NOTICE_US) => NoticeShot {
            lines: n.lines,
            spin: match n.spin {
                Spin::None => 0,
                Spin::Mini => 1,
                Spin::Full => 2,
            },
            combo: n.combo,
            streak: n.streak,
            clean: n.clean_board,
            serial: n.serial,
            shown: true,
            coach: None,
        },
        _ => NoticeShot::default(),
    };
    let notice = match view.coach {
        Some(c) => NoticeShot {
            shown: true,
            coach: Some(CoachShot { now: c.target.map(|t| t.1), last: c.last, pad }),
            ..NoticeShot::default()
        },
        None => notice,
    };

    let next = NextShot { pieces: view.next };
    let hold = HoldShot { enabled: view.hold_enabled, piece: view.hold, available: view.hold_available };

    let h = &view.hud;
    let mut stats = StatsShot::default();
    let max = max_stats;
    if let Some(left) = h.time_left {
        stats.push(Stat::TimeLeft, Num::clock_up(left), max);
    }
    if let Some(r) = h.rubble_left {
        stats.push(Stat::Rubble, Num::of_u64(r as u64), max);
    }
    if let Some(g) = h.grade {
        stats.push(Stat::Grade, Num::of_u64(g.0 as u64), max);
    }
    if let Some(p) = h.grade_points {
        stats.push(Stat::Points, Num::of_u64(p as u64), max);
    }
    if let Some(f) = h.falls {
        stats.push(Stat::Falls, Num::of_u64(f as u64), max);
    }
    if let (Some(d), Some(n)) = (h.drill, h.drills) {
        let mut v = Num::of_u64(d as u64);
        v.push(b'/');
        v.push_u64(n as u64, 1);
        stats.push(Stat::Drill, v, max);
    }
    if let Some(f) = h.fewest {
        stats.push(Stat::Fewest, Num::of_u64(f as u64), max);
    }
    let show = looks.show;
    if show.time {
        stats.push(Stat::Time, Num::clock(h.time), max);
    }
    // (the coach's drills clear no lines)
    if show.lines && h.drill.is_none() {
        let mut n = Num::of_u64(h.lines as u64);
        if let Some(goal) = h.lines_goal {
            n.push(b'/');
            n.push_u64(goal as u64, 1);
        }
        stats.push(Stat::Lines, n, max);
    }
    if show.level_score {
        if let Some(l) = h.level {
            stats.push(Stat::Level, Num::of_u64(l as u64), max);
        }
        if let Some(s) = h.score {
            stats.push(Stat::Score, Num::of_u64(s), max);
        }
    }
    if show.pps {
        stats.push(Stat::Pps, Num::hundredths(h.pps_x100), max);
    }
    if let Some((s, v)) = h.finesse.and_then(|f| finesse_stat(f, looks.finesse)) {
        stats.push(s, v, max);
    }
    if show.kpp {
        stats.push(Stat::Kpp, Num::hundredths(h.kpp_x100), max);
    }
    if show.attack {
        stats.push(Stat::Apm, Num::tenths(h.apm_x10), max);
    }
    Shots { board, notice, next, hold, stats }
}

/// The design pixels of digits the statistics column holds at every body size (nine glyphs: `layout`'s test).
const STAT_ROOM: i32 = 9 * 6 - 1;

/// Finesse as Looks > Finesse shows it (DESIGN.md 7.14): the clean percent ("-" before the first judged piece) and
/// the faults, "97% 3", or one of them; none with Off. Both too wide for the column: the percent alone.
pub fn finesse_stat(f: Finesse, shown: FinesseShown) -> Option<(Stat, Num)> {
    let mut percent = Num::default();
    match f.clean_percent() {
        Some(p) => {
            percent.push_u64(p as u64, 1);
            percent.push(b'%');
        }
        None => percent.push(b'-'),
    }
    let faults = Num::of_u64(f.faults as u64);
    match shown {
        FinesseShown::PercentAndFaults => {
            let mut both = percent;
            both.push(b' ');
            both.push_str(faults.as_bytes());
            // (a count too long for the buffer is too wide as well)
            let fits = digits::width(both.as_bytes()) <= STAT_ROOM;
            Some((Stat::Finesse, if fits { both } else { percent }))
        }
        FinesseShown::Percent => Some((Stat::Finesse, percent)),
        FinesseShown::Faults => Some((Stat::Faults, faults)),
        FinesseShown::Off => None,
    }
}

/// What every zone is drawn with besides its shot.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    pub layout: &'a Layout,
    pub paint: Paint,
    pub looks: BoardLooks,
    pub lang: Lang,
    /// The run's keys, for the coach's lines.
    pub bindings: &'a Bindings,
    /// The run's rules: Next and Hold show a piece as it enters.
    pub rules: &'a Rules,
}

impl Scene<'_> {
    /// Kit text flags in this scene's ink.
    fn tone(&self, f: i32) -> i32 {
        if self.paint.ink == 255 {
            f | flags::TONE_PAPER
        } else {
            f
        }
    }
}

/// The parts of the play screen that never change in a run: the body's paper, the header and the board's frame.
pub fn draw_static(host: &mut dyn Host, s: &Scene, title: &str) {
    let l = s.layout;
    let p = s.paint;
    if p.paper != 255 {
        host.fill_rect(0, 0, l.body.0, l.body.1, p.paper);
    }
    let hd = l.header;
    let m = l.body.0 - l.pause.right();
    let px = (hd.h / 2 / 12).max(2);
    let mark = 12 * px;
    ornaments::marigold(host, m.max(0), (hd.h - mark) / 2, px, p.ink);
    let tx = m.max(0) + mark + px * 3;
    // The mode's name in the pixel capitals of the numbers and clear words, centred on the marigold: the kit's
    // TITLE role is a blackletter in Grimoire's gothic theme, which reads badly in capitals; these read the same in
    // every theme and stay pure black and white. Capitals five sixths of the marigold's height, smaller when the
    // name would reach the pause mark.
    let room = (l.pause.x - px * 3 - tx).max(1);
    let tp = (mark * 5 / 6 / digits::HEIGHT).min(room / digits::words_width(title).max(1)).max(1);
    let ty = (hd.h - digits::HEIGHT * tp) / 2 - digits::MARK_ROOM * tp;
    digits::draw_words(host, title, tx, ty.max(0), tp, p.ink);
    // (a double rule under the header, as wide as the well)
    let t = (px / 2).clamp(1, 3);
    ornaments::rule(host, l.well.x, hd.bottom() - 6 * t, l.well.w, t, p.ink);
    // The pause mark: two bars in a square.
    let r = l.pause;
    host.outline_rect(r.x, r.y, r.w, r.h, 3, p.ink);
    let bw = r.w / 6;
    host.fill_rect(r.x + r.w * 3 / 10, r.y + r.h / 4, bw, r.h / 2, p.ink);
    host.fill_rect(r.x + r.w * 7 / 10 - bw, r.y + r.h / 4, bw, r.h / 2, p.ink);
    board::frame(host, l.well, p);
}

/// One zone from a shot.
pub fn draw_zone(host: &mut dyn Host, z: Zone, shots: &Shots, s: &Scene) {
    let l = s.layout;
    let p = s.paint;
    match z {
        Zone::Board => {
            board::well(host, l, &shots.board, &s.looks, p);
            if let Some(word) = shots.board.end {
                let w = match word {
                    EndWord::Goal => Str::EndGoal,
                    EndWord::TimeUp => Str::EndTime,
                    EndWord::Over => Str::EndOver,
                };
                // (centred on the well both ways, shrunk to fit a narrow well)
                let r = board::curtain_word(l);
                host.kit_text(r.x, r.y, r.w, r.h, text(s.lang, w), role::TITLE, s.tone(flags::CENTER | flags::FIT));
            }
        }
        Zone::Notice => {
            let n = &shots.notice;
            if !n.shown {
                return;
            }
            let (lines, top, even) = match &n.coach {
                Some(c) => {
                    // (the coach: "Keys" as a caption, as Next's, over the drill's keys at their own size; how the
                    // last drill went under them, its lines at one size)
                    let lines = crate::coach::notice_lines(s.lang, s.bindings, c.now.as_ref(), c.last.as_ref(), c.pad);
                    if c.now.is_some() {
                        let r = l.notice;
                        let t = text(s.lang, Str::CoachKeys);
                        host.kit_text(r.x, r.y, r.w, l.caption_line, t, role::CAPTION, s.tone(flags::LEFT));
                    }
                    let n = c.now.is_some() as usize;
                    (lines, l.notice.y + n as i32 * l.caption_line, n)
                }
                None => (notice_lines(s.lang, n), l.notice.y, usize::MAX),
            };
            // (in the app's own pixel capitals: they change during play, under fast refreshes, where kit text's
            // gray edges would stay as a smear)
            for (t, y, px) in notice_place(l, &lines, top, even) {
                digits::draw_words(host, &t, l.notice.x, y, px, p.ink);
            }
        }
        Zone::Next => {
            let r = l.next;
            let n = &shots.next;
            if n.pieces.iter().all(Option::is_none) {
                return;
            }
            host.kit_text(r.x, r.y, r.w, l.caption_line, text(s.lang, Str::Next), role::CAPTION, s.tone(flags::LEFT));
            let mut y = r.y + l.caption_line;
            for (i, pc) in n.pieces.iter().enumerate().take(l.next_shown as usize) {
                let Some(pc) = *pc else { continue };
                let cell = if i == 0 { l.small } else { l.tiny };
                board::piece(host, (pc, s.rules.entry_rot(pc)), r.x, y, cell, s.looks.skin, Block::Piece(pc as u8), p);
                y += 2 * cell + if i == 0 { l.small / 2 } else { l.tiny / 2 };
            }
        }
        Zone::Hold => {
            let r = l.hold;
            let h = &shots.hold;
            if !h.enabled {
                return;
            }
            host.kit_text(r.x, r.y, r.w, l.caption_line, text(s.lang, Str::Hold), role::CAPTION, s.tone(flags::LEFT));
            if let Some(pc) = h.piece {
                let kind = if h.available { Block::Piece(pc as u8) } else { Block::Spent };
                let entering = (pc, s.rules.entry_rot(pc));
                board::piece(host, entering, r.x, r.y + l.caption_line, l.hold_cell, s.looks.skin, kind, p);
            }
        }
        Zone::Stats => {
            let r = l.stats;
            let step = l.stat_step(shots.stats.n as usize);
            for (i, (k, v)) in shots.stats.items[..shots.stats.n as usize].iter().enumerate() {
                let y = r.y + i as i32 * step;
                host.kit_text(r.x, y, r.w, l.caption_line, text(s.lang, k.label()), role::CAPTION, s.tone(flags::LEFT));
                digits::draw(host, v.as_bytes(), r.x, y + l.caption_line, l.dpx, p.ink);
            }
        }
    }
}

/// The pulse marks as the pacer holds them.
pub fn draw_pulse(host: &mut dyn Host, l: &Layout, pacer: &Pacer, pace: u32, p: Paint) {
    for i in 0..pulse_marks(pace) {
        if pacer.mark(i) {
            let r = l.pulse_mark(i);
            host.fill_rect(r.x, r.y, r.w, r.h, p.ink);
        }
    }
}

/// The notice's lines, in order: the clear ("Twist double"), the streak ("Streak x3"), the combo ("Combo 4"), the
/// clean board.
pub fn notice_lines(lang: Lang, n: &NoticeShot) -> Vec<String> {
    let mut v = Vec::with_capacity(4);
    let main = clear_words(lang, n.lines, n.spin);
    if !main.is_empty() {
        v.push(main);
    }
    if n.streak >= 2 {
        v.push(with_number(text(lang, Str::Streak), n.streak as u64));
    }
    if n.combo >= 1 {
        v.push(with_number(text(lang, Str::Combo), n.combo as u64));
    }
    if n.clean {
        v.push(text(lang, Str::CleanBoard).to_string());
    }
    v
}

/// The smallest design pixel a notice line is drawn at before it is broken at a space.
const NOTICE_MIN_PX: i32 = 3;

/// The notice's lines as drawn: (text, top, design pixel size), for the lines that fit the zone. A line is drawn
/// at the digits' size, smaller when it is too wide for the column, and broken between its words when it would be
/// smaller than `NOTICE_MIN_PX`; a line that does not fit under the others is left out. The first line's top is
/// `top`; the lines from `even` on are all at the size of the smallest of them.
pub fn notice_place(l: &Layout, lines: &[String], top: i32, even: usize) -> Vec<(String, i32, i32)> {
    let fit = |t: &str| l.dpx.min(l.notice.w / digits::words_width(t).max(1)).max(1);
    let mut rows: Vec<(String, i32)> = Vec::with_capacity(lines.len() + 2);
    // (the row where the even lines start: a line broken between its words makes more rows)
    let mut from = usize::MAX;
    for (i, t) in lines.iter().enumerate() {
        if i == even {
            from = rows.len();
        }
        let px = fit(t);
        if px >= NOTICE_MIN_PX || !t.contains(' ') {
            rows.push((t.clone(), px));
            continue;
        }
        // (as many words a row as fit at the smallest size; a row then takes the largest size it fits)
        let mut row = String::new();
        for word in t.split(' ') {
            let longer = if row.is_empty() { word.to_string() } else { format!("{row} {word}") };
            if !row.is_empty() && digits::words_width(&longer) * NOTICE_MIN_PX > l.notice.w {
                let px = fit(&row);
                rows.push((core::mem::replace(&mut row, word.to_string()), px));
            } else {
                row = longer;
            }
        }
        let px = fit(&row);
        rows.push((row, px));
    }
    if let Some(tail) = rows.get_mut(from..) {
        let least = tail.iter().map(|r| r.1).min().unwrap_or(1);
        tail.iter_mut().for_each(|r| r.1 = least);
    }
    let mut y = top;
    let mut out = Vec::with_capacity(rows.len());
    for (t, px) in rows {
        let h = (digits::MARK_ROOM + digits::HEIGHT) * px;
        if y + h > l.notice.bottom() {
            break;
        }
        out.push((t, y, px));
        y += h + l.dpx;
    }
    out
}

/// The words of a clear: "Quad", "Twist double", "Mini twist".
pub fn clear_words(lang: Lang, lines: u8, spin: u8) -> String {
    let count = match lines {
        1 => Some(Str::Single),
        2 => Some(Str::Double),
        3 => Some(Str::Triple),
        4 => Some(Str::Quad),
        _ => None,
    };
    let twist = match spin {
        2 => Some(Str::Twist),
        1 => Some(Str::MiniTwist),
        _ => None,
    };
    match (twist, count) {
        // ("Twist double"; Spanish "Giro doble")
        (Some(t), Some(c)) => format!("{} {}", text(lang, t), text(lang, c).to_lowercase()),
        (Some(t), None) => text(lang, t).to_string(),
        (None, Some(c)) => text(lang, c).to_string(),
        (None, None) => String::new(),
    }
}

fn with_number(prefix: &str, n: u64) -> String {
    let mut s = String::with_capacity(prefix.len() + 6);
    s.push_str(prefix);
    s.push_str(Num::of_u64(n).as_str());
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_words_read_well() {
        assert_eq!(clear_words(Lang::En, 4, 0), "Quad");
        assert_eq!(clear_words(Lang::En, 2, 2), "Twist double");
        assert_eq!(clear_words(Lang::En, 1, 1), "Mini twist single");
        assert_eq!(clear_words(Lang::En, 0, 2), "Twist");
        assert_eq!(clear_words(Lang::Es, 2, 2), "Giro doble");
        assert_eq!(clear_words(Lang::Es, 4, 0), "Cuádruple");
        assert_eq!(clear_words(Lang::En, 0, 0), "");
        assert_eq!(with_number("Streak x", 3), "Streak x3");
    }

    #[test]
    fn finesse_shows_as_its_setting_says() {
        use std::string::String;
        let f = |judged, faults| Finesse { judged, faults };
        let shown = |f, s| {
            finesse_stat(f, s).map(|(k, v): (Stat, Num)| (k, String::from_utf8_lossy(v.as_bytes()).into_owned()))
        };
        let s = |k: Stat, v: &str| Some((k, String::from(v)));
        assert_eq!(shown(f(0, 0), FinesseShown::PercentAndFaults), s(Stat::Finesse, "- 0"), "a dash before the first");
        assert_eq!(shown(f(200, 3), FinesseShown::PercentAndFaults), s(Stat::Finesse, "98% 3"));
        assert_eq!(shown(f(200, 3), FinesseShown::Percent), s(Stat::Finesse, "98%"));
        assert_eq!(shown(f(200, 3), FinesseShown::Faults), s(Stat::Faults, "3"));
        assert_eq!(shown(f(200, 3), FinesseShown::Off), None);
        assert_eq!(shown(f(7, 0), FinesseShown::Percent), s(Stat::Finesse, "100%"));
        // The widest the column always holds (nine glyphs), and past it the percent alone.
        assert_eq!(shown(f(200_000, 99_999), FinesseShown::PercentAndFaults), s(Stat::Finesse, "50% 99999"));
        assert_eq!(shown(f(200_000, 100_000), FinesseShown::PercentAndFaults), s(Stat::Finesse, "50%"));
        assert_eq!(shown(f(u32::MAX, u32::MAX), FinesseShown::PercentAndFaults), s(Stat::Finesse, "0%"));
    }

    #[test]
    fn finesse_is_the_statistic_after_pieces_a_second_but_in_the_coach() {
        use game_play::modes::ModeId;
        use game_play::session::{Session, Start};
        use game_play::settings::{SettingId, Settings};
        let session = |mode, shown: u32| {
            let mut settings = Settings::defaults();
            settings.set(SettingId::Finesse, shown);
            Session::new(Start { mode, variant: 0, seed: 1, settings, countdown: true })
        };
        let s = session(ModeId::Vela, 0);
        let t = target(&s.view(), &s.start().settings.looks(), STATS_MAX, None, false);
        let kinds: Vec<Stat> = t.stats.items[..t.stats.n as usize].iter().map(|(k, _)| *k).collect();
        // (Vela's six with the default looks, then finesse: what the column keeps room for, layout::STATS_SHOWN)
        assert_eq!(
            kinds,
            [Stat::TimeLeft, Stat::Time, Stat::Lines, Stat::Level, Stat::Score, Stat::Pps, Stat::Finesse]
        );
        assert_eq!(kinds.len(), crate::render::layout::STATS_SHOWN as usize);
        assert_eq!(t.stats.get(Stat::Finesse).map(|v| v.as_bytes()), Some(&b"- 0"[..]));
        for (shown, want) in [(1, Some(Stat::Finesse)), (2, Some(Stat::Faults)), (3, None)] {
            let s = session(ModeId::Carrera, shown);
            let t = target(&s.view(), &s.start().settings.looks(), STATS_MAX, None, false);
            let last = t.stats.items[..t.stats.n as usize].last().map(|(k, _)| *k);
            assert_eq!(last.filter(|k| matches!(k, Stat::Finesse | Stat::Faults)), want, "Finesse {shown}");
        }
        let s = session(ModeId::Escuela, 0);
        let t = target(&s.view(), &s.start().settings.looks(), STATS_MAX, None, false);
        assert!(t.stats.get(Stat::Finesse).is_none() && t.stats.get(Stat::Faults).is_none());
    }
}
