//! The two-player bench (DESIGN.md 17.7): two seats' sessions against each other through a modelled channel, bots
//! for players, the flow of 17.5 and the clocks of 17.3, every message encoded and decoded on its way.
//!
//! Test support of the play crate rather than a tool: it needs only the pure crates, runs in every gate's
//! `cargo test`, and is deterministic. The bench keeps one clock of its own (whole milliseconds); each seat's session
//! runs on its own match clock, `origin` behind it, as a device's would.

#![allow(dead_code)]

use std::collections::VecDeque;

use game_core::{Micros, Phase, Rng, MS, SECOND};
use game_handling::Action;
use game_play::replay::Replay;
use game_play::session::{End, Session};
use game_play::settings::{SettingId, Settings};
use game_play::versus::{
    lost_peer_result, seat_end, verify_match, verify_round, DuelRules, Format, Match, RoundProof, RoundResult, Verdict,
};
use game_play::wire::{chunks, EndNote, Gather, Hello, Message, Refusal, Summary, Why, MESSAGE_MAX};

use crate::common::plan;

/// A key every 40 ms, each held 15 ms.
const KEY_EVERY: Micros = 40 * MS;
const KEY_HELD: Micros = 15 * MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotConfig {
    pub seed: u64,
    /// The think before the first key of a piece, drawn from lo..=hi ms.
    pub think_ms: (u32, u32),
    /// Mistakes in 1,000 placements at the round's start, and more each second of play.
    pub mistakes: u32,
    pub panic: u32,
    /// Drops every piece where it enters: no line is ever cleared.
    pub dumb: bool,
}

impl BotConfig {
    pub const fn new(seed: u64) -> BotConfig {
        BotConfig { seed, think_ms: (120, 320), mistakes: 40, panic: 5, dumb: false }
    }
}

/// One seat's player: at each new piece a seeded think, then the plan of `common::plan` (or, by a seeded share,
/// a mistake) as keys on the session's own clock.
struct Bot {
    cfg: BotConfig,
    rng: Rng,
    /// The piece entries seen.
    seen: u32,
    plan_at: Option<Micros>,
    keys: VecDeque<(Micros, Action, bool)>,
}

impl Bot {
    fn new(cfg: BotConfig, salt: u64) -> Bot {
        Bot { cfg, rng: Rng::new(cfg.seed, 0x400 + salt), seen: 0, plan_at: None, keys: VecDeque::new() }
    }

    /// Its next moment on the session's clock.
    fn next(&self) -> Option<Micros> {
        [self.keys.front().map(|k| k.0), self.plan_at].into_iter().flatten().min()
    }

    /// Plays to `ts` on the session's clock.
    fn act(&mut self, s: &mut Session, ts: Micros) {
        loop {
            while let Some(&(t, a, down)) = self.keys.front() {
                if t > ts {
                    break;
                }
                self.keys.pop_front();
                if down {
                    s.press(t, a);
                } else {
                    s.release(t, a);
                }
            }
            s.advance(ts);
            if s.outcome().is_some() {
                return;
            }
            let g = s.game();
            if g.spawns() != self.seen && g.phase() == Phase::Falling {
                self.seen = g.spawns();
                if !self.keys.is_empty() {
                    // (a piece entered before the last one's keys were done: they go)
                    self.keys.clear();
                    s.release_all(ts);
                }
                let (lo, hi) = self.cfg.think_ms;
                self.plan_at = Some(ts + (lo + self.rng.below(hi - lo + 1)) as Micros * MS);
            }
            if self.plan_at.is_none_or(|p| p > ts) {
                return;
            }
            self.plan_at = None;
            let mut keys = self.choose(s, ts);
            if s.game().rules().arcade {
                // (the drop key does not lock there)
                keys.push(Action::SoftDrop);
            }
            for (i, k) in keys.into_iter().enumerate() {
                let at = ts + i as Micros * KEY_EVERY;
                self.keys.push_back((at, k, true));
                self.keys.push_back((at + KEY_HELD, k, false));
            }
        }
    }

    fn choose(&mut self, s: &Session, ts: Micros) -> Vec<Action> {
        if self.cfg.dumb {
            return vec![Action::HardDrop];
        }
        let played = ts.saturating_sub(Session::COUNTDOWN) / SECOND;
        let share = (self.cfg.mistakes as u64 + self.cfg.panic as u64 * played).min(1_000) as u32;
        if self.rng.below(1_000) < share {
            let turns = [None, Some(Action::RotateCw), Some(Action::RotateCcw)];
            let mut keys: Vec<Action> = turns[self.rng.below(3) as usize].into_iter().collect();
            let dx = self.rng.below(11) as i32 - 5;
            let k = if dx < 0 { Action::Left } else { Action::Right };
            keys.extend(std::iter::repeat_n(k, dx.unsigned_abs() as usize));
            keys.push(Action::HardDrop);
            return keys;
        }
        plan(s.game(), ts).unwrap_or_else(|| vec![Action::HardDrop])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelConfig {
    pub seed: u64,
    /// A message's delay is 0..=max_ms, but in bursts.
    pub max_ms: u32,
    /// A burst (3 to 10 messages at 300 to 400 ms) starts at this many messages in 100.
    pub bursts_in_100: u32,
}

/// One direction of the channel: ordered and reliable, delayed by its seeded schedule.
struct Wire {
    rng: Rng,
    cfg: ChannelConfig,
    burst_left: u32,
    last: Micros,
    queue: VecDeque<(Micros, Vec<u8>)>,
    /// From a moment to another, every message waits this much more.
    stall: Option<(Micros, Micros, Micros)>,
}

impl Wire {
    fn new(cfg: ChannelConfig, dir: u64) -> Wire {
        Wire { rng: Rng::new(cfg.seed, 0x500 + dir), cfg, burst_left: 0, last: 0, queue: VecDeque::new(), stall: None }
    }

    fn delay(&mut self) -> Micros {
        let ms = if self.burst_left > 0 {
            self.burst_left -= 1;
            300 + self.rng.below(101)
        } else if self.rng.below(100) < self.cfg.bursts_in_100 {
            self.burst_left = 2 + self.rng.below(8);
            300 + self.rng.below(101)
        } else {
            self.rng.below(self.cfg.max_ms + 1)
        };
        ms as Micros * MS
    }

    fn send(&mut self, now: Micros, m: &Message) {
        let bytes = m.encode();
        assert!(bytes.len() <= MESSAGE_MAX, "{m:?}");
        let stalled = self.stall.filter(|&(from, until, _)| (from..until).contains(&now)).map_or(0, |s| s.2);
        // (never before the one sent before it)
        let at = (now + self.delay() + stalled).max(self.last);
        self.last = at;
        self.queue.push_back((at, bytes));
    }
}

/// A seat drops out at `at` (the bench's clock): nothing more of it arrives, and the other is told `told_after`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dropout {
    pub seat: u8,
    pub at: Micros,
    pub told_after: Micros,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub format: Format,
    pub variant: u8,
    pub match_seed: u64,
    pub rules: DuelRules,
    pub bots: [BotConfig; 2],
    /// The seats that play the Arcade style.
    pub arcade: [bool; 2],
    /// The first match's first rounds, played by one dumb bot on both seats: two runs alike.
    pub alike_rounds: u16,
    pub channel: ChannelConfig,
    pub drop: Option<Dropout>,
    /// A rematch after the first match.
    pub rematch: bool,
    /// A stall of the joiner's messages: from a moment to another on the bench's clock, each waits this much more.
    pub stall: Option<(Micros, Micros, Micros)>,
    /// The bench's clock may not pass this.
    pub limit: Micros,
}

impl Config {
    pub fn new(format: Format, match_seed: u64) -> Config {
        Config {
            format,
            variant: 0,
            match_seed,
            rules: DuelRules::default(),
            bots: [BotConfig::new(11), BotConfig { think_ms: (150, 380), mistakes: 60, ..BotConfig::new(12) }],
            arcade: [false; 2],
            alike_rounds: 0,
            channel: ChannelConfig { seed: match_seed ^ 0xc0ffee, max_ms: 150, bursts_in_100: 3 },
            drop: None,
            rematch: false,
            stall: None,
            limit: 60 * 60 * SECOND,
        }
    }
}

/// One match as each seat holds it.
#[derive(Clone, Debug)]
pub struct MatchLog {
    /// Each seat's rounds: both replays (by seat; one missing past a lost peer) and the result.
    pub rounds: [Vec<RoundProof>; 2],
    /// Each seat's verify_round of each round it finished.
    pub verdicts: [Vec<Verdict>; 2],
    pub winner: [Option<u8>; 2],
    /// Each seat's verify_match of its rounds and its winner.
    pub proof: [Option<Verdict>; 2],
    pub abandoned: bool,
}

impl MatchLog {
    fn new() -> MatchLog {
        MatchLog {
            rounds: [vec![], vec![]],
            verdicts: [vec![], vec![]],
            winner: [None; 2],
            proof: [None, None],
            abandoned: false,
        }
    }
}

#[derive(Debug)]
pub struct Bench {
    pub matches: Vec<MatchLog>,
    pub refused: Option<Refusal>,
    /// Messages sent, each way.
    pub messages: [u32; 2],
    /// The bench's clock at the end.
    pub end: Micros,
}

impl Bench {
    /// Every replay's digest, match by match, round by round, seat by seat (seat 0's copies).
    pub fn digests(&self) -> Vec<u32> {
        let rounds = self.matches.iter().flat_map(|m| m.rounds[0].iter());
        rounds.flat_map(|r| r.replays.iter().flatten().map(|p| p.header.digest)).collect()
    }
}

struct Seat {
    id: u8,
    hello: Hello,
    agreed: bool,
    m: Match,
    match_no: usize,
    /// The round in play: the session, its origin on the bench's clock and its player.
    session: Option<Session>,
    origin: Micros,
    bot: Option<Bot>,
    /// Attacks put on the wire, locks summarized.
    sent: usize,
    pieces: u32,
    end_sent: bool,
    stop_at: Option<Micros>,
    stopped: bool,
    gather: Gather,
    other_replay: Option<Replay>,
    other_summary: Option<Summary>,
    /// The host: ready to send Go, and when the joiner's Ready came. The joiner: when it sent Ready.
    ready: bool,
    ready_in: Option<Micros>,
    ready_out: Micros,
    rematch_out: bool,
    rematch_in: bool,
    /// The match is over for this seat (won, abandoned, or refused).
    over: bool,
    gone: bool,
    lost: bool,
}

struct World {
    cfg: Config,
    now: Micros,
    seats: [Seat; 2],
    /// `wires[s]` carries what seat s sends.
    wires: [Wire; 2],
    logs: Vec<MatchLog>,
    refused: Option<Refusal>,
    messages: [u32; 2],
}

const fn end_of(why: Why) -> End {
    match why {
        Why::ToppedOut => End::ToppedOut,
        Why::Goal => End::Goal,
        Why::TimeUp => End::TimeUp,
        Why::Quit | Why::Stopped => End::Quit,
    }
}

/// Up to the next whole millisecond.
fn ceil_ms(t: Micros) -> Micros {
    t.div_ceil(MS) * MS
}

impl World {
    fn new(cfg: &Config) -> World {
        let seat = |id| Seat {
            id,
            hello: Hello::new(cfg.format, cfg.variant, &cfg.rules),
            agreed: false,
            m: Match::new(cfg.format, cfg.variant, cfg.match_seed, cfg.rules),
            match_no: 0,
            session: None,
            origin: 0,
            bot: None,
            sent: 0,
            pieces: 0,
            end_sent: false,
            stop_at: None,
            stopped: false,
            gather: Gather::new(),
            other_replay: None,
            other_summary: None,
            ready: false,
            ready_in: None,
            ready_out: 0,
            rematch_out: false,
            rematch_in: false,
            over: false,
            gone: false,
            lost: false,
        };
        World {
            cfg: cfg.clone(),
            now: 0,
            seats: [seat(0), seat(1)],
            wires: [Wire::new(cfg.channel, 0), Wire { stall: cfg.stall, ..Wire::new(cfg.channel, 1) }],
            logs: vec![MatchLog::new()],
            refused: None,
            messages: [0; 2],
        }
    }

    fn send(&mut self, from: usize, m: &Message) {
        if self.seats[from].gone {
            return;
        }
        self.messages[from] += 1;
        self.wires[from].send(self.now, m);
    }

    fn log(&mut self, s: usize) -> &mut MatchLog {
        let n = self.seats[s].match_no;
        while self.logs.len() <= n {
            self.logs.push(MatchLog::new());
        }
        &mut self.logs[n]
    }

    /// The seat's player for this round.
    fn bot_config(&self, s: usize) -> BotConfig {
        let seat = &self.seats[s];
        if seat.match_no == 0 && seat.m.round() < self.cfg.alike_rounds {
            BotConfig { seed: 7, think_ms: (200, 200), mistakes: 0, panic: 0, dumb: true }
        } else {
            self.cfg.bots[s]
        }
    }

    fn start_round(&mut self, s: usize, origin: Micros) {
        let cfg = self.bot_config(s);
        let mut settings = Settings::defaults();
        settings.set(SettingId::ControlStyle, self.cfg.arcade[s] as u32);
        let seat = &mut self.seats[s];
        let (start, vs) = seat.m.start(seat.id, &settings);
        assert_eq!(start.seed, seat.m.seed());
        seat.session = Some(Session::versus(start, vs));
        seat.origin = origin;
        seat.bot = Some(Bot::new(cfg, seat.match_no as u64 * 1_000 + seat.m.round() as u64));
    }

    /// The host sends Go once it is ready and the joiner's Ready has come.
    fn try_go(&mut self) {
        let host = &self.seats[0];
        let (Some(ready_in), true, false) = (host.ready_in, host.ready, host.over) else { return };
        let go = Message::Go {
            match_seed: host.m.match_seed(),
            round: host.m.round(),
            held_ms: ((self.now - ready_in) / MS) as u32,
        };
        self.send(0, &go);
        self.seats[0].ready = false;
        self.seats[0].ready_in = None;
        self.start_round(0, self.now);
    }

    /// The seat is ready for the next round: the joiner says so, the host waits for it.
    fn next_round(&mut self, s: usize) {
        if s == 1 {
            self.seats[1].ready_out = self.now;
            self.send(1, &Message::Ready);
        } else {
            self.seats[0].ready = true;
            self.try_go();
        }
    }

    fn deliver(&mut self, to: usize, bytes: &[u8]) {
        let m = Message::decode(bytes).expect("every message decodes");
        assert_eq!(m.encode(), bytes, "and encodes back the same");
        if self.seats[to].gone || (self.seats[to].over && !matches!(m, Message::Rematch)) {
            return;
        }
        let now = self.now;
        let rules = self.cfg.rules;
        let format = self.cfg.format;
        match m {
            Message::Hello(h) => match self.seats[to].hello.agree(&h) {
                Ok(()) => {
                    self.seats[to].agreed = true;
                    self.next_round(to);
                }
                Err(r) => {
                    self.refused = Some(r);
                    self.seats[to].over = true;
                }
            },
            Message::Ready => {
                assert_eq!(to, 0, "only the host takes a Ready");
                self.seats[0].ready_in = Some(now);
                self.try_go();
            }
            Message::Go { match_seed, round, held_ms } => {
                let j = &self.seats[1];
                assert_eq!((match_seed, round), (j.m.match_seed(), j.m.round()), "one match, one round");
                // (17.3: Go's arrival less half the round trip of the Ready)
                let trip = (now - j.ready_out).saturating_sub(held_ms as Micros * MS);
                let origin = now - trip / 2 / MS * MS;
                self.start_round(1, origin);
            }
            Message::Attack(a) => {
                let seat = &mut self.seats[to];
                if let Some(s) = seat.session.as_mut().filter(|s| s.outcome().is_none()) {
                    s.receive(now - seat.origin, a.number, a.rows);
                }
            }
            Message::Summary(sm) => self.seats[to].other_summary = Some(sm),
            Message::End(e) => {
                let seat = &mut self.seats[to];
                if let Some(s) = seat.session.as_ref().filter(|s| s.outcome().is_none()) {
                    if format.stops_on(end_of(e.why)) {
                        let ts = now - seat.origin;
                        seat.stop_at = Some(rules.stop_at(e.t).max(ts).max(s.now()));
                    }
                }
            }
            Message::Chunk(c) => {
                let seat = &mut self.seats[to];
                if let Some(bytes) = seat.gather.add(&c).expect("chunks in order") {
                    seat.other_replay = Some(Replay::decode(&bytes).expect("the other's replay decodes"));
                }
            }
            Message::Rematch => {
                self.seats[to].rematch_in = true;
                self.try_rematch(to);
            }
        }
    }

    fn try_rematch(&mut self, s: usize) {
        let seat = &mut self.seats[s];
        if !(seat.rematch_in && seat.rematch_out) {
            return;
        }
        seat.m = seat.m.rematch();
        seat.match_no += 1;
        seat.over = false;
        seat.rematch_in = false;
        seat.rematch_out = false;
        self.log(s);
        self.next_round(s);
    }

    /// The seat plays to the bench's clock and says what happened.
    fn act(&mut self, s: usize) {
        if self.seats[s].gone {
            return;
        }
        let now = self.now;
        let mut out = Vec::new();
        {
            let seat = &mut self.seats[s];
            let Some(sess) = seat.session.as_mut() else { return };
            let ts = now - seat.origin;
            if let Some(st) = seat.stop_at.filter(|&st| st <= ts && sess.outcome().is_none()) {
                sess.quit(st);
                seat.stopped = true;
            }
            if sess.outcome().is_none() {
                seat.bot.as_mut().expect("a player").act(sess, ts);
            }
            for a in &sess.sent()[seat.sent..] {
                out.push(Message::Attack(*a));
            }
            seat.sent = sess.sent().len();
            if sess.stats().pieces != seat.pieces {
                seat.pieces = sess.stats().pieces;
                let height = sess.game().board().height();
                let (waiting, lines, score) = (sess.waiting(), sess.stats().lines, sess.stats().score);
                out.push(Message::Summary(Summary { height, waiting, lines, score }));
            }
            if let (Some(o), false) = (sess.outcome(), seat.end_sent) {
                seat.end_sent = true;
                let h = &sess.replay().header;
                out.push(Message::End(EndNote { why: Why::of(o.end, seat.stopped), digest: h.digest, t: h.end_time }));
                let mut bytes = Vec::new();
                sess.replay().encode(&mut bytes);
                out.extend(chunks(&bytes).expect("a replay in chunks").into_iter().map(Message::Chunk));
            }
        }
        for m in &out {
            self.send(s, m);
        }
        self.finish_round(s);
    }

    /// With its own run over and the other's replay in hand, the seat decides and verifies the round.
    fn finish_round(&mut self, s: usize) {
        let rules = self.cfg.rules;
        let format = self.cfg.format;
        let seat = &mut self.seats[s];
        let own = match &seat.session {
            Some(sess) if sess.outcome().is_some() && seat.other_replay.is_some() => sess.replay().clone(),
            _ => return,
        };
        let other = seat.other_replay.take().expect("in hand");
        let mut replays = [Some(own.clone()), Some(other.clone())];
        if s == 1 {
            replays.swap(0, 1);
        }
        let (Some(a), Some(b)) = (&replays[0], &replays[1]) else { unreachable!() };
        let ends = [seat_end(a).expect("plays"), seat_end(b).expect("plays")];
        let result = format.decide(ends, &rules);
        let verdict = verify_round([a, b], &rules, result);
        seat.m.record(result);
        seat.session = None;
        seat.bot = None;
        seat.sent = 0;
        seat.pieces = 0;
        seat.end_sent = false;
        seat.stop_at = None;
        seat.stopped = false;
        let winner = seat.m.winner();
        let log = self.log(s);
        log.rounds[s].push(RoundProof { replays, claimed: result });
        log.verdicts[s].push(verdict);
        match winner {
            Some(w) => self.match_over(s, Some(w), false),
            None => self.next_round(s),
        }
    }

    fn match_over(&mut self, s: usize, winner: Option<u8>, abandoned: bool) {
        let rules = self.cfg.rules;
        let log = self.log(s);
        log.winner[s] = winner;
        log.abandoned |= abandoned;
        log.proof[s] = Some(verify_match(&log.rounds[s], &rules, winner));
        let seat = &mut self.seats[s];
        seat.over = true;
        if self.cfg.rematch && seat.match_no == 0 && !abandoned {
            seat.rematch_out = true;
            self.send(s, &Message::Rematch);
            self.try_rematch(s);
        }
    }

    /// The seat left learns the other is gone: it stops its run and the round takes the lost-peer policy.
    fn tell_lost(&mut self, s: usize, lost: u8) {
        let rules = self.cfg.rules;
        let now = self.now;
        let seat = &mut self.seats[s];
        seat.lost = true;
        if seat.over {
            return;
        }
        let Some(sess) = seat.session.as_mut() else {
            self.match_over(s, None, true);
            return;
        };
        if sess.outcome().is_none() {
            sess.quit(now - seat.origin);
            seat.stopped = true;
        }
        let own = sess.replay().clone();
        let result = lost_peer_result(&rules, lost, seat_end(&own));
        seat.m.record(result);
        seat.session = None;
        let mut replays = [None, None];
        replays[s] = Some(own);
        self.log(s).rounds[s].push(RoundProof { replays, claimed: result });
        self.match_over(s, None, true);
    }

    fn next_event(&self) -> Option<Micros> {
        let mut c: Vec<Micros> = self.wires.iter().filter_map(|w| w.queue.front().map(|m| m.0)).collect();
        for seat in &self.seats {
            if seat.gone {
                continue;
            }
            let Some(sess) = seat.session.as_ref().filter(|s| s.outcome().is_none()) else { continue };
            let o = seat.origin;
            c.extend(sess.next_deadline().map(|d| o + ceil_ms(d)));
            c.extend(seat.bot.as_ref().and_then(Bot::next).map(|t| o + t));
            c.extend(seat.stop_at.map(|t| o + t));
        }
        if let Some(d) = self.cfg.drop {
            if !self.seats[d.seat as usize].gone {
                c.push(d.at);
            } else if !self.seats[1 - d.seat as usize].lost {
                c.push(d.at + d.told_after);
            }
        }
        c.into_iter().min()
    }

    fn done(&self) -> bool {
        self.seats.iter().all(|s| s.gone || (s.over && !s.rematch_out))
            || self.refused.is_some() && self.wires.iter().all(|w| w.queue.is_empty())
    }
}

/// Runs the bench to the end of its matches.
pub fn run(cfg: &Config) -> Bench {
    let mut w = World::new(cfg);
    for s in 0..2 {
        let h = Message::Hello(w.seats[s].hello);
        w.send(s, &h);
    }
    loop {
        if let Some(d) = w.cfg.drop {
            let (gone, left) = (d.seat as usize, 1 - d.seat as usize);
            if w.now >= d.at && !w.seats[gone].gone {
                w.seats[gone].gone = true;
                // (nothing more of it arrives, what is on its way included)
                w.wires[gone].queue.retain(|m| m.0 < d.at);
            }
            if w.now >= d.at + d.told_after && !w.seats[left].lost {
                w.tell_lost(left, d.seat);
            }
        }
        for from in 0..2 {
            while let Some(&(at, _)) = w.wires[from].queue.front() {
                if at > w.now {
                    break;
                }
                let (_, bytes) = w.wires[from].queue.pop_front().expect("a message");
                w.deliver(1 - from, &bytes);
            }
        }
        for s in 0..2 {
            w.act(s);
        }
        if w.done() {
            break;
        }
        let next = w.next_event().unwrap_or_else(|| panic!("the bench stalled at {} ms", w.now / MS));
        assert!(next <= cfg.limit, "the bench ran past its limit ({} ms)", next / MS);
        w.now = next.max(w.now);
    }
    Bench { matches: w.logs, refused: w.refused, messages: w.messages, end: w.now }
}

/// The round's result as both seats saw it, and that they agree on everything.
pub fn agreed(m: &MatchLog) -> (&[RoundProof], Option<u8>) {
    assert_eq!(m.rounds[0], m.rounds[1], "both seats hold the same rounds");
    assert_eq!(m.winner[0], m.winner[1]);
    (&m.rounds[0], m.winner[0])
}

/// The rounds' results.
pub fn results(rounds: &[RoundProof]) -> Vec<RoundResult> {
    rounds.iter().map(|r| r.claimed).collect()
}
