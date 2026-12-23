//! The save file, `state/runtime.bin`: versioned sections, each checked, unknown ones kept (DESIGN.md 7.11).
//!
//! ```text
//! magic "GSAV", version 1, then sections: tag u8, length u32 LE, payload, check u32 LE (FNV-1a of the payload)
//!   1 SETTINGS  (id u8, value varint) pairs; since 0.2.1 ending with (HANDLING_MARK, n): n 1 from 0.2.1, 2 from 0.3.3,
//!               3 from 0.3.4, 4 from 0.3.7; since 0.3.11 then (HEIGHT_MARK, 1)
//!   2 BINDINGS  (action u8, slot u8, code u16 LE) triples
//!   3 RECORDS   per board: mode, variant, standard (else custom), count, then each record as a length and varints
//!   4 REPLAYS   (id u16, pinned u8, length u32, the replay's bytes)
//!   5 SUSPEND   (engine u16, Session::encode bytes)
//!   6 LIFETIME  varints: the games of modes 0 to 7, pieces, lines, play_ms, then (0.3.10) the games of mode 8
//!   7 COACH     (0.3.10) the coach's books: CoachBooks::encode
//!   8 RECORDS_ARCADE (0.3.12) the Arcade style's boards, laid out as RECORDS
//!   9 COACH_ARCADE   (0.3.12) its book, laid out as COACH
//! ```
//!
//! Reading never fails: a section whose check fails or that does not parse takes its defaults, and a tag this
//! version does not know is kept as it was and written back.

use alloc::vec::Vec;

use game_core::{plays, Rules, ENGINE_VERSION, MS};

use crate::codec::{fnv1a, put_u16, put_u32, put_varint, Reader};
use crate::finesse::{CoachBooks, Lessons};
use crate::modes::ModeId;
use crate::records::Records;
use crate::replay::{KEEP_MAX, MODE_AT};
use crate::session::Session;
use crate::settings::{
    setting_defs, Bindings, Page, SettingId, Settings, ARR_DEFAULT_MS, DAS_DEFAULT_MS, HANDLING_0_2_1, HANDLING_0_3_3,
    HANDLING_0_3_4,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lifetime {
    /// Runs played, by mode.
    pub games: [u32; 9],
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

    /// The ids kept, oldest first, each with whether it is pinned.
    pub fn ids(&self) -> impl Iterator<Item = (u16, bool)> + '_ {
        self.entries.iter().map(|e| (e.0, e.1))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The newest replay of a mode: the last run of that mode the store holds.
    pub fn last_of(&self, mode: ModeId) -> Option<u16> {
        self.entries.iter().rev().find(|e| mode_of(&e.2) == Some(mode)).map(|e| e.0)
    }

    fn bytes(&self) -> usize {
        self.entries.iter().map(|e| entry_size(&e.2)).sum()
    }
}

/// The mode an encoded replay is of, read from its header without decoding it.
fn mode_of(bytes: &[u8]) -> Option<ModeId> {
    bytes.get(MODE_AT).and_then(|&m| ModeId::from_index(m))
}

/// An entry's bytes in the REPLAYS section.
fn entry_size(bytes: &[u8]) -> usize {
    2 + 1 + 4 + bytes.len()
}

/// The file's first bytes and its version.
const MAGIC: &[u8; 4] = b"GSAV";
const VERSION: u8 = 1;
/// A section's bytes beyond its payload: tag, length, check.
const SECTION_OVERHEAD: usize = 1 + 4 + 4;

const TAG_SETTINGS: u8 = 1;
const TAG_BINDINGS: u8 = 2;
const TAG_RECORDS: u8 = 3;
const TAG_REPLAYS: u8 = 4;
const TAG_SUSPEND: u8 = 5;
const TAG_LIFETIME: u8 = 6;
const TAG_COACH: u8 = 7;
const TAG_RECORDS_ARCADE: u8 = 8;
const TAG_COACH_ARCADE: u8 = 9;

/// What `SaveFile::finish_run` did with a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct RunSaved {
    /// Its place on its board (0 = a new best), when it made the board.
    pub rank: Option<usize>,
    /// Its replay's id, when the replay was kept.
    pub replay: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    pub settings: Settings,
    pub records: Records,
    pub replays: ReplayStore,
    /// Session::encode of a run the app left.
    pub suspended: Option<Vec<u8>>,
    pub lifetime: Lifetime,
    /// The coach's books of the player's mistakes (DESIGN.md 7.13).
    pub coach: CoachBooks,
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
            coach: CoachBooks::default(),
            unknown: Vec::new(),
        }
    }

    /// Never fails: a damaged or unknown section falls back to its defaults (and an unknown one is kept).
    pub fn decode(bytes: &[u8]) -> SaveFile {
        let mut f = SaveFile::new();
        // (a version 0 is no file of ours; a newer version's sections are read for the tags this one knows)
        if bytes.len() < MAGIC.len() + 1 || &bytes[..4] != MAGIC || bytes[4] == 0 {
            return f;
        }
        let mut r = Reader::new(&bytes[5..]);
        let mut bindings = None;
        while let (Some(tag), Some(len)) = (r.u8(), r.u32()) {
            // A length past the end means the rest of the file is lost; what was read stays.
            let (Some(payload), Some(check)) = (r.take(len as usize), r.u32()) else { break };
            if fnv1a(payload) != check {
                continue;
            }
            match tag {
                TAG_SETTINGS => f.settings = decode_settings(payload).unwrap_or_else(Settings::defaults),
                TAG_BINDINGS => bindings = Bindings::decode(payload),
                TAG_RECORDS | TAG_RECORDS_ARCADE => {
                    f.records.decode(tag == TAG_RECORDS_ARCADE, payload);
                }
                TAG_REPLAYS => f.replays = decode_replays(payload).unwrap_or_default(),
                TAG_SUSPEND => f.suspended = decode_suspend(payload),
                TAG_LIFETIME => f.lifetime = decode_lifetime(payload),
                // (a layout this version cannot read is kept as it was, as a newer section is)
                TAG_COACH | TAG_COACH_ARCADE => {
                    if f.coach.decode(tag == TAG_COACH_ARCADE, payload).is_none() {
                        f.unknown.push((tag, payload.to_vec()));
                    }
                }
                _ => {
                    if !f.unknown.iter().any(|(t, _)| *t == tag) {
                        f.unknown.push((tag, payload.to_vec()));
                    }
                }
            }
        }
        f.settings.bindings = bindings.unwrap_or_else(Bindings::defaults);
        // A record keeps a replay id only while the replay is there.
        let gone: Vec<u16> = f.records.replay_ids().filter(|&id| f.replays.get(id).is_none()).collect();
        for id in gone {
            f.records.remove_replay(id);
        }
        f
    }

    /// At most MAX bytes: unpinned replays go first, oldest first, then pinned ones (their records stay).
    pub fn encode(&mut self) -> Vec<u8> {
        loop {
            let fixed = self.encode_without_replays();
            let budget = Self::MAX.saturating_sub(fixed.len() + SECTION_OVERHEAD);
            if fixed.len() + SECTION_OVERHEAD > Self::MAX {
                // Never expected (records and settings are small): newer sections go, then the suspended run.
                if self.unknown.pop().is_none() && self.suspended.take().is_none() {
                    self.drop_replays(0);
                    return fixed;
                }
                continue;
            }
            self.drop_replays(budget);
            let mut out = fixed;
            let mut payload = Vec::with_capacity(self.replays.bytes());
            for (id, pinned, bytes) in &self.replays.entries {
                put_u16(&mut payload, *id);
                payload.push(*pinned as u8);
                put_u32(&mut payload, bytes.len() as u32);
                payload.extend_from_slice(bytes);
            }
            section(&mut out, TAG_REPLAYS, &payload);
            return out;
        }
    }

    /// Every section but REPLAYS.
    fn encode_without_replays(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        let mut p = Vec::new();
        for d in setting_defs() {
            p.push(d.id as u8);
            put_varint(&mut p, self.settings.get(d.id) as u64);
        }
        p.push(HANDLING_MARK);
        put_varint(&mut p, HANDLING_MARK_NOW);
        p.push(HEIGHT_MARK);
        put_varint(&mut p, HEIGHT_MARK_NOW);
        section(&mut out, TAG_SETTINGS, &p);
        p.clear();
        self.settings.bindings.encode(&mut p);
        section(&mut out, TAG_BINDINGS, &p);
        p.clear();
        self.records.encode(false, &mut p);
        section(&mut out, TAG_RECORDS, &p);
        p.clear();
        self.records.encode(true, &mut p);
        if !p.is_empty() {
            section(&mut out, TAG_RECORDS_ARCADE, &p);
        }
        if let Some(s) = &self.suspended {
            p.clear();
            // (the run's own engine, its first two bytes: a version that plays that one still finds the run)
            p.extend_from_slice(s.get(..2).unwrap_or(&ENGINE_VERSION.to_le_bytes()));
            p.extend_from_slice(s);
            section(&mut out, TAG_SUSPEND, &p);
        }
        p.clear();
        let l = &self.lifetime;
        // (the modes after the first eight after the rest, so a version before 0.3.10 reads its counts as before)
        let (first, later) = l.games.split_at(8);
        let counts = first.iter().map(|&g| g as u64).chain([l.pieces, l.lines, l.play_ms]);
        for v in counts.chain(later.iter().map(|&g| g as u64)) {
            put_varint(&mut p, v);
        }
        section(&mut out, TAG_LIFETIME, &p);
        // (no section until the coach has something to keep; a coach section this version could not read is
        // among the unknown, written back as it was)
        for tag in [TAG_COACH, TAG_COACH_ARCADE] {
            let arcade = tag == TAG_COACH_ARCADE;
            if !self.coach.is_empty(arcade) && !self.unknown.iter().any(|(t, _)| *t == tag) {
                p.clear();
                self.coach.encode(arcade, &mut p);
                section(&mut out, tag, &p);
            }
        }
        for (tag, payload) in &self.unknown {
            section(&mut out, *tag, payload);
        }
        out
    }

    /// Drops replays until they fit `budget` bytes of entries: unpinned first, then pinned, oldest first in each.
    fn drop_replays(&mut self, budget: usize) {
        let mut total = self.replays.bytes();
        for pinned in [false, true] {
            while total > budget {
                let Some(i) = self.replays.entries.iter().position(|e| e.1 == pinned) else { break };
                let (id, _, bytes) = self.replays.entries.remove(i);
                total -= entry_size(&bytes);
                self.records.remove_replay(id);
            }
        }
    }

    /// What play taught the coach (DESIGN.md 7.14): each place another mode's run judged by the table, clean or a
    /// fault, in the book of the run's `rules` as drills of that place would be.
    pub fn learn(&mut self, rules: &Rules, learned: Option<&Lessons>) {
        if let Some(l) = learned {
            self.coach.book_mut(rules).learn(l);
        }
    }

    /// Everything a finished run leaves (DESIGN.md 7.8, 7.9): the lifetime counts grow; a ranked run is offered to
    /// its board; the replay is kept as the mode's last run (unless it is practice, broken by an undo or over
    /// 32 KiB). Then the store keeps only what is still wanted: each mode's last run and every replay a record
    /// holds, the boards' bests pinned. A run that has not finished leaves nothing.
    pub fn finish_run(&mut self, session: &Session, date: u32) -> RunSaved {
        let Some(outcome) = session.outcome() else { return RunSaved::default() };
        let stats = session.stats();
        let l = &mut self.lifetime;
        l.games[outcome.mode as usize] = l.games[outcome.mode as usize].saturating_add(1);
        l.pieces = l.pieces.saturating_add(stats.pieces as u64);
        l.lines = l.lines.saturating_add(stats.lines as u64);
        l.play_ms = l.play_ms.saturating_add(stats.time / MS);
        // The coach's drills go into the book of the run's rules, a quit's as well; and so do the places another
        // mode's run judged by the table (7.14).
        if let Some(c) = session.coach() {
            self.coach.book_mut(session.game().rules()).record_run(c);
        }
        self.learn(session.game().rules(), session.learned());

        let mut replay = None;
        if session.replay_valid() {
            let mut bytes = Vec::new();
            session.replay().encode(&mut bytes);
            if bytes.len() <= KEEP_MAX {
                replay = Some(self.replays.put(bytes, false));
            }
        }
        let rank = self.records.insert_of(session.replay().header.engine, outcome, stats, date, replay);
        self.tidy_replays();
        RunSaved { rank, replay: replay.filter(|&id| self.replays.get(id).is_some()) }
    }

    /// Keeps each mode's newest replay and every replay a record holds; pins the boards' bests.
    fn tidy_replays(&mut self) {
        let held: Vec<u16> = self.records.replay_ids().collect();
        let newest: Vec<u16> = ModeId::ALL.iter().filter_map(|&m| self.replays.last_of(m)).collect();
        let records = &self.records;
        self.replays.entries.retain(|e| held.contains(&e.0) || newest.contains(&e.0));
        for e in &mut self.replays.entries {
            e.1 = records.is_best_replay(e.0);
        }
    }
}

/// Writes one section: tag, length, payload, check.
fn section(out: &mut Vec<u8>, tag: u8, payload: &[u8]) {
    out.push(tag);
    put_u32(out, payload.len() as u32);
    out.extend_from_slice(payload);
    put_u32(out, fnv1a(payload));
}

/// The pair a settings section written by 0.2.1 or later ends with (an id no setting has: an older version skips
/// it). A section without it was written before the handling defaults changed for e-ink, while the handling values
/// that made pieces cross the board (DAS 50, ARR instant on the owner's Manta) were being tried: its Handling page
/// is read as the defaults, once, and the next save keeps whatever is set from then on.
///
/// Its value says which defaults the section was written under: 1 from 0.2.1 (DAS 300, ARR 100), 2 from 0.3.3
/// (DAS 100, ARR 10), 3 from 0.3.4 (DAS 70, ARR instant), 4 from 0.3.7 (DAS 100, ARR instant). A section whose DAS
/// and ARR are still exactly the defaults of the version that marked it takes this version's, once; any other value
/// set is kept.
const HANDLING_MARK: u8 = 0xfe;
/// The mark's value this version writes.
const HANDLING_MARK_NOW: u64 = 4;

/// The pair a settings section written by 0.3.11 or later ends with, after the handling mark (another id no setting
/// has): its field height is a choice of engine 7's list, 22 rows (the default) and 24. A section without it holds a
/// choice of engine 6's list (0.3.9 and 0.3.10: 20, 24 and 22 rows) or of the list before it (22 and 24): it is
/// carried over once, on load, 20 rows becoming 22 and 22 and 24 kept (`height_of_engine_6`), and the next save
/// writes the mark.
const HEIGHT_MARK: u8 = 0xfd;
/// The height mark's value this version writes.
const HEIGHT_MARK_NOW: u64 = 1;

/// Engine 6's height choice (0: 20 rows, 1: 24, 2: 22; before 0.3.9, 0: 22, 1: 24) as engine 7's (0: 22, 1: 24).
const fn height_of_engine_6(choice: u64) -> u32 {
    if choice == 1 {
        1
    } else {
        0
    }
}

/// The handling defaults (DAS, ARR) of the versions that wrote a mark below HANDLING_MARK_NOW.
const fn handling_defaults_of(mark: u64) -> Option<(u32, u32)> {
    match mark {
        1 => Some(HANDLING_0_2_1),
        2 => Some(HANDLING_0_3_3),
        3 => Some(HANDLING_0_3_4),
        _ => None,
    }
}

fn decode_settings(payload: &[u8]) -> Option<Settings> {
    let mut s = Settings::defaults();
    let mut r = Reader::new(payload);
    let mut mark = None;
    let mut height_mark = None;
    let mut height = None;
    while !r.is_empty() {
        let id = r.u8()?;
        let v = r.varint()?;
        if id == HANDLING_MARK {
            mark = Some(v);
        } else if id == HEIGHT_MARK {
            height_mark = Some(v);
        } else if id == SettingId::FieldHeight as u8 {
            height = Some(v);
        } else if let Some(id) = SettingId::from_u8(id) {
            s.set(id, v.min(u32::MAX as u64) as u32);
        }
    }
    if let Some(v) = height {
        let choice = if height_mark.is_some() { v.min(u32::MAX as u64) as u32 } else { height_of_engine_6(v) };
        s.set(SettingId::FieldHeight, choice);
    }
    match mark {
        None => {
            // (in the Standard style, so that nothing of the page is left out)
            s.set(SettingId::ControlStyle, 0);
            s.reset_page(Page::Handling);
        }
        Some(m) if handling_defaults_of(m) == Some((s.get(SettingId::Das), s.get(SettingId::Arr))) => {
            s.set(SettingId::Das, DAS_DEFAULT_MS);
            s.set(SettingId::Arr, ARR_DEFAULT_MS);
        }
        Some(_) => {}
    }
    Some(s)
}

fn decode_replays(payload: &[u8]) -> Option<ReplayStore> {
    let mut store = ReplayStore::default();
    let mut r = Reader::new(payload);
    while !r.is_empty() {
        let id = r.u16()?;
        let pinned = r.flag()?;
        let len = r.u32()? as usize;
        let bytes = r.take(len)?.to_vec();
        if id == 0 || store.get(id).is_some() {
            return None;
        }
        store.entries.push((id, pinned, bytes));
        store.next_id = store.next_id.max(id);
    }
    Some(store)
}

/// A suspended run of an engine this one cannot play cannot be resumed, so it is not offered. (Engine 2's runs
/// still play, by their own rules: `Session::with_engine`.)
fn decode_suspend(payload: &[u8]) -> Option<Vec<u8>> {
    let mut r = Reader::new(payload);
    if !plays(r.u16()?) {
        return None;
    }
    Some(payload[2..].to_vec())
}

/// Reads as many counts as there are (an older file has fewer); a damaged one ends the reading.
fn decode_lifetime(payload: &[u8]) -> Lifetime {
    let mut l = Lifetime::default();
    let mut r = Reader::new(payload);
    let (first, later) = l.games.split_at_mut(8);
    for g in first.iter_mut() {
        match r.varint32() {
            Some(v) => *g = v,
            None => return l,
        }
    }
    let mut rest = [0u64; 3];
    for v in rest.iter_mut() {
        match r.varint() {
            Some(x) => *v = x,
            None => break,
        }
    }
    for g in later.iter_mut() {
        match r.varint32() {
            Some(v) => *g = v,
            None => break,
        }
    }
    [l.pieces, l.lines, l.play_ms] = rest;
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finesse::Book;
    use crate::records::{BoardKey, RuleSet};
    use crate::replay::Replay;
    use crate::session::{End, Outcome, Session, Start};
    use crate::settings::PlayAction;
    use crate::stats::Stats;
    use alloc::vec;
    use game_core::ENGINE_OLDEST;
    use game_core::SECOND;
    use game_handling::Action;

    #[test]
    fn a_save_from_before_the_e_ink_handling_reads_the_handling_defaults_once() {
        use crate::settings::{ARR_DEFAULT_MS, DAS_DEFAULT_MS};
        let mut f = SaveFile::new();
        f.settings.set(SettingId::Das, 50);
        f.settings.set(SettingId::Arr, 0);
        f.settings.set(SettingId::Sdf, 40);
        f.settings.set(SettingId::Skin, 3);
        let bytes = f.encode();
        // (written now: kept as set)
        let back = SaveFile::decode(&bytes);
        assert_eq!(back.settings.get(SettingId::Das), 50);
        assert_eq!(back.settings.get(SettingId::Arr), 0);
        assert_eq!(back.settings.get(SettingId::Sdf), 40);
        // (the settings section as 0.2.0 wrote it, without the mark: the Handling page takes its defaults, the
        // other pages keep their values)
        let mut p = Vec::new();
        for d in setting_defs() {
            p.push(d.id as u8);
            put_varint(&mut p, f.settings.get(d.id) as u64);
        }
        let mut old = Vec::new();
        old.extend_from_slice(MAGIC);
        old.push(VERSION);
        section(&mut old, TAG_SETTINGS, &p);
        let back = SaveFile::decode(&old);
        assert_eq!(back.settings.get(SettingId::Das), DAS_DEFAULT_MS);
        assert_eq!(back.settings.get(SettingId::Arr), ARR_DEFAULT_MS);
        assert_eq!(back.settings.get(SettingId::Sdf), 20);
        assert_eq!(back.settings.get(SettingId::Skin), 3);
        // (and once: written again, it is marked)
        let mut once = back.clone();
        let mut again = SaveFile::decode(&once.encode());
        again.settings.set(SettingId::Das, 77);
        assert_eq!(SaveFile::decode(&again.encode()).settings.get(SettingId::Das), 77);
    }

    /// A save written by 0.3.0, which had no screen border, reads unchanged: every setting as it was written (none
    /// at its default), and the border at its default. Each border then goes through the file and back.
    #[test]
    fn a_save_from_0_3_0_reads_unchanged_and_the_border_round_trips() {
        use crate::settings::{setting_def, Border, Kind};
        // (every setting of 0.3.0 away from its default, as 0.3.0 wrote the section: each id and value in table
        // order, then the handling mark)
        let mut was = Settings::defaults();
        for d in setting_defs().iter().filter(|d| d.id != SettingId::ScreenBorder) {
            let v = match d.kind {
                Kind::Toggle => 1 - d.default,
                Kind::Choice(labels) => (d.default + 1) % labels.len() as u32,
                Kind::Number { min, max, .. } => {
                    if d.default == max {
                        min
                    } else {
                        max
                    }
                }
            };
            was.set(d.id, v);
            assert_ne!(was.get(d.id), d.default, "{:?}", d.id);
        }
        let mut p = Vec::new();
        for d in setting_defs().iter().filter(|d| d.id != SettingId::ScreenBorder) {
            p.push(d.id as u8);
            put_varint(&mut p, was.get(d.id) as u64);
        }
        p.push(HANDLING_MARK);
        put_varint(&mut p, 1);
        let mut old = Vec::new();
        old.extend_from_slice(MAGIC);
        old.push(VERSION);
        section(&mut old, TAG_SETTINGS, &p);
        let back = SaveFile::decode(&old);
        for d in setting_defs().iter().filter(|d| d.id != SettingId::ScreenBorder) {
            assert_eq!(back.settings.get(d.id), was.get(d.id), "{:?}", d.id);
        }
        let border = setting_def(SettingId::ScreenBorder);
        assert_eq!(back.settings.get(SettingId::ScreenBorder), border.default);
        assert_eq!(back.settings.border(), Border::Verja);
        // (each border through the file and back, the other settings as they were)
        for (v, b) in [(0, Border::None), (1, Border::Verja), (2, Border::Catedral), (3, Border::Traceria)] {
            let mut f = back.clone();
            f.settings.set(SettingId::ScreenBorder, v);
            let again = SaveFile::decode(&f.encode());
            assert_eq!(again.settings.border(), b);
            assert_eq!(again.settings, f.settings);
        }
    }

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
        assert_eq!(SaveFile::decode(b""), SaveFile::new());
        assert_eq!(SaveFile::decode(b"GSAV\x00"), SaveFile::new());
        assert!(SaveFile::new().encode().starts_with(b"GSAV\x01"));
    }

    /// The rules of the coach's three books: the Standard style's, half turns off or on, and the Arcade style's.
    fn book_rules() -> [Rules; 3] {
        let on = Rules::default();
        [Rules { half_turns: false, ..on }, on, Rules { arcade: true, ..on }]
    }

    /// A replay's bytes for `mode` (only the mode byte matters to the store).
    fn fake_replay(mode: ModeId, len: usize) -> Vec<u8> {
        let mut b = vec![0u8; len.max(3)];
        b[MODE_AT] = mode as u8;
        b
    }

    fn outcome(mode: ModeId, secs: u64) -> Outcome {
        Outcome {
            mode,
            variant: 1,
            end: End::Goal,
            time: secs * SECOND,
            score: 0,
            lines: 40,
            grade: None,
            rules: RuleSet::Standard,
            ranked: true,
        }
    }

    fn arcade_outcome() -> Outcome {
        Outcome { rules: RuleSet::Arcade, ..outcome(ModeId::Cripta, 70) }
    }

    /// A run of `engine`, suspended.
    fn a_run(engine: u16) -> Vec<u8> {
        let settings = Settings::defaults();
        let start = Start { mode: ModeId::Vigilia, variant: 0, seed: 1, settings, countdown: true };
        Session::with_engine(start, engine).encode()
    }

    fn full() -> SaveFile {
        let mut f = SaveFile::new();
        f.settings.set(SettingId::Das, 99);
        f.settings.set(SettingId::Skin, 2);
        f.settings.bindings.bind(PlayAction::Hold, 1, 57);
        let r = f.replays.put(fake_replay(ModeId::Carrera, 40), true);
        f.replays.put(fake_replay(ModeId::Vela, 10), false);
        f.records.insert(&outcome(ModeId::Carrera, 50), &Stats::default(), 1_700_000_000, Some(r));
        f.records.insert(&arcade_outcome(), &Stats::default(), 1_800_000_000, None);
        f.suspended = Some(a_run(ENGINE_VERSION));
        f.lifetime = Lifetime { games: [1, 2, 3, 4, 5, 6, 7, 8, 9], pieces: 1234, lines: 567, play_ms: 89_000 };
        let [off, on, arcade] = book_rules();
        f.coach.book_mut(&on).record(12, false);
        f.coach.book_mut(&off).next = 40;
        f.coach.book_mut(&arcade).record(7, false);
        f
    }

    #[test]
    fn a_file_round_trips() {
        let mut f = full();
        let bytes = f.encode();
        assert_eq!(SaveFile::decode(&bytes), f);
        // And again, byte for byte.
        let mut g = SaveFile::decode(&bytes);
        assert_eq!(g.encode(), bytes);
    }

    /// The (tag, payload start, payload length) of every section.
    fn sections(bytes: &[u8]) -> Vec<(u8, usize, usize)> {
        let mut out = Vec::new();
        let mut at = 5;
        while at < bytes.len() {
            let len = u32::from_le_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize;
            out.push((bytes[at], at + 5, len));
            at += 5 + len + 4;
        }
        out
    }

    #[test]
    fn a_damaged_section_takes_its_defaults_alone() {
        let mut f = full();
        let bytes = f.encode();
        for (tag, start, len) in sections(&bytes) {
            if len == 0 {
                continue;
            }
            let mut broken = bytes.clone();
            broken[start] ^= 0x55;
            let g = SaveFile::decode(&broken);
            let mut want = f.clone();
            match tag {
                TAG_SETTINGS => {
                    let b = want.settings.bindings.clone();
                    want.settings = Settings::defaults();
                    want.settings.bindings = b;
                }
                TAG_BINDINGS => want.settings.bindings = Bindings::defaults(),
                TAG_RECORDS => {
                    want.records = Records::default();
                    want.records.insert(&arcade_outcome(), &Stats::default(), 1_800_000_000, None);
                }
                TAG_RECORDS_ARCADE => {
                    let mut p = Vec::new();
                    f.records.encode(false, &mut p);
                    want.records = Records::default();
                    want.records.decode(false, &p).unwrap();
                }
                TAG_REPLAYS => {
                    want.replays = ReplayStore::default();
                    for (id, _) in f.replays.ids() {
                        want.records.remove_replay(id);
                    }
                }
                TAG_SUSPEND => want.suspended = None,
                TAG_LIFETIME => want.lifetime = Lifetime::default(),
                TAG_COACH => book_rules()[..2].iter().for_each(|r| *want.coach.book_mut(r) = Book::default()),
                TAG_COACH_ARCADE => *want.coach.book_mut(&book_rules()[2]) = Book::default(),
                _ => unreachable!(),
            }
            assert_eq!(g, want, "tag {tag}");
        }
    }

    #[test]
    fn a_cut_file_keeps_the_sections_before_the_cut() {
        let mut f = full();
        let bytes = f.encode();
        let secs = sections(&bytes);
        let (_, start, _) = secs[2];
        let g = SaveFile::decode(&bytes[..start + 1]);
        assert_eq!(g.settings, f.settings);
        assert_eq!(g.records, Records::default());
    }

    #[test]
    fn an_unknown_section_is_kept_and_written_back() {
        let mut f = full();
        let mut bytes = f.encode();
        section(&mut bytes, 77, b"from the future");
        let mut g = SaveFile::decode(&bytes);
        assert_eq!(g.unknown, vec![(77u8, b"from the future".to_vec())]);
        let again = g.encode();
        assert!(sections(&again)
            .iter()
            .any(|&(tag, start, len)| tag == 77 && &again[start..start + len] == b"from the future"));
        // A newer version number still reads the tags this one knows.
        let mut newer = bytes.clone();
        newer[4] = 2;
        assert_eq!(SaveFile::decode(&newer).settings, f.settings);
    }

    #[test]
    fn a_suspended_run_of_another_engine_is_dropped() {
        let mut f = SaveFile::new();
        f.suspended = Some(a_run(ENGINE_VERSION));
        let mut bytes = f.encode();
        let (_, start, _) = sections(&bytes).into_iter().find(|s| s.0 == TAG_SUSPEND).unwrap();
        bytes[start] ^= 0xff;
        // (fix the check, so only the engine differs)
        let (_, start, len) = sections(&bytes).into_iter().find(|s| s.0 == TAG_SUSPEND).unwrap();
        let check = fnv1a(&bytes[start..start + len]).to_le_bytes();
        bytes[start + len..start + len + 4].copy_from_slice(&check);
        assert_eq!(SaveFile::decode(&bytes).suspended, None);
    }

    /// The section names the engine of the run in it, not this version's: a run of an older engine a newer version had
    /// in hand is still there for the older one.
    #[test]
    fn a_suspended_run_is_kept_under_its_own_engine() {
        for engine in (ENGINE_OLDEST..=ENGINE_VERSION).filter(|&e| plays(e)) {
            let mut f = SaveFile::new();
            f.suspended = Some(a_run(engine));
            let bytes = f.encode();
            let (_, start, _) = sections(&bytes).into_iter().find(|s| s.0 == TAG_SUSPEND).unwrap();
            assert_eq!(bytes[start..start + 2], engine.to_le_bytes());
            let mut back = SaveFile::decode(&bytes);
            assert_eq!(back.suspended, f.suspended);
            assert_eq!(back.encode(), bytes);
            assert!(Session::decode(back.suspended.as_ref().unwrap()).is_some());
        }
    }

    /// Engine 8 was never published, and none of its runs plays: its records stay, its replays are not offered, a run
    /// left in hand is let go, and nothing else in the save is lost.
    #[test]
    fn a_save_from_engine_8_keeps_all_but_its_runs() {
        let start = |mode| {
            let mut settings = Settings::defaults();
            settings.set(SettingId::ControlStyle, 1);
            Start { mode, variant: 0, seed: 3, settings, countdown: false }
        };
        let ended = |mode| {
            let mut s = Session::new(start(mode));
            s.press(100 * MS, Action::HardDrop);
            s.quit(500 * MS);
            s
        };
        let mut f = SaveFile::new();
        f.settings.set(SettingId::Skin, 2);
        let (old, new) = (ended(ModeId::Carrera), ended(ModeId::Vigilia));
        let mut replay = old.replay().clone();
        replay.header.engine = 8;
        let mut bytes = Vec::new();
        replay.encode(&mut bytes);
        let id = f.replays.put(bytes, true);
        let made = |mode| Outcome { rules: RuleSet::Arcade, ..outcome(mode, 50) };
        f.records.insert_of(8, &made(ModeId::Carrera), &Stats::default(), 1, Some(id));
        let mut bytes = Vec::new();
        new.replay().encode(&mut bytes);
        let id = f.replays.put(bytes, true);
        f.records.insert(&made(ModeId::Cripta), &Stats::default(), 2, Some(id));
        let mut run = Session::new(start(ModeId::Vigilia)).encode();
        run[..2].copy_from_slice(&8u16.to_le_bytes());
        f.suspended = Some(run.clone());
        let back = SaveFile::decode(&f.encode());
        assert!(back.suspended.is_none() && Session::decode(&run).is_none());
        assert_eq!((&back.records, &back.replays, &back.settings), (&f.records, &f.replays, &f.settings));
        let arcade = |mode| BoardKey { mode, variant: 1, rules: RuleSet::Arcade };
        let best = |mode| *back.records.best(arcade(mode)).unwrap();
        assert_eq!((best(ModeId::Carrera).engine, best(ModeId::Carrera).watchable()), (8, None));
        assert_eq!((best(ModeId::Cripta).engine, best(ModeId::Cripta).watchable()), (ENGINE_VERSION, Some(id)));
        let stored = |id| Replay::decode(back.replays.get(id).unwrap()).unwrap();
        assert!(stored(id).verify() && stored(best(ModeId::Carrera).replay.unwrap()).player().is_none());
    }

    #[test]
    fn the_cap_drops_unpinned_replays_oldest_first_then_pinned() {
        let mut f = SaveFile::new();
        let big = 70 * 1024;
        let pinned_old = f.replays.put(fake_replay(ModeId::Carrera, big), true);
        let loose_old = f.replays.put(fake_replay(ModeId::Vela, big), false);
        let pinned_new = f.replays.put(fake_replay(ModeId::Cripta, big), true);
        let loose_new = f.replays.put(fake_replay(ModeId::Vigilia, big), false);
        f.records.insert(&outcome(ModeId::Carrera, 50), &Stats::default(), 1, Some(pinned_old));
        let bytes = f.encode();
        assert!(bytes.len() <= SaveFile::MAX);
        // Four of 70 KiB do not fit in 256 KiB with the rest; the oldest unpinned went.
        let kept: Vec<u16> = f.replays.ids().map(|(id, _)| id).collect();
        assert_eq!(kept, [pinned_old, pinned_new, loose_new]);

        f.replays.put(fake_replay(ModeId::Tierra, 200 * 1024), false);
        f.replays.put(fake_replay(ModeId::Catrina, 200 * 1024), true);
        let bytes = f.encode();
        assert!(bytes.len() <= SaveFile::MAX);
        let kept: Vec<u16> = f.replays.ids().map(|(id, _)| id).collect();
        assert!(!kept.contains(&loose_new) && !kept.contains(&loose_old));
        // The record stays, without its replay once that went.
        let key = BoardKey { mode: ModeId::Carrera, variant: 1, rules: RuleSet::Standard };
        let best = f.records.best(key).unwrap();
        assert_eq!(best.replay.is_some(), kept.contains(&pinned_old));
        assert_eq!(SaveFile::decode(&bytes), f);
    }

    #[test]
    fn the_cap_holds_for_anything() {
        let mut f = SaveFile::new();
        f.suspended = Some(vec![0; 300 * 1024]);
        f.replays.put(fake_replay(ModeId::Tierra, 100), true);
        let bytes = f.encode();
        assert!(bytes.len() <= SaveFile::MAX);
        assert_eq!(f.suspended, None);
    }

    #[test]
    fn a_save_still_at_its_version_s_handling_defaults_takes_this_version_s_once() {
        // A settings section as 0.2.1 to 0.3.2 wrote it: every setting, then (HANDLING_MARK, 1).
        let section_of = |das: u32, arr: u32, mark: u64| {
            let mut s = Settings::defaults();
            s.set(SettingId::Das, das);
            s.set(SettingId::Arr, arr);
            s.set(SettingId::Sdf, 30);
            let mut p = Vec::new();
            for d in setting_defs() {
                p.push(d.id as u8);
                put_varint(&mut p, s.get(d.id) as u64);
            }
            p.push(HANDLING_MARK);
            put_varint(&mut p, mark);
            let mut out = Vec::new();
            out.extend_from_slice(MAGIC);
            out.push(VERSION);
            section(&mut out, TAG_SETTINGS, &p);
            SaveFile::decode(&out).settings
        };
        let both = |s: &Settings| (s.get(SettingId::Das), s.get(SettingId::Arr));
        // (still at the old defaults: the new ones, the rest of the page as it was)
        let s = section_of(300, 100, 1);
        assert_eq!(both(&s), (DAS_DEFAULT_MS, ARR_DEFAULT_MS));
        assert_eq!(s.get(SettingId::Sdf), 30);
        // (a value the player set is kept, and so is the old pair once 0.3.3 has written the mark)
        assert_eq!(both(&section_of(250, 100, 1)), (250, 100));
        assert_eq!(both(&section_of(300, 0, 1)), (300, 0));
        assert_eq!(both(&section_of(300, 100, 2)), (300, 100));
        // (0.3.3's defaults under 0.3.3's mark move too; the same pair under 0.2.1's mark was the player's)
        assert_eq!(both(&section_of(100, 10, 2)), (DAS_DEFAULT_MS, ARR_DEFAULT_MS));
        assert_eq!(both(&section_of(100, 10, 1)), (100, 10));
        assert_eq!(both(&section_of(100, 10, 3)), (100, 10));
        // (0.3.4's DAS 70 and ARR instant under its mark move to 0.3.7's; written by 0.3.7, 70 was set by the player)
        assert_eq!(both(&section_of(70, 0, 3)), (DAS_DEFAULT_MS, ARR_DEFAULT_MS));
        assert_eq!(both(&section_of(70, 0, 4)), (70, 0));
        assert_eq!(both(&section_of(80, 0, 3)), (80, 0));
        assert_eq!((DAS_DEFAULT_MS, ARR_DEFAULT_MS), (100, 0));
        // (and what this version writes reads back as written)
        let mut f = SaveFile::default();
        f.settings.set(SettingId::Das, 300);
        f.settings.set(SettingId::Arr, 100);
        assert_eq!(both(&SaveFile::decode(&f.encode()).settings), (300, 100));
    }

    #[test]
    fn a_height_written_by_0_3_9_or_0_3_10_is_carried_over_once() {
        // A settings section as 0.3.9 and 0.3.10 wrote it: every setting, then (HANDLING_MARK, 4) and no height mark.
        let section_of = |height: u64, marked: bool| {
            let mut p = Vec::new();
            for d in setting_defs() {
                p.push(d.id as u8);
                put_varint(&mut p, if d.id == SettingId::FieldHeight { height } else { d.default as u64 });
            }
            p.push(HANDLING_MARK);
            put_varint(&mut p, 4);
            if marked {
                p.push(HEIGHT_MARK);
                put_varint(&mut p, HEIGHT_MARK_NOW);
            }
            let mut out = Vec::new();
            out.extend_from_slice(MAGIC);
            out.push(VERSION);
            section(&mut out, TAG_SETTINGS, &p);
            SaveFile::decode(&out).settings
        };
        let rows = |s: &Settings| s.rules().visible_rows;
        // (engine 6's 20 rows become 22, its 24 and 22 stay)
        assert_eq!([0, 1, 2].map(|h| rows(&section_of(h, false))), [22, 24, 22]);
        assert_eq!([0, 1, 2].map(|h| section_of(h, false).get(SettingId::FieldHeight)), [0, 1, 0]);
        // (marked, the choice is engine 7's own: kept as written)
        assert_eq!([0, 1].map(|h| rows(&section_of(h, true))), [22, 24]);
        // (and once: what this version writes carries the mark, so 24 rows stay 24 and 22 stay 22)
        for h in [0, 1] {
            let mut f = SaveFile::new();
            f.settings.set(SettingId::FieldHeight, h);
            let back = SaveFile::decode(&f.encode()).settings;
            assert_eq!(back.get(SettingId::FieldHeight), h);
            let mut again = SaveFile { settings: back, ..SaveFile::new() };
            assert_eq!(SaveFile::decode(&again.encode()).settings.get(SettingId::FieldHeight), h);
        }
    }

    #[test]
    fn lifetime_reads_what_an_older_file_had() {
        let mut p = Vec::new();
        for v in [3u64, 4] {
            put_varint(&mut p, v);
        }
        let l = decode_lifetime(&p);
        assert_eq!(l.games[..3], [3, 4, 0]);
        assert_eq!(l.pieces, 0);
        // 0.3.9's: eight games, then pieces, lines and play time; the coach's games none.
        let mut p = Vec::new();
        for v in [1u64, 2, 3, 4, 5, 6, 7, 8, 100, 200, 300] {
            put_varint(&mut p, v);
        }
        let l = decode_lifetime(&p);
        assert_eq!((l.games, l.pieces, l.lines, l.play_ms), ([1, 2, 3, 4, 5, 6, 7, 8, 0], 100, 200, 300));
        // This version's: the coach's games after the rest, so 0.3.9 reads the first eight and the rest as before.
        let mut f = SaveFile::new();
        f.lifetime = Lifetime { games: [1, 2, 3, 4, 5, 6, 7, 8, 9], pieces: 100, lines: 200, play_ms: 300 };
        let bytes = f.encode();
        let g = SaveFile::decode(&bytes);
        assert_eq!(g.lifetime, f.lifetime);
        let mut p = Vec::new();
        for v in [1u64, 2, 3, 4, 5, 6, 7, 8, 100, 200, 300, 9] {
            put_varint(&mut p, v);
        }
        let at = bytes.windows(p.len()).position(|w| w == p.as_slice());
        assert!(at.is_some(), "the lifetime section as 0.3.9 reads it, the coach's count last");
    }

    #[test]
    fn a_file_without_the_coach_reads_with_empty_books_and_writes_none_until_there_is_one() {
        // An older file has no coach section: every book empty, the default program from its start.
        let mut old = SaveFile::new();
        old.settings.set(SettingId::Skin, 2);
        let bytes = old.encode();
        let tags = |bytes: &[u8]| {
            let coach = |t: &u8| [TAG_COACH, TAG_COACH_ARCADE].contains(t);
            sections(bytes).iter().map(|s| s.0).filter(coach).collect::<Vec<u8>>()
        };
        assert_eq!(tags(&bytes), [], "nothing to keep, no section");
        let f = SaveFile::decode(&bytes);
        assert!(f.coach.is_empty(false) && f.coach.is_empty(true));
        let [_, on, arcade] = book_rules();
        assert_eq!(f.coach.book(&on).next, 0);
        // Once it has something, it is written and read back: each style's books in a section of their own.
        for (rules, tag) in [(&on, TAG_COACH), (&arcade, TAG_COACH_ARCADE)] {
            let mut g = f.clone();
            g.coach.book_mut(rules).record(3, false);
            let bytes = g.encode();
            assert_eq!(tags(&bytes), [tag]);
            assert_eq!(SaveFile::decode(&bytes).coach, g.coach);
            // A coach section of a newer layout is kept as it was, and written back unchanged.
            let mut newer = Vec::new();
            newer.extend_from_slice(MAGIC);
            newer.push(VERSION);
            section(&mut newer, tag, &[9, 1, 2, 3]);
            let mut h = SaveFile::decode(&newer);
            assert!(h.coach.is_empty(rules.arcade));
            h.coach.book_mut(rules).record(3, false);
            let again = h.encode();
            assert_eq!(tags(&again), [tag]);
            let s = sections(&again).into_iter().find(|s| s.0 == tag).unwrap();
            assert_eq!(&again[s.1..s.1 + s.2], &[9, 1, 2, 3]);
        }
    }
}
