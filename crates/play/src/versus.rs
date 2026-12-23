//! Versus (DESIGN.md 17): the duel's rules as data, the formats on the modes that have one, a seat's queue of rubble,
//! a match of rounds, and the proof of a round and of a match from the two seats' replays.
//!
//! All of it is integer and deterministic on each seat's session clock. A seat's queue (`SeatRun`) lives in its
//! session, which logs every arrival in the replay, so a replay alone plays a seat's round back: the rubble that
//! entered and the attacks the seat sent (`Session::sent`).

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use game_core::{carries_outside, LockReport, Micros, Rng, COLS, MS};

use crate::codec::{put_u64, put_varint, Reader};
use crate::modes::{mode, ModeId};
use crate::records::RuleSet;
use crate::replay::Replay;
use crate::run::Effect;
use crate::score;
use crate::session::{End, Start};
use crate::settings::{setting_defs, Scope, Settings};

/// The PCG32 stream of a round's seed is this plus the round (17.3).
const ROUND_STREAM: u64 = 0x100;
/// The PCG32 stream of a seat's hole columns is this plus the seat (17.3).
const HOLE_STREAM: u64 = 0x200;

/// What happens to a round when the other device is gone (17.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum LostPeer {
    /// The round is void, unless the seat left had already topped out: then the lost seat takes it.
    #[default]
    VoidUnlessToppedOut = 0,
    /// The lost seat loses the round.
    Forfeit = 1,
}

impl LostPeer {
    pub const fn from_index(i: u8) -> Option<LostPeer> {
        match i {
            0 => Some(LostPeer::VoidUnlessToppedOut),
            1 => Some(LostPeer::Forfeit),
            _ => None,
        }
    }
}

/// The duel's rules (17.3): data, so the owner can tune them on a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DuelRules {
    /// An arrival this old may enter.
    pub telegraph_ms: u32,
    /// Rows that enter at one lock.
    pub cap: u8,
    /// Two ends this close on the match clock void a survival round.
    pub tie_ms: u32,
    /// An arrival may read this much before its sending (the two clocks' disagreement).
    pub skew_ms: u32,
    /// An arrival later than this after its sending is Unverified (a bad network).
    pub late_ms: u32,
    /// Rounds to win the match: 1, 2 or 3.
    pub rounds: u8,
    pub lost_peer: LostPeer,
}

impl Default for DuelRules {
    fn default() -> DuelRules {
        DuelRules {
            telegraph_ms: 500,
            cap: 8,
            tie_ms: 100,
            skew_ms: 200,
            late_ms: 3_000,
            rounds: 2,
            lost_peer: LostPeer::VoidUnlessToppedOut,
        }
    }
}

impl DuelRules {
    /// The choices of `rounds`.
    pub const ROUNDS: [u8; 3] = [1, 2, 3];

    fn telegraph(&self) -> Micros {
        self.telegraph_ms as Micros * MS
    }

    fn tie(&self) -> Micros {
        self.tie_ms as Micros * MS
    }

    /// When a seat still playing stops (a quit) after the other's run ended at `other_end` (17.4): past the tie
    /// window by a millisecond, so its replay shows it alive through the window.
    pub fn stop_at(&self, other_end: Micros) -> Micros {
        other_end.saturating_add(self.tie()).saturating_add(MS)
    }

    /// Telegraph, tie, skew and late (ms) as varints, then cap, rounds and the lost-peer policy as bytes.
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        for ms in [self.telegraph_ms, self.tie_ms, self.skew_ms, self.late_ms] {
            put_varint(out, ms as u64);
        }
        out.extend_from_slice(&[self.cap, self.rounds, self.lost_peer as u8]);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Option<DuelRules> {
        let (telegraph_ms, tie_ms, skew_ms, late_ms) = (r.varint32()?, r.varint32()?, r.varint32()?, r.varint32()?);
        let (cap, rounds, lost) = (r.u8()?, r.u8()?, r.u8()?);
        if cap == 0 || !DuelRules::ROUNDS.contains(&rounds) {
            return None;
        }
        let lost_peer = LostPeer::from_index(lost)?;
        Some(DuelRules { telegraph_ms, cap, tie_ms, skew_ms, late_ms, rounds, lost_peer })
    }
}

/// A live format on a mode that has one (17.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Format {
    /// Carrera: the same pieces, first to the line goal.
    Race = 0,
    /// Vela: the same pieces, the higher score.
    Clash = 1,
    /// Cripta: the same rubble, first to clear it.
    DigRace = 2,
    /// Tierra with rubble traded by the duel's rules: the longer survivor.
    LastStanding = 3,
    /// Tierra without its rising rubble, rubble traded by the duel's rules: the longer survivor.
    Duel = 4,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Race, Format::Clash, Format::DigRace, Format::LastStanding, Format::Duel];

    pub const fn from_index(i: u8) -> Option<Format> {
        if (i as usize) < Format::ALL.len() {
            Some(Format::ALL[i as usize])
        } else {
            None
        }
    }

    pub const fn mode(self) -> ModeId {
        match self {
            Format::Race => ModeId::Carrera,
            Format::Clash => ModeId::Vela,
            Format::DigRace => ModeId::Cripta,
            Format::LastStanding | Format::Duel => ModeId::Tierra,
        }
    }

    /// Whether the seats send each other rubble (Last standing, the Duel).
    pub const fn trades_rubble(self) -> bool {
        matches!(self, Format::LastStanding | Format::Duel)
    }

    /// The variant a round plays: the one asked for within the mode's, Tierra's default in the Duel (which has no
    /// rising rubble for a variant to pace).
    pub fn variant(self, variant: u8) -> u8 {
        let info = mode(self.mode());
        match self {
            Format::Duel => info.default_variant,
            _ => variant.min(info.variants.len() as u8 - 1),
        }
    }

    /// A seat's start: the format's mode and variant, the round's seed, the standard board (every Rule setting and
    /// mode option at its default), the player's own handling, looks, screen and general settings and bindings, and
    /// the countdown on.
    pub fn start(self, variant: u8, seed: u64, player: &Settings) -> Start {
        let mode = self.mode();
        let variant = self.variant(variant);
        let mut settings = Settings::defaults();
        for d in setting_defs() {
            if matches!(d.scope, Scope::Handling | Scope::Look | Scope::Screen | Scope::General) {
                settings.set(d.id, player.get(d.id));
            }
        }
        settings.bindings = player.bindings.clone();
        settings.set_variant(mode, variant);
        Start { mode, variant, seed, settings, countdown: true }
    }

    /// Whether a seat still playing stops when the other's run ends with `end` (17.4): in a Clash each plays its own
    /// candle, and only a forfeit stops the other.
    pub const fn stops_on(self, end: End) -> bool {
        match self {
            Format::Clash => matches!(end, End::Quit),
            _ => true,
        }
    }

    /// The round's result from the two seats' ends (17.4): a forfeit first, then the format's rule.
    pub fn decide(self, ends: [SeatEnd; 2], rules: &DuelRules) -> RoundResult {
        let [a, b] = ends;
        let close = a.at.abs_diff(b.at) <= rules.tie();
        let first = if a.at <= b.at { 0 } else { 1 };
        let beaten = |seat: usize| RoundResult::Won(1 - seat as u8);
        if !close && ends[first].end == End::Quit {
            return beaten(first);
        }
        let first_loses = if close { RoundResult::Void } else { beaten(first) };
        let lower = |x: Micros, y: Micros| match x.cmp(&y) {
            core::cmp::Ordering::Less => RoundResult::Won(0),
            core::cmp::Ordering::Greater => RoundResult::Won(1),
            core::cmp::Ordering::Equal => RoundResult::Void,
        };
        match self {
            Format::LastStanding | Format::Duel => first_loses,
            Format::Race | Format::DigRace => match (a.end == End::Goal, b.end == End::Goal) {
                (true, true) => lower(a.time, b.time),
                (true, false) => RoundResult::Won(0),
                (false, true) => RoundResult::Won(1),
                (false, false) => first_loses,
            },
            Format::Clash if close && (a.end == End::Quit || b.end == End::Quit) => RoundResult::Void,
            Format::Clash => match a.score.cmp(&b.score) {
                core::cmp::Ordering::Greater => RoundResult::Won(0),
                core::cmp::Ordering::Less => RoundResult::Won(1),
                core::cmp::Ordering::Equal => RoundResult::Void,
            },
        }
    }
}

/// A seat's part of a versus round: kept in its replay's header, so the replay plays the round back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersusStart {
    pub format: Format,
    pub seat: u8,
    pub match_seed: u64,
    pub round: u16,
    pub rules: DuelRules,
}

impl VersusStart {
    /// Format u8, seat u8, match seed u64, round varint, then the rules (17.2).
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        out.push(self.format as u8);
        out.push(self.seat);
        put_u64(out, self.match_seed);
        put_varint(out, self.round as u64);
        self.rules.encode(out);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Option<VersusStart> {
        let format = Format::from_index(r.u8()?)?;
        let seat = r.u8()?;
        if seat > 1 {
            return None;
        }
        let match_seed = r.u64()?;
        let round = r.varint16()?;
        let rules = DuelRules::decode(r)?;
        Some(VersusStart { format, seat, match_seed, round, rules })
    }
}

/// An attack as it crosses: the sender's number for it (0, 1, 2 ... each round), its rows, and the sender's match
/// time when it was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attack {
    pub number: u32,
    pub rows: u8,
    pub t: Micros,
}

/// How a seat's run ended, read from its replay: the end, when on its match clock (`at`, the replay's end time), its
/// play time, score and lines, and the rubble left in a dig race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatEnd {
    pub end: End,
    pub at: Micros,
    pub time: Micros,
    pub score: u64,
    pub lines: u32,
    pub rubble_left: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundResult {
    Won(u8),
    Void,
}

/// The round's seed: a PCG32 draw from the match seed on the round's own stream (17.3).
pub fn round_seed(match_seed: u64, round: u16) -> u64 {
    let mut r = Rng::new(match_seed, ROUND_STREAM + round as u64);
    ((r.next_u32() as u64) << 32) | r.next_u32() as u64
}

/// The hole column of attack `number` as it enters seat `seat`'s field in the round of `seed` (17.3).
pub fn hole_of(seed: u64, seat: u8, number: u32) -> u8 {
    Holes::new(seed, seat).at(number)
}

/// A seat's hole columns in order: the first from all ten, each next from the nine others than the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Holes {
    seed: u64,
    seat: u8,
    rng: Rng,
    /// The column of attack `next - 1`.
    last: Option<u8>,
    next: u32,
}

impl Holes {
    pub(crate) fn new(seed: u64, seat: u8) -> Holes {
        Holes { seed, seat, rng: Rng::new(seed, HOLE_STREAM + seat as u64), last: None, next: 0 }
    }

    pub(crate) fn at(&mut self, number: u32) -> u8 {
        if number.saturating_add(1) < self.next {
            *self = Holes::new(self.seed, self.seat);
        }
        while self.next <= number {
            let cols = COLS as u32;
            let h = match self.last {
                None => self.rng.below(cols) as u8,
                Some(l) => {
                    let h = self.rng.below(cols - 1) as u8;
                    if h >= l {
                        h + 1
                    } else {
                        h
                    }
                }
            };
            self.last = Some(h);
            self.next += 1;
        }
        self.last.unwrap_or(0)
    }
}

/// Rubble waiting in a seat's queue: what is left of one attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Waiting {
    number: u32,
    rows: u8,
    hole: u8,
    arrived: Micros,
}

/// A seat's versus state in its session (17.3): the hole stream, the queue of rubble waiting, the attacks sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SeatRun {
    pub start: VersusStart,
    holes: Holes,
    queue: VecDeque<Waiting>,
    pub sent: Vec<Attack>,
}

impl SeatRun {
    /// The seat's state in the round of `seed` (the session's own seed, the round's).
    pub(crate) fn new(start: VersusStart, seed: u64) -> SeatRun {
        SeatRun { start, holes: Holes::new(seed, start.seat), queue: VecDeque::new(), sent: Vec::new() }
    }

    /// The hole of the other seat's attack `number` in this seat's field.
    pub(crate) fn hole(&mut self, number: u32) -> u8 {
        self.holes.at(number)
    }

    /// An attack arrived at `t`: it waits.
    pub(crate) fn arrive(&mut self, t: Micros, number: u32, rows: u8, hole: u8) {
        self.queue.push_back(Waiting { number, rows, hole, arrived: t });
    }

    /// Rows waiting.
    pub(crate) fn waiting(&self) -> u32 {
        self.queue.iter().map(|w| w.rows as u32).sum()
    }

    /// A lock at `t` (17.3): a clear cancels rubble waiting, oldest first, and sends the rest of its attack; a lock
    /// that clears nothing lets in rubble that has waited its telegraph, oldest first, at most `cap` rows, the oldest
    /// highest.
    pub(crate) fn on_lock(&mut self, t: Micros, r: &LockReport, fx: &mut Vec<Effect>) {
        if !self.start.format.trades_rubble() {
            return;
        }
        if r.lines > 0 {
            let mut attack = score::attack(r);
            while attack > 0 {
                let Some(w) = self.queue.front_mut() else { break };
                let cancel = attack.min(w.rows as u32);
                w.rows -= cancel as u8;
                attack -= cancel;
                if w.rows == 0 {
                    self.queue.pop_front();
                }
            }
            if attack > 0 {
                let number = self.sent.len() as u32;
                self.sent.push(Attack { number, rows: attack.min(u8::MAX as u32) as u8, t });
            }
            return;
        }
        let telegraph = self.start.rules.telegraph();
        let mut room = self.start.rules.cap;
        let mut rows = Vec::new();
        while room > 0 {
            let Some(w) = self.queue.front_mut() else { break };
            if w.arrived.saturating_add(telegraph) > t {
                break;
            }
            let n = room.min(w.rows);
            rows.extend(core::iter::repeat_n(w.hole, n as usize));
            w.rows -= n;
            room -= n;
            if w.rows == 0 {
                self.queue.pop_front();
            }
        }
        if !rows.is_empty() {
            // (`add_garbage` takes the lowest first: the oldest, pushed in first, ends highest)
            rows.reverse();
            fx.push(Effect::Garbage(rows));
        }
    }
}

/// The round's result by the lost-peer policy (17.3): `lost` dropped; `other` the end of the seat left, if it had
/// one before the loss.
pub fn lost_peer_result(rules: &DuelRules, lost: u8, other: Option<SeatEnd>) -> RoundResult {
    match rules.lost_peer {
        LostPeer::VoidUnlessToppedOut if other.is_some_and(|e| e.end == End::ToppedOut) => RoundResult::Won(lost),
        LostPeer::VoidUnlessToppedOut => RoundResult::Void,
        LostPeer::Forfeit => RoundResult::Won(1 - lost),
    }
}

/// A replay played to its end.
struct Played {
    end: SeatEnd,
    digest_ok: bool,
    sent: Vec<Attack>,
}

fn play(replay: &Replay) -> Option<Played> {
    let mut p = replay.player()?;
    p.advance(replay.header.end_time);
    let s = p.session();
    let o = s.outcome()?;
    let end = SeatEnd {
        end: o.end,
        at: replay.header.end_time,
        time: o.time,
        score: o.score,
        lines: o.lines,
        rubble_left: s.view().hud.rubble_left,
    };
    Some(Played { end, digest_ok: s.game().digest() == replay.header.digest, sent: s.sent().to_vec() })
}

/// How a seat's run ended, from its replay played to its end (None when it does not play).
pub fn seat_end(replay: &Replay) -> Option<SeatEnd> {
    play(replay).map(|p| p.end)
}

/// A match of rounds (17.3): first to `rules.rounds`, a void round played again on the next round's seed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    format: Format,
    variant: u8,
    match_seed: u64,
    rules: DuelRules,
    results: Vec<RoundResult>,
    wins: [u8; 2],
}

impl Match {
    pub fn new(format: Format, variant: u8, match_seed: u64, rules: DuelRules) -> Match {
        Match { format, variant: format.variant(variant), match_seed, rules, results: Vec::new(), wins: [0; 2] }
    }

    pub fn format(&self) -> Format {
        self.format
    }

    pub fn variant(&self) -> u8 {
        self.variant
    }

    pub fn match_seed(&self) -> u64 {
        self.match_seed
    }

    pub fn rules(&self) -> &DuelRules {
        &self.rules
    }

    pub fn results(&self) -> &[RoundResult] {
        &self.results
    }

    /// The next round's number.
    pub fn round(&self) -> u16 {
        self.results.len() as u16
    }

    /// The next round's seed.
    pub fn seed(&self) -> u64 {
        round_seed(self.match_seed, self.round())
    }

    /// Seat `seat`'s start and versus start for the next round, with the player's own settings.
    pub fn start(&self, seat: u8, player: &Settings) -> (Start, VersusStart) {
        let vs = VersusStart {
            format: self.format,
            seat,
            match_seed: self.match_seed,
            round: self.round(),
            rules: self.rules,
        };
        (self.format.start(self.variant, self.seed(), player), vs)
    }

    /// A round's result; nothing once the match is won.
    pub fn record(&mut self, r: RoundResult) {
        if self.winner().is_some() {
            return;
        }
        self.results.push(r);
        if let RoundResult::Won(s) = r {
            self.wins[s.min(1) as usize] += 1;
        }
    }

    pub fn wins(&self) -> [u8; 2] {
        self.wins
    }

    pub fn winner(&self) -> Option<u8> {
        (0..2u8).find(|&s| self.wins[s as usize] >= self.rules.rounds)
    }

    /// The next match: the same format, variant and rules on a new match seed.
    pub fn rematch(&self) -> Match {
        Match::new(self.format, self.variant, round_seed(self.match_seed, u16::MAX), self.rules)
    }
}

/// Why a round or a match is not Verified (17.6). Seats are the receivers' for the attacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The headers do not make one round of one match by these rules.
    Header(&'static str),
    /// A seat's replay does not end on its digest.
    Digest(u8),
    /// An arrival the other seat never sent as numbered: a gap, or an attack it did not send.
    NotSent { seat: u8, number: u32 },
    /// An arrival whose rows are not the rows sent.
    Rows { seat: u8, number: u32 },
    /// An arrival whose hole is not the stream's.
    Hole { seat: u8, number: u32 },
    /// An arrival earlier than its sending by more than the skew.
    Early { seat: u8, number: u32 },
    /// An arrival later than its sending by more than `late_ms`.
    Late { seat: u8, number: u32 },
    /// A sent attack missing at the end of the receiver's arrivals, past its window.
    Missing { seat: u8, number: u32 },
    /// The claimed result is not the replays'.
    Result { claimed: RoundResult, found: RoundResult },
    /// A round decided by the lost-peer policy: its proof is missing.
    LostPeer,
    /// The rounds do not make the match claimed.
    Match(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Verified,
    /// The result may be true, but the replays cannot show it.
    Unverified(Reason),
    /// The replays contradict the claim or each other.
    Mismatch(Reason),
}

/// The first Mismatch, else the first Unverified.
#[derive(Default)]
struct Worst {
    mismatch: Option<Reason>,
    unverified: Option<Reason>,
}

impl Worst {
    fn mismatch(&mut self, r: Reason) {
        self.mismatch.get_or_insert(r);
    }

    fn unverified(&mut self, r: Reason) {
        self.unverified.get_or_insert(r);
    }

    fn take(&mut self, v: Verdict) {
        match v {
            Verdict::Verified => {}
            Verdict::Unverified(r) => self.unverified(r),
            Verdict::Mismatch(r) => self.mismatch(r),
        }
    }

    fn verdict(self) -> Verdict {
        match (self.mismatch, self.unverified) {
            (Some(r), _) => Verdict::Mismatch(r),
            (None, Some(r)) => Verdict::Unverified(r),
            (None, None) => Verdict::Verified,
        }
    }
}

/// The checks of a seat's header against the match's (17.6, 1).
fn header_fault(r: &Replay, vs: &VersusStart, first: &VersusStart, rules: &DuelRules) -> Option<&'static str> {
    let h = &r.header;
    let m = vs.format.mode();
    if !carries_outside(h.engine) {
        Some("an engine before 7")
    } else if (vs.format, vs.match_seed, vs.round) != (first.format, first.match_seed, first.round) {
        Some("another round or match")
    } else if vs.rules != *rules {
        Some("other rules")
    } else if h.seed != round_seed(vs.match_seed, vs.round) {
        Some("not the round's seed")
    } else if h.mode != m || h.variant != vs.format.variant(h.variant) || !h.countdown {
        Some("not the format's start")
    } else if h.settings.rule_set(m, h.engine) == RuleSet::Custom {
        Some("not the standard board")
    } else {
        None
    }
}

/// Verifies a round from both seats' replays, in either order (17.6).
pub fn verify_round(replays: [&Replay; 2], rules: &DuelRules, claimed: RoundResult) -> Verdict {
    let (Some(v0), Some(v1)) = (replays[0].header.versus, replays[1].header.versus) else {
        return Verdict::Mismatch(Reason::Header("no versus start"));
    };
    let (seats, vs) = match (v0.seat, v1.seat) {
        (0, 1) => (replays, [v0, v1]),
        (1, 0) => ([replays[1], replays[0]], [v1, v0]),
        _ => return Verdict::Mismatch(Reason::Header("not seats 0 and 1")),
    };
    for (r, v) in seats.iter().zip(&vs) {
        if let Some(why) = header_fault(r, v, &vs[0], rules) {
            return Verdict::Mismatch(Reason::Header(why));
        }
    }
    if seats[0].header.variant != seats[1].header.variant {
        return Verdict::Mismatch(Reason::Header("another variant"));
    }
    let (Some(p0), Some(p1)) = (play(seats[0]), play(seats[1])) else {
        return Verdict::Mismatch(Reason::Header("a replay does not play"));
    };
    let played = [p0, p1];
    let mut worst = Worst::default();
    for (s, p) in played.iter().enumerate() {
        if !p.digest_ok {
            worst.mismatch(Reason::Digest(s as u8));
        }
    }
    let format = vs[0].format;
    let skew = rules.skew_ms as Micros * MS;
    let late = rules.late_ms as Micros * MS;
    for recv in 0..2usize {
        let seat = recv as u8;
        let arrivals = &seats[recv].outside;
        let sent = &played[1 - recv].sent;
        if !format.trades_rubble() {
            if let Some(a) = arrivals.first() {
                worst.mismatch(Reason::NotSent { seat, number: a.number });
            }
            continue;
        }
        for (i, a) in arrivals.iter().enumerate() {
            let number = a.number;
            let Some(s) = sent.get(i).filter(|s| s.number == number) else {
                worst.mismatch(Reason::NotSent { seat, number });
                break;
            };
            if a.rows != s.rows {
                worst.mismatch(Reason::Rows { seat, number });
            }
            if a.hole != hole_of(seats[recv].header.seed, seat, number) {
                worst.mismatch(Reason::Hole { seat, number });
            }
            if a.t.saturating_add(skew) < s.t {
                worst.mismatch(Reason::Early { seat, number });
            }
            if a.t > s.t.saturating_add(late) {
                worst.unverified(Reason::Late { seat, number });
            }
        }
        let end = played[recv].end.at;
        if let Some(s) = sent.iter().skip(arrivals.len()).find(|s| s.t.saturating_add(late) < end) {
            worst.unverified(Reason::Missing { seat, number: s.number });
        }
    }
    let found = format.decide([played[0].end, played[1].end], rules);
    if found != claimed {
        worst.mismatch(Reason::Result { claimed, found });
    }
    worst.verdict()
}

/// A round as a match keeps it: both seats' replays (one missing when a peer was lost), by seat, and the result
/// claimed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundProof {
    pub replays: [Option<Replay>; 2],
    pub claimed: RoundResult,
}

/// Verifies a match: each round (the worst verdict stands), the rounds in order and of one match, and the claimed
/// winner (None for a match a lost peer abandoned) (17.6).
pub fn verify_match(rounds: &[RoundProof], rules: &DuelRules, claimed: Option<u8>) -> Verdict {
    let mut worst = Worst::default();
    let mut m: Option<Match> = None;
    let mut abandoned = false;
    for (i, proof) in rounds.iter().enumerate() {
        let Some(first) = proof.replays.iter().flatten().next() else {
            return Verdict::Mismatch(Reason::Match("a round without a replay"));
        };
        let Some(vs) = first.header.versus else {
            return Verdict::Mismatch(Reason::Header("no versus start"));
        };
        let mm = m.get_or_insert_with(|| Match::new(vs.format, first.header.variant, vs.match_seed, *rules));
        if abandoned || mm.winner().is_some() {
            return Verdict::Mismatch(Reason::Match("a round after the match ended"));
        }
        if (vs.format, vs.match_seed, vs.round, first.header.variant)
            != (mm.format, mm.match_seed, mm.round(), mm.variant)
        {
            return Verdict::Mismatch(Reason::Match("a round out of order, or of another match"));
        }
        match &proof.replays {
            [Some(a), Some(b)] => worst.take(verify_round([a, b], rules, proof.claimed)),
            [a, b] => {
                // (a lost peer: the seat left's replay alone, and the policy's result)
                let lost = if a.is_none() { 0 } else { 1 };
                let left = a.as_ref().or(b.as_ref()).filter(|r| r.header.versus.is_some_and(|v| v.seat == 1 - lost));
                let Some(left) = left else {
                    return Verdict::Mismatch(Reason::Header("not the seat left"));
                };
                if let Some(why) = header_fault(left, &vs, &vs, rules) {
                    return Verdict::Mismatch(Reason::Header(why));
                }
                if !left.verify() {
                    worst.mismatch(Reason::Digest(1 - lost));
                }
                let found = lost_peer_result(rules, lost, seat_end(left));
                if found != proof.claimed {
                    worst.mismatch(Reason::Result { claimed: proof.claimed, found });
                } else if found != RoundResult::Void {
                    worst.unverified(Reason::LostPeer);
                }
                if i + 1 != rounds.len() {
                    worst.mismatch(Reason::Match("a lost peer before the last round"));
                }
                abandoned = true;
            }
        }
        mm.record(proof.claimed);
    }
    let found = match &m {
        Some(mm) if !abandoned => mm.winner(),
        _ => None,
    };
    if !abandoned && found.is_none() {
        worst.mismatch(Reason::Match("the match is not over"));
    }
    if found != claimed {
        worst.mismatch(Reason::Match("not the claimed winner"));
    }
    worst.verdict()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use game_core::{Piece, Spin};

    const SECOND_: Micros = 1_000 * MS;

    fn lock(lines: u8, combo: u16, t: Micros) -> LockReport {
        LockReport {
            piece: Piece::I,
            at: t,
            lines,
            cleared: 0,
            garbage_cleared: 0,
            spin: Spin::None,
            combo,
            streak: 0,
            streak_bonus: false,
            clean_board: false,
            soft_rows: 0,
            hard_rows: 0,
        }
    }

    fn duel_seat(seat: u8) -> SeatRun {
        let vs = VersusStart { format: Format::Duel, seat, match_seed: 5, round: 0, rules: DuelRules::default() };
        SeatRun::new(vs, round_seed(5, 0))
    }

    fn rubble(fx: &[Effect]) -> Vec<u8> {
        match fx {
            [Effect::Garbage(h)] => h.clone(),
            [] => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rubble_enters_after_its_telegraph_at_a_lock_that_clears_nothing() {
        let mut s = duel_seat(1);
        s.arrive(1_000 * MS, 0, 3, 4);
        let mut fx = Vec::new();
        // (499 ms old: it waits)
        s.on_lock(1_499 * MS, &lock(0, 0, 0), &mut fx);
        assert_eq!(rubble(&fx), []);
        assert_eq!(s.waiting(), 3);
        // (a clear never takes it in; a single sends nothing, and cancels nothing)
        s.on_lock(1_600 * MS, &lock(1, 0, 0), &mut fx);
        assert_eq!((rubble(&fx), s.waiting(), s.sent.len()), (vec![], 3, 0));
        s.on_lock(1_700 * MS, &lock(0, 0, 0), &mut fx);
        assert_eq!(rubble(&fx), [4, 4, 4]);
        assert_eq!(s.waiting(), 0);
    }

    #[test]
    fn at_most_the_cap_enters_at_a_lock_the_oldest_highest() {
        let mut s = duel_seat(0);
        s.arrive(0, 0, 6, 1);
        s.arrive(100 * MS, 1, 6, 2);
        let mut fx = Vec::new();
        s.on_lock(SECOND_, &lock(0, 0, 0), &mut fx);
        // (six of the first, two of the second; the lowest first, so the first attack's rows are highest)
        assert_eq!(rubble(&fx), [2, 2, 1, 1, 1, 1, 1, 1]);
        assert_eq!(s.waiting(), 4);
        fx.clear();
        s.on_lock(SECOND_ + MS, &lock(0, 0, 0), &mut fx);
        assert_eq!(rubble(&fx), [2, 2, 2, 2]);
    }

    #[test]
    fn a_clear_cancels_rubble_waiting_and_sends_the_rest() {
        let mut s = duel_seat(0);
        s.arrive(0, 0, 1, 3);
        s.arrive(0, 1, 2, 5);
        let mut fx = Vec::new();
        // A quad (4): cancels 1 and 2, sends 1.
        s.on_lock(SECOND_, &lock(4, 0, 0), &mut fx);
        assert_eq!((s.waiting(), fx.len()), (0, 0));
        assert_eq!(s.sent, [Attack { number: 0, rows: 1, t: SECOND_ }]);
        // Exactly cancelling: a double (1) against one row waiting sends nothing.
        s.arrive(2 * SECOND_, 0, 1, 7);
        s.on_lock(2 * SECOND_ + MS, &lock(2, 0, 0), &mut fx);
        assert_eq!((s.waiting(), s.sent.len()), (0, 1));
        // A part cancelled: a triple (2) against three rows leaves one, oldest first.
        s.arrive(3 * SECOND_, 1, 3, 8);
        s.on_lock(3 * SECOND_, &lock(3, 0, 0), &mut fx);
        assert_eq!((s.waiting(), s.sent.len()), (1, 1));
        // The next attack takes the next number.
        s.on_lock(4 * SECOND_, &lock(4, 0, 0), &mut fx);
        assert_eq!(s.sent[1], Attack { number: 1, rows: 3, t: 4 * SECOND_ });
    }

    #[test]
    fn a_format_without_trading_sends_and_takes_nothing() {
        let vs = VersusStart { format: Format::Race, seat: 0, match_seed: 5, round: 0, rules: DuelRules::default() };
        let mut s = SeatRun::new(vs, 1);
        let mut fx = Vec::new();
        s.on_lock(SECOND_, &lock(4, 0, 0), &mut fx);
        assert!(s.sent.is_empty() && fx.is_empty());
    }

    #[test]
    fn holes_differ_from_the_one_before_and_are_the_same_from_anywhere() {
        let seed = round_seed(77, 3);
        let mut h = Holes::new(seed, 1);
        let all: Vec<u8> = (0..500).map(|n| h.at(n)).collect();
        assert!(all.windows(2).all(|w| w[0] != w[1]));
        assert!(all.iter().all(|&c| (c as usize) < COLS));
        for c in 0..COLS as u8 {
            assert!(all.contains(&c));
        }
        for n in [0, 1, 7, 499] {
            assert_eq!(hole_of(seed, 1, n), all[n as usize]);
        }
        // (asked out of order, the stream starts again and gives the same)
        assert_eq!(h.at(3), all[3]);
        assert_ne!((0..20).map(|n| hole_of(seed, 0, n)).collect::<Vec<_>>(), all[..20]);
    }

    #[test]
    fn each_round_has_its_own_seed() {
        let seeds: Vec<u64> = (0..64).map(|r| round_seed(9, r)).collect();
        for (i, a) in seeds.iter().enumerate() {
            assert!(seeds[i + 1..].iter().all(|b| b != a));
        }
        assert_ne!(round_seed(9, 0), round_seed(10, 0));
        assert_eq!(round_seed(9, 0), round_seed(9, 0));
    }

    fn end(end: End, at_ms: u64) -> SeatEnd {
        SeatEnd { end, at: at_ms * MS, time: at_ms * MS - SECOND_, score: 0, lines: 0, rubble_left: None }
    }

    #[test]
    fn a_round_is_decided_as_section_17_4_says() {
        let r = DuelRules::default();
        let duel = |a, b| Format::Duel.decide([a, b], &r);
        use End::*;
        use RoundResult::*;
        // The first end loses; within the tie window, void; a stop past it wins.
        assert_eq!(duel(end(ToppedOut, 10_000), end(Quit, 10_101)), Won(1));
        assert_eq!(duel(end(ToppedOut, 10_000), end(ToppedOut, 10_100)), Void);
        assert_eq!(duel(end(ToppedOut, 10_101), end(ToppedOut, 10_000)), Won(0));
        assert_eq!(duel(end(Quit, 9_000), end(Quit, 9_500)), Won(1), "a forfeit");
        // A race: a goal beats no goal, two goals by time, neither as a survival round.
        let race = |a, b| Format::Race.decide([a, b], &r);
        assert_eq!(race(end(Goal, 50_000), end(Quit, 50_101)), Won(0));
        assert_eq!(race(end(Goal, 50_000), end(Goal, 50_030)), Won(0));
        assert_eq!(race(end(Goal, 50_000), end(Goal, 50_000)), Void);
        assert_eq!(race(end(ToppedOut, 50_000), end(Goal, 50_050)), Won(1));
        assert_eq!(race(end(ToppedOut, 40_000), end(Quit, 40_101)), Won(1));
        assert_eq!(race(end(Quit, 20_000), end(Goal, 60_000)), Won(1));
        // A clash by score, a top out keeping its own; a forfeit loses whatever the score.
        let clash = |a: SeatEnd, sa: u64, b: SeatEnd, sb: u64| {
            Format::Clash.decide([SeatEnd { score: sa, ..a }, SeatEnd { score: sb, ..b }], &r)
        };
        assert_eq!(clash(end(TimeUp, 181_000), 900, end(ToppedOut, 60_000), 1_200), Won(1));
        assert_eq!(clash(end(TimeUp, 181_000), 900, end(TimeUp, 181_030), 900), Void);
        assert_eq!(clash(end(Quit, 60_000), 9_000, end(Quit, 60_101), 100), Won(1));
        assert_eq!(clash(end(Quit, 60_000), 9_000, end(TimeUp, 60_050), 100), Void);
        assert!(Format::Clash.stops_on(Quit) && !Format::Clash.stops_on(ToppedOut) && Format::Duel.stops_on(Goal));
    }

    #[test]
    fn a_match_is_first_to_its_rounds_and_a_void_round_is_played_again() {
        let mut m = Match::new(Format::Duel, 0, 42, DuelRules::default());
        assert_eq!((m.round(), m.seed()), (0, round_seed(42, 0)));
        m.record(RoundResult::Won(1));
        m.record(RoundResult::Void);
        assert_eq!((m.round(), m.seed(), m.winner()), (2, round_seed(42, 2), None));
        m.record(RoundResult::Won(0));
        m.record(RoundResult::Won(1));
        assert_eq!((m.wins(), m.winner()), ([1, 2], Some(1)));
        m.record(RoundResult::Won(0));
        assert_eq!(m.results().len(), 4, "nothing after the match is won");
        let next = m.rematch();
        assert_eq!((next.round(), next.wins(), next.format()), (0, [0, 0], Format::Duel));
        assert_ne!(next.match_seed(), m.match_seed());
        let one = Match::new(Format::Race, 9, 1, DuelRules { rounds: 1, ..DuelRules::default() });
        assert_eq!(one.variant(), 2, "the variant held to the mode's");
    }

    #[test]
    fn a_lost_peer_voids_the_round_unless_the_seat_left_had_topped_out() {
        let r = DuelRules::default();
        assert_eq!(lost_peer_result(&r, 1, None), RoundResult::Void);
        assert_eq!(lost_peer_result(&r, 1, Some(end(End::Quit, 9_000))), RoundResult::Void);
        assert_eq!(lost_peer_result(&r, 1, Some(end(End::ToppedOut, 9_000))), RoundResult::Won(1));
        let f = DuelRules { lost_peer: LostPeer::Forfeit, ..r };
        assert_eq!(lost_peer_result(&f, 1, None), RoundResult::Won(0));
    }

    #[test]
    fn the_rules_and_a_versus_start_round_trip_and_refuse_damage() {
        let vs = VersusStart {
            format: Format::LastStanding,
            seat: 1,
            match_seed: 0xfeed_beef_0123_4567,
            round: 300,
            rules: DuelRules {
                telegraph_ms: 0,
                cap: 3,
                rounds: 3,
                lost_peer: LostPeer::Forfeit,
                ..DuelRules::default()
            },
        };
        let mut out = Vec::new();
        vs.encode(&mut out);
        assert_eq!(VersusStart::decode(&mut Reader::new(&out)), Some(vs));
        for cut in 0..out.len() {
            assert_eq!(VersusStart::decode(&mut Reader::new(&out[..cut])), None);
        }
        let mut bad = out.clone();
        bad[1] = 2;
        assert_eq!(VersusStart::decode(&mut Reader::new(&bad)), None, "a third seat");
        let mut bad = out.clone();
        bad[0] = Format::ALL.len() as u8;
        assert_eq!(VersusStart::decode(&mut Reader::new(&bad)), None);
        let n = out.len();
        for (at, v) in [(n - 3, 0), (n - 2, 4), (n - 1, 2)] {
            let mut bad = out.clone();
            bad[at] = v;
            assert_eq!(VersusStart::decode(&mut Reader::new(&bad)), None, "byte {at} as {v}");
        }
    }

    #[test]
    fn a_start_is_the_standard_board_with_the_player_s_own_handling() {
        use crate::settings::SettingId;
        use game_core::ENGINE_VERSION;
        let mut player = Settings::defaults();
        player.set(SettingId::Das, 83);
        player.set(SettingId::Skin, 3);
        player.set(SettingId::LockDelay, 900);
        player.set(SettingId::FieldHeight, 1);
        player.set(SettingId::CarreraGravity, 3);
        player.bindings.bind(crate::settings::PlayAction::HardDrop, 1, 30);
        for f in Format::ALL {
            let st = f.start(1, 7, &player);
            assert_eq!((st.mode, st.seed, st.countdown), (f.mode(), 7, true));
            assert_eq!(st.settings.rule_set(st.mode, ENGINE_VERSION), RuleSet::Standard, "{f:?}");
            assert_eq!((st.settings.get(SettingId::Das), st.settings.get(SettingId::Skin)), (83, 3));
            assert_eq!(st.settings.bindings, player.bindings);
            assert_eq!(st.settings.rules().visible_rows, 22);
        }
        assert_eq!(Format::Duel.start(0, 7, &player).variant, mode(ModeId::Tierra).default_variant);
        assert_eq!(Format::Race.start(0, 7, &player).variant, 0);
    }
}
