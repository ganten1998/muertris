//! Records: one board per (mode, variant, standard or custom), five records each (DESIGN.md 7.8).

use alloc::vec::Vec;

use crate::modes::ModeId;
use crate::session::Outcome;
use crate::stats::Stats;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardKey {
    pub mode: ModeId,
    pub variant: u8,
    pub standard: bool,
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

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Records {
    boards: Vec<(BoardKey, Vec<Record>)>,
}

impl Records {
    pub const PER_BOARD: usize = 5;

    /// Enters a finished, ranked run. Returns its rank (0 = best) when it made the board.
    pub fn insert(&mut self, outcome: &Outcome, stats: &Stats, date: u32, replay: Option<u16>) -> Option<usize> {
        // Placeholder (lane L3): ordering by the mode's metric; nothing is entered yet.
        let _ = (outcome, stats, date, replay);
        None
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
}
