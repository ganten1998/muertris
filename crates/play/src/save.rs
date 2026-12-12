//! The save file, `state/runtime.bin`: versioned sections, each checked, unknown ones kept (DESIGN.md 7.11).

use alloc::vec::Vec;

use crate::records::Records;
use crate::settings::Settings;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lifetime {
    pub games: [u32; 8],
    pub pieces: u64,
    pub lines: u64,
    pub play_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ReplayStore {
    /// (id, pinned, bytes), oldest first.
    entries: Vec<(u16, bool, Vec<u8>)>,
    next_id: u16,
}

impl ReplayStore {
    /// Keeps a replay; returns its id. `pinned` replays (a board's best) go last when room runs out.
    pub fn put(&mut self, bytes: Vec<u8>, pinned: bool) -> u16 {
        // (ids start at 1 and skip any still in use after a wrap)
        loop {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            if !self.entries.iter().any(|e| e.0 == self.next_id) {
                break;
            }
        }
        self.entries.push((self.next_id, pinned, bytes));
        self.next_id
    }

    pub fn get(&self, id: u16) -> Option<&[u8]> {
        self.entries.iter().find(|e| e.0 == id).map(|e| e.2.as_slice())
    }

    pub fn remove(&mut self, id: u16) {
        self.entries.retain(|e| e.0 != id);
    }
}

/// The file's first bytes and its version.
const MAGIC: &[u8; 4] = b"GSAV";
const VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    pub settings: Settings,
    pub records: Records,
    pub replays: ReplayStore,
    /// Session::encode of a run the app left.
    pub suspended: Option<Vec<u8>>,
    pub lifetime: Lifetime,
    /// Sections of a newer version, kept as they were: (tag, payload).
    unknown: Vec<(u8, Vec<u8>)>,
}

impl Default for SaveFile {
    fn default() -> SaveFile {
        SaveFile::new()
    }
}

impl SaveFile {
    pub const MAX: usize = 256 * 1024;

    pub fn new() -> SaveFile {
        SaveFile {
            settings: Settings::defaults(),
            records: Records::default(),
            replays: ReplayStore::default(),
            suspended: None,
            lifetime: Lifetime::default(),
            unknown: Vec::new(),
        }
    }

    /// Never fails: a damaged or unknown section falls back to its defaults (and an unknown one is kept).
    pub fn decode(bytes: &[u8]) -> SaveFile {
        // Placeholder (lane L3): the sections of 7.11. Until then every file reads as a new one.
        let _ = bytes;
        SaveFile::new()
    }

    /// At most MAX bytes: unpinned replays go first, oldest first, then pinned ones (their records stay).
    pub fn encode(&mut self) -> Vec<u8> {
        // Placeholder (lane L3): the header alone, no sections yet.
        let mut out = Vec::with_capacity(5);
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_ids_are_kept_apart() {
        let mut s = ReplayStore::default();
        let a = s.put(alloc::vec![1], false);
        let b = s.put(alloc::vec![2], true);
        assert_ne!(a, b);
        assert_eq!(s.get(b), Some(&[2u8][..]));
        s.remove(a);
        assert_eq!(s.get(a), None);
    }

    #[test]
    fn a_file_never_fails_to_read() {
        assert_eq!(SaveFile::decode(b"nonsense"), SaveFile::new());
        assert!(SaveFile::new().encode().starts_with(b"GSAV"));
    }
}
