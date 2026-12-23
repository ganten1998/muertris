//! Records: one board per (mode, variant, rule set), five records each (DESIGN.md 7.8).

use core::cmp::Ordering;

use alloc::vec::Vec;

use game_core::{plays, ENGINE_VERSION, MS};

use crate::codec::{put_varint, Reader};
use crate::modes::{mode, Metric, ModeId};
use crate::session::Outcome;
use crate::stats::Stats;

/// Whose board a run counts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleSet {
    /// The Standard style, every rule setting and every option of the mode at its default.
    Standard,
    /// The Arcade style, those it leaves to the player at their defaults (DESIGN.md 6.3, 7.10).
    Arcade,
    /// Either style with one of them changed.
    Custom,
}

impl RuleSet {
    pub const ALL: [RuleSet; 3] = [RuleSet::Standard, RuleSet::Arcade, RuleSet::Custom];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardKey {
    pub mode: ModeId,
    pub variant: u8,
    pub rules: RuleSet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub time_ms: u32,
    pub score: u64,
    pub lines: u32,
    pub pieces: u32,
    pub pps_x100: u16,
    pub kpp_x100: u16,
    pub apm_x10: u16,
    /// 0: none.
    pub grade: u8,
    /// Epoch seconds, from grimoire.now().
    pub date: u32,
    pub engine: u16,
    /// Its id in the ReplayStore.
    pub replay: Option<u16>,
}

impl Record {
    /// Its replay to watch: None with none kept, or with one of an engine whose runs no longer play.
    pub fn watchable(&self) -> Option<u16> {
        self.replay.filter(|_| plays(self.engine))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Records {
    boards: Vec<(BoardKey, Vec<Record>)>,
}

impl Records {
    pub const PER_BOARD: usize = 5;

    /// Enters a finished, ranked run of this engine. Returns its rank (0 = best) when it made the board.
    pub fn insert(&mut self, outcome: &Outcome, stats: &Stats, date: u32, replay: Option<u16>) -> Option<usize> {
        self.insert_of(ENGINE_VERSION, outcome, stats, date, replay)
    }

    /// Enters a finished, ranked run of `engine` (a resumed run of engine 2 is still engine 2's, DESIGN.md 7.9).
    pub fn insert_of(
        &mut self,
        engine: u16,
        outcome: &Outcome,
        stats: &Stats,
        date: u32,
        replay: Option<u16>,
    ) -> Option<usize> {
        let metric = mode(outcome.mode).metric;
        if !outcome.ranked || metric == Metric::None {
            return None;
        }
        let small = |v: u32| v.min(u16::MAX as u32) as u16;
        let record = Record {
            time_ms: (outcome.time / MS).min(u32::MAX as u64) as u32,
            score: outcome.score,
            lines: outcome.lines,
            pieces: stats.pieces,
            pps_x100: small(stats.pps_x100()),
            kpp_x100: small(stats.kpp_x100()),
            apm_x10: small(stats.apm_x10()),
            grade: outcome.grade.map_or(0, |g| g.0),
            date,
            engine,
            replay,
        };
        let key = BoardKey { mode: outcome.mode, variant: outcome.variant, rules: outcome.rules };
        let at = match self.boards.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                // (the Arcade boards last, as the save's sections come)
                let first_arcade = self.boards.iter().take_while(|(k, _)| k.rules != RuleSet::Arcade).count();
                let at = if key.rules == RuleSet::Arcade { self.boards.len() } else { first_arcade };
                self.boards.insert(at, (key, Vec::new()));
                at
            }
        };
        let board = &mut self.boards[at].1;
        // Below every record at least as good; among equals, below every one dated no later.
        let rank = board.iter().take_while(|r| ahead(metric, r, &record)).count();
        if rank >= Self::PER_BOARD {
            return None;
        }
        board.insert(rank, record);
        board.truncate(Self::PER_BOARD);
        Some(rank)
    }

    /// Whether a run would make the board, and at which rank, without entering it.
    pub fn rank_of(&self, outcome: &Outcome, stats: &Stats, date: u32) -> Option<usize> {
        let mut copy = self.clone();
        copy.insert(outcome, stats, date, None)
    }

    /// Every board, in the order they were first entered, the Arcade style's after the rest.
    pub fn boards(&self) -> impl Iterator<Item = (BoardKey, &[Record])> {
        self.boards.iter().map(|(k, r)| (*k, r.as_slice()))
    }

    /// Every replay id a record holds.
    pub fn replay_ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.boards.iter().flat_map(|(_, r)| r.iter().filter_map(|r| r.replay))
    }

    /// Whether `id` is the replay of a board's best record.
    pub fn is_best_replay(&self, id: u16) -> bool {
        self.boards.iter().any(|(_, r)| r.first().and_then(|r| r.replay) == Some(id))
    }

    pub fn board(&self, key: BoardKey) -> &[Record] {
        self.boards.iter().find(|(k, _)| *k == key).map_or(&[], |(_, r)| r.as_slice())
    }

    pub fn best(&self, key: BoardKey) -> Option<&Record> {
        self.board(key).first()
    }

    pub fn remove_replay(&mut self, id: u16) {
        for (_, records) in &mut self.boards {
            for r in records.iter_mut().filter(|r| r.replay == Some(id)) {
                r.replay = None;
            }
        }
    }

    /// The save file's RECORDS section, or with `arcade` its RECORDS_ARCADE, the Arcade boards alone: per board (mode
    /// u8, variant u8, 0 for a custom board else 1, count u8), then per record a length u8 and its fields in Record's
    /// order as varints (the replay as 0 for none, else its id + 1).
    pub(crate) fn encode(&self, arcade: bool, out: &mut Vec<u8>) {
        for (k, records) in self.boards.iter().filter(|(k, _)| (k.rules == RuleSet::Arcade) == arcade) {
            out.extend_from_slice(&[k.mode as u8, k.variant, (k.rules != RuleSet::Custom) as u8, records.len() as u8]);
            for r in records {
                let mut f = Vec::new();
                for v in [
                    r.time_ms as u64,
                    r.score,
                    r.lines as u64,
                    r.pieces as u64,
                    r.pps_x100 as u64,
                    r.kpp_x100 as u64,
                    r.apm_x10 as u64,
                    r.grade as u64,
                    r.date as u64,
                    r.engine as u64,
                    r.replay.map_or(0, |id| id as u64 + 1),
                ] {
                    put_varint(&mut f, v);
                }
                out.push(f.len() as u8);
                out.extend_from_slice(&f);
            }
        }
    }

    /// Reads one of the two sections. A longer entry from a newer version is read for the fields known; a board of an
    /// unknown mode is skipped; None, and nothing read, when the bytes are damaged.
    pub(crate) fn decode(&mut self, arcade: bool, bytes: &[u8]) -> Option<()> {
        let mut r = Reader::new(bytes);
        let mut out = self.clone();
        while !r.is_empty() {
            let (m, variant, standard, count) = (r.u8()?, r.u8()?, r.flag()?, r.u8()?);
            let mut records = Vec::new();
            for _ in 0..count {
                let len = r.u8()? as usize;
                let mut f = Reader::new(r.take(len)?);
                let record = Record {
                    time_ms: f.varint32()?,
                    score: f.varint()?,
                    lines: f.varint32()?,
                    pieces: f.varint32()?,
                    pps_x100: f.varint16()?,
                    kpp_x100: f.varint16()?,
                    apm_x10: f.varint16()?,
                    grade: u8::try_from(f.varint()?).ok()?,
                    date: f.varint32()?,
                    engine: f.varint16()?,
                    replay: match f.varint()? {
                        0 => None,
                        v => Some(u16::try_from(v - 1).ok()?),
                    },
                };
                records.push(record);
            }
            let Some(m) = ModeId::from_index(m) else { continue };
            if (variant as usize) >= mode(m).variants.len() || mode(m).metric == Metric::None {
                continue;
            }
            records.truncate(Self::PER_BOARD);
            let rules = match (arcade, standard) {
                (false, true) => RuleSet::Standard,
                (false, false) => RuleSet::Custom,
                (true, true) => RuleSet::Arcade,
                (true, false) => continue,
            };
            let key = BoardKey { mode: m, variant, rules };
            if !out.boards.iter().any(|(k, _)| *k == key) {
                out.boards.push((key, records));
            }
        }
        *self = out;
        Some(())
    }
}

/// How two records compare by a metric (Less: `a` is better), the date aside.
fn compare(metric: Metric, a: &Record, b: &Record) -> Ordering {
    match metric {
        Metric::TimeLow => a.time_ms.cmp(&b.time_ms),
        Metric::ScoreHigh => b.score.cmp(&a.score),
        Metric::GradeHigh => b.grade.cmp(&a.grade).then(b.lines.cmp(&a.lines)).then(a.time_ms.cmp(&b.time_ms)),
        Metric::SurvivalHigh => b.time_ms.cmp(&a.time_ms),
        Metric::None => Ordering::Equal,
    }
}

/// Whether `old` stays above `new`: it is better, or equal and dated no later (the earlier date stays above).
fn ahead(metric: Metric, old: &Record, new: &Record) -> bool {
    match compare(metric, old, new) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => old.date <= new.date,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{End, Grade};
    use game_core::SECOND;

    fn run(m: ModeId, variant: u8, end: End, secs: u64, score: u64, lines: u32, grade: Option<u8>) -> Outcome {
        let metric = mode(m).metric;
        Outcome {
            mode: m,
            variant,
            end,
            time: secs * SECOND,
            score,
            lines,
            grade: grade.map(Grade),
            rules: RuleSet::Standard,
            ranked: end != End::Quit && metric != Metric::None && (metric != Metric::TimeLow || end == End::Goal),
        }
    }

    fn stats() -> Stats {
        Stats { time: 60 * SECOND, pieces: 100, presses: 250, attack: 30, ..Stats::default() }
    }

    fn key(m: ModeId, variant: u8) -> BoardKey {
        BoardKey { mode: m, variant, rules: RuleSet::Standard }
    }

    #[test]
    fn a_race_keeps_the_five_fastest() {
        let mut r = Records::default();
        for (i, secs) in [50u64, 40, 60, 45, 70, 30].into_iter().enumerate() {
            r.insert(&run(ModeId::Carrera, 1, End::Goal, secs, 0, 40, None), &stats(), i as u32, None);
        }
        let times: Vec<u32> = r.board(key(ModeId::Carrera, 1)).iter().map(|x| x.time_ms).collect();
        assert_eq!(times, [30_000, 40_000, 45_000, 50_000, 60_000]);
        // A slower run does not make it; a run on another variant is its own board.
        assert_eq!(r.insert(&run(ModeId::Carrera, 1, End::Goal, 99, 0, 40, None), &stats(), 9, None), None);
        assert_eq!(r.insert(&run(ModeId::Carrera, 0, End::Goal, 99, 0, 20, None), &stats(), 9, None), Some(0));
        assert_eq!(r.best(key(ModeId::Carrera, 1)).map(|x| x.time_ms), Some(30_000));
        let b = r.best(key(ModeId::Carrera, 1)).unwrap();
        assert_eq!((b.pieces, b.pps_x100, b.kpp_x100, b.apm_x10, b.engine), (100, 166, 250, 300, ENGINE_VERSION));
        // (a run resumed from 0.3.1 is engine 2's, and so is its record)
        let o = run(ModeId::Carrera, 1, End::Goal, 20, 0, 40, None);
        assert_eq!(r.insert_of(2, &o, &stats(), 10, None), Some(0));
        assert_eq!(r.best(key(ModeId::Carrera, 1)).map(|x| x.engine), Some(2));
    }

    #[test]
    fn ties_keep_the_earlier_date_above() {
        let mut r = Records::default();
        let o = run(ModeId::Vela, 1, End::TimeUp, 180, 5000, 30, None);
        assert_eq!(r.insert(&o, &stats(), 100, Some(1)), Some(0));
        assert_eq!(r.insert(&o, &stats(), 200, Some(2)), Some(1));
        // (an equal run dated earlier, as from a clock set back, goes above)
        assert_eq!(r.insert(&o, &stats(), 50, Some(3)), Some(0));
        let ids: Vec<Option<u16>> = r.board(key(ModeId::Vela, 1)).iter().map(|x| x.replay).collect();
        assert_eq!(ids, [Some(3), Some(1), Some(2)]);
    }

    #[test]
    fn scores_rank_high_first() {
        let mut r = Records::default();
        for (i, s) in [100u64, 900, 500].into_iter().enumerate() {
            r.insert(&run(ModeId::Vigilia, 0, End::ToppedOut, 60, s, 10, None), &stats(), i as u32, None);
        }
        let scores: Vec<u64> = r.board(key(ModeId::Vigilia, 0)).iter().map(|x| x.score).collect();
        assert_eq!(scores, [900, 500, 100]);
    }

    #[test]
    fn grades_then_lines_then_time() {
        let mut r = Records::default();
        let entries = [
            (Some(10), 150, 400u64),
            (Some(12), 120, 500),
            (Some(12), 140, 600),
            (Some(12), 140, 550),
            (Some(19), 200, 470),
        ];
        for (i, (g, lines, secs)) in entries.into_iter().enumerate() {
            r.insert(&run(ModeId::Catrina, 0, End::ToppedOut, secs, 0, lines, g), &stats(), i as u32, None);
        }
        let got: Vec<(u8, u32, u32)> =
            r.board(key(ModeId::Catrina, 0)).iter().map(|x| (x.grade, x.lines, x.time_ms / 1000)).collect();
        assert_eq!(got, [(19, 200, 470), (12, 140, 550), (12, 140, 600), (12, 120, 500), (10, 150, 400)]);
    }

    #[test]
    fn survival_ranks_the_longest_first() {
        let mut r = Records::default();
        for (i, secs) in [30u64, 90, 60].into_iter().enumerate() {
            r.insert(&run(ModeId::Tierra, 1, End::ToppedOut, secs, 0, 5, None), &stats(), i as u32, None);
        }
        let t: Vec<u32> = r.board(key(ModeId::Tierra, 1)).iter().map(|x| x.time_ms).collect();
        assert_eq!(t, [90_000, 60_000, 30_000]);
    }

    #[test]
    fn unranked_runs_enter_nothing() {
        let mut r = Records::default();
        assert_eq!(r.insert(&run(ModeId::Carrera, 1, End::Quit, 10, 0, 3, None), &stats(), 0, None), None);
        assert_eq!(r.insert(&run(ModeId::Carrera, 1, End::ToppedOut, 10, 0, 3, None), &stats(), 0, None), None);
        assert_eq!(r.insert(&run(ModeId::Ofrenda, 0, End::Quit, 10, 0, 3, None), &stats(), 0, None), None);
        let mut practice = run(ModeId::Taller, 0, End::Goal, 10, 0, 3, None);
        practice.ranked = true;
        assert_eq!(r.insert(&practice, &stats(), 0, None), None);
        assert_eq!(r, Records::default());
    }

    #[test]
    fn the_three_rule_sets_boards_are_apart() {
        let mut r = Records::default();
        for (rules, secs) in [(RuleSet::Arcade, 30), (RuleSet::Custom, 20), (RuleSet::Standard, 50)] {
            let run = run(ModeId::Carrera, 1, End::Goal, secs, 0, 40, None);
            r.insert(&Outcome { rules, ..run }, &stats(), 0, Some(secs as u16));
            let k = BoardKey { rules, ..key(ModeId::Carrera, 1) };
            assert_eq!(r.best(k).map(|x| x.time_ms), Some(secs as u32 * 1_000));
            assert!(r.is_best_replay(secs as u16), "pinned on each");
        }
        let order: Vec<RuleSet> = r.boards().map(|(k, _)| k.rules).collect();
        assert_eq!(order, [RuleSet::Custom, RuleSet::Standard, RuleSet::Arcade]);
        assert_eq!(r.rank_of(&run(ModeId::Carrera, 1, End::Goal, 40, 0, 40, None), &stats(), 1), Some(0));
        assert_eq!(r.board(key(ModeId::Carrera, 1)).len(), 1, "rank_of enters nothing");
    }

    #[test]
    fn replays_are_dropped_from_records_and_bests_found() {
        let mut r = Records::default();
        r.insert(&run(ModeId::Carrera, 1, End::Goal, 50, 0, 40, None), &stats(), 0, Some(7));
        r.insert(&run(ModeId::Carrera, 1, End::Goal, 60, 0, 40, None), &stats(), 1, Some(8));
        assert!(r.is_best_replay(7) && !r.is_best_replay(8));
        let mut ids: Vec<u16> = r.replay_ids().collect();
        ids.sort_unstable();
        assert_eq!(ids, [7, 8]);
        r.remove_replay(7);
        assert_eq!(r.best(key(ModeId::Carrera, 1)).unwrap().replay, None);
        assert!(!r.is_best_replay(7));
    }

    #[test]
    fn the_section_round_trips_and_reads_longer_entries() {
        let mut r = Records::default();
        r.insert(&run(ModeId::Carrera, 1, End::Goal, 50, 0, 40, None), &stats(), 1_700_000_000, Some(3));
        r.insert(&run(ModeId::Catrina, 0, End::Goal, 470, 0, 200, Some(19)), &stats(), 5, None);
        r.insert(&run(ModeId::Vigilia, 1, End::ToppedOut, 900, u64::MAX, 1000, None), &stats(), 6, None);
        let of = |arcade: bool, bytes: &[u8]| {
            let mut r = Records::default();
            r.decode(arcade, bytes).map(|()| r)
        };
        let mut out = Vec::new();
        r.encode(false, &mut out);
        assert_eq!(of(false, &out), Some(r.clone()));

        // The Arcade boards are a section of their own, laid out the same; the other's bytes stay as they were.
        let mut both = r.clone();
        let arcade = Outcome { rules: RuleSet::Arcade, ..run(ModeId::Carrera, 1, End::Goal, 45, 0, 40, None) };
        both.insert(&arcade, &stats(), 7, Some(4));
        let (mut same, mut own) = (Vec::new(), Vec::new());
        both.encode(false, &mut same);
        both.encode(true, &mut own);
        assert_eq!(same, out);
        let mut back = of(false, &same).unwrap();
        assert_eq!(back.decode(true, &own[..own.len() - 1]), None);
        assert_eq!(back, r, "a damaged section is not read in part");
        assert_eq!(back.decode(true, &own), Some(()));
        assert_eq!(back, both);

        // A newer version's longer entry: one extra field after the known ones.
        let mut one = Records::default();
        one.insert(&run(ModeId::Cripta, 2, End::Goal, 300, 0, 100, None), &stats(), 9, None);
        let mut out = Vec::new();
        one.encode(false, &mut out);
        let len = out[4] as usize;
        let mut longer = out[..4].to_vec();
        longer.push(len as u8 + 1);
        longer.extend_from_slice(&out[5..5 + len]);
        longer.push(42);
        assert_eq!(of(false, &longer), Some(one));

        // A damaged section is refused; a board of an unknown mode is skipped.
        assert_eq!(of(false, &out[..out.len() - 1]), None);
        assert_eq!(of(false, &[99, 0, 1, 0]), Some(Records::default()));
    }
}
