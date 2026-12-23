//! Versus (DESIGN.md 17): a seat's queue of rubble in a session, played back from its replay alone, and its own
//! finesse; and two seats against each other on the bench (tests/bench), every format to a verified match, the
//! clocks, a lost peer, a rematch, and each kind of tampering caught.

mod bench;
mod common;

use bench::{agreed, run, BotConfig, Config, Dropout};
use common::*;
use game_core::{Micros, Phase, MS, SECOND};
use game_handling::Action;
use game_play::finesse::Finesse;
use game_play::replay::Replay;
use game_play::session::{End, Session, Start};
use game_play::settings::{SettingId, Settings};
use game_play::versus::{
    hole_of, round_seed, seat_end, verify_match, verify_round, Attack, DuelRules, Format, LostPeer, Reason,
    RoundResult, Verdict, VersusStart,
};

const MATCH: u64 = 0x2026_1221;

/// Seat `seat`'s Duel run of round 0 of MATCH by `rules`, with `set` on its settings.
fn duel(seat: u8, rules: DuelRules, set: &[(SettingId, u32)]) -> Session {
    let mut start: Start = Format::Duel.start(0, round_seed(MATCH, 0), &Settings::defaults());
    for &(id, v) in set {
        start.settings.set(id, v);
    }
    Session::versus(start, VersusStart { format: Format::Duel, seat, match_seed: MATCH, round: 0, rules })
}

/// The run's replay, through its bytes, plays back to the same game.
fn plays_back(s: &Session) -> Replay {
    let r = s.replay().clone();
    let mut bytes = Vec::new();
    r.encode(&mut bytes);
    assert_eq!(Replay::decode(&bytes).as_ref(), Some(&r));
    let mut p = r.player().expect("plays");
    p.advance(r.header.end_time);
    assert_eq!(p.session().game().digest(), s.game().digest());
    assert_eq!(p.session().sent(), s.sent(), "and sends what it sent");
    assert!(r.verify());
    r
}

/// A seat judges its own locks' finesse, as every mode does (DESIGN.md 7.14): nothing of it is sent, and nothing of
/// it is in a round's proof, its replay, which plays back to the same count and the same game.
#[test]
fn a_seat_judges_its_own_locks_and_sends_none_of_it() {
    let mut s = duel(0, DuelRules::default(), &[]);
    assert_eq!(s.stats().finesse, Some(Finesse::default()));
    // A straight drop where the piece enters, the fewest; then two taps that take each other back, and the drop.
    tap(&mut s, 1_200 * MS, &[Action::HardDrop]);
    let t = 2 * SECOND;
    s.advance(t);
    tap(&mut s, t, &[Action::Left]);
    tap(&mut s, t + 10 * MS, &[Action::Right]);
    tap(&mut s, t + 20 * MS, &[Action::HardDrop]);
    let counted = Some(Finesse { judged: 2, faults: 1 });
    assert_eq!(s.stats().finesse, counted);
    s.quit(3 * SECOND);
    let r = plays_back(&s);
    let mut p = r.player().expect("plays");
    p.advance(r.header.end_time);
    assert_eq!(p.session().stats().finesse, counted);
}

#[test]
fn rubble_at_the_instant_of_a_lock_plays_back_either_way() {
    // (no telegraph: rubble that arrives by a lock may enter at it)
    let rules = DuelRules { telegraph_ms: 0, ..DuelRules::default() };
    let t = 1_500 * MS;
    for arrives_first in [true, false] {
        let mut s = duel(0, rules, &[]);
        s.advance(t - MS);
        if arrives_first {
            assert!(s.receive(t, 0, 2));
            tap(&mut s, t, &[Action::HardDrop]);
        } else {
            tap(&mut s, t, &[Action::HardDrop]);
            assert!(s.receive(t, 0, 2));
        }
        // Before the lock, it enters at that lock; after it, it waits for the next.
        let entered = if arrives_first { 2 } else { 0 };
        assert_eq!((s.game().board().garbage_rows(), s.waiting()), (entered, 2 - entered as u32));
        tap(&mut s, 2_500 * MS, &[Action::HardDrop]);
        assert_eq!((s.game().board().garbage_rows(), s.waiting()), (2, 0));
        s.quit(3 * SECOND);
        let r = plays_back(&s);
        assert_eq!(r.outside[0].after, if arrives_first { 0 } else { 2 });
        assert_eq!(r.outside[0].hole, hole_of(round_seed(MATCH, 0), 0, 0));
    }
}

#[test]
fn at_most_the_cap_enters_at_a_lock_the_oldest_highest_even_from_the_countdown() {
    let mut s = duel(1, DuelRules::default(), &[]);
    // Two attacks during the countdown: 6 rows, then 6 more.
    assert!(s.receive(500 * MS, 0, 6));
    assert!(s.receive(600 * MS, 1, 6));
    assert_eq!(s.waiting(), 12);
    assert_eq!(s.game().board().garbage_rows(), 0, "nothing enters before a lock");
    tap(&mut s, 1_200 * MS, &[Action::HardDrop]);
    let b = s.game().board();
    assert_eq!((b.garbage_rows(), s.waiting()), (8, 4), "the cap");
    let seed = round_seed(MATCH, 0);
    let (h0, h1) = (hole_of(seed, 1, 0), hole_of(seed, 1, 1));
    assert_ne!(h0, h1);
    // (from the bottom: the two rows of the second attack, then the six of the first, the oldest highest)
    for y in 0..8i8 {
        let hole = if y < 2 { h1 } else { h0 };
        for x in 0..10i8 {
            assert_eq!(b.get(x, y).is_empty(), x == hole as i8, "({x}, {y})");
        }
    }
    s.quit(2 * SECOND);
    plays_back(&s);
}

#[test]
fn rubble_arriving_during_a_clear_waits_for_a_lock_that_clears_nothing() {
    let rules = DuelRules::default();
    let mut s = duel(0, rules, &[(SettingId::ClearDelay, 300)]);
    let mut t = 1_000 * MS;
    let mut last_spawn = u32::MAX;
    let mut arrived = None;
    let mut entered_at = None;
    while t < 120 * SECOND && entered_at.is_none() && s.outcome().is_none() {
        s.advance(t);
        // (eight rows: more than the bot's clears could cancel before some enter)
        if arrived.is_none() && s.game().phase() == Phase::Clearing {
            assert!(s.receive(t, 0, 8));
            arrived = Some(t);
        }
        if arrived.is_some() && s.game().board().garbage_rows() > 0 {
            entered_at = Some(t);
            assert!(s.game().board().garbage_rows() as u32 + s.waiting() <= 8);
        }
        let g = s.game();
        if g.spawns() != last_spawn && g.phase() == Phase::Falling {
            last_spawn = g.spawns();
            if let Some(keys) = plan(g, t) {
                tap(&mut s, t, &keys);
            }
        }
        if arrived.is_some_and(|a| a == t) {
            // (the clear goes on; the rows wait)
            assert_eq!((s.game().board().garbage_rows(), s.waiting()), (0, 8));
        }
        t += 10 * MS;
    }
    let (a, e) = (arrived.expect("a clear came"), entered_at.expect("the rows went in"));
    assert!(e >= a + rules.telegraph_ms as Micros * MS, "not before their telegraph");
    s.quit(t);
    plays_back(&s);
}

#[test]
fn a_clear_cancels_rubble_waiting_exactly_and_sends_nothing() {
    // A run of the bot, then the same keys again with the first attack's rows arriving just before it: the clear
    // cancels them, nothing enters, and every attack after it is the first run's, numbered one less.
    let mut first = duel(0, DuelRules::default(), &[]);
    let end = 60 * SECOND;
    bot_play(&mut first, 1_000 * MS, end, 250 * MS);
    first.quit(end);
    let sent = first.sent().to_vec();
    assert!(sent.len() >= 2, "the bot sends attacks: {sent:?}");
    let Attack { t: at, rows, .. } = sent[0];
    let arrival = at - at % MS - MS;
    let keys = first.replay().events.clone();
    let mut second = duel(0, DuelRules::default(), &[]);
    let mut done = false;
    for e in keys {
        if !done && e.t >= arrival {
            assert!(second.receive(arrival, 0, rows));
            done = true;
        }
        if e.down {
            second.press(e.t, e.action);
        } else {
            second.release(e.t, e.action);
        }
        if e.t > at && done {
            assert_eq!(second.waiting(), 0, "cancelled to the row");
        }
    }
    second.quit(end);
    let renumbered: Vec<Attack> =
        sent[1..].iter().enumerate().map(|(i, a)| Attack { number: i as u32, ..*a }).collect();
    assert_eq!(second.sent(), &renumbered[..]);
    assert_eq!(second.game().digest(), first.game().digest(), "the rubble never entered");
    plays_back(&second);
}

#[test]
fn a_run_played_alone_takes_no_attack_and_a_versus_run_no_rubble_at_once() {
    let mut alone = Session::new(start(game_play::modes::ModeId::Tierra, 0, 5, &[]));
    assert!(!alone.receive(500 * MS, 0, 2));
    assert!(alone.sent().is_empty() && alone.versus_start().is_none());
    let mut s = duel(0, DuelRules::default(), &[]);
    assert!(!s.add_rubble(500 * MS, 2, 3));
    assert!(!s.receive(500 * MS, 0, 0));
    assert!(!s.receive(500 * MS, 0, 41));
    let race = Format::Race.start(0, 9, &Settings::defaults());
    let vs = VersusStart { format: Format::Race, seat: 0, match_seed: 9, round: 0, rules: DuelRules::default() };
    let mut r = Session::versus(race, vs);
    assert!(!r.receive(500 * MS, 0, 2), "a race trades no rubble");
    assert_eq!(r.versus_start(), Some(&vs));
    // A versus run is never suspended, and enters no record.
    s.quit(SECOND);
    assert!(Session::decode(&s.encode()).is_none());
    assert!(!s.outcome().unwrap().ranked);
}

/// A full match of `format` on the bench: both seats agree, every round and the match verify.
fn full_match(format: Format, match_seed: u64) -> bench::Bench {
    proved(&Config::new(format, match_seed))
}

fn proved(cfg: &Config) -> bench::Bench {
    let (format, match_seed) = (cfg.format, cfg.match_seed);
    let b = run(cfg);
    assert_eq!(b.matches.len(), 1);
    let m = &b.matches[0];
    let (rounds, winner) = agreed(m);
    let winner = winner.expect("a winner");
    let rules = DuelRules::default();
    assert_eq!(rounds.iter().filter(|r| r.claimed == RoundResult::Won(winner)).count(), rules.rounds as usize);
    for s in 0..2 {
        assert!(m.verdicts[s].iter().all(|v| *v == Verdict::Verified), "{format:?}: {:?}", m.verdicts[s]);
        assert_eq!(m.proof[s], Some(Verdict::Verified), "{format:?}");
    }
    for (i, r) in rounds.iter().enumerate() {
        let [Some(a), Some(b)] = &r.replays else { panic!("both replays") };
        for (seat, p) in [a, b].into_iter().enumerate() {
            let vs = p.header.versus.expect("a versus start");
            assert_eq!((vs.format, vs.seat, vs.round, vs.match_seed), (format, seat as u8, i as u16, match_seed));
            assert_eq!(p.header.seed, round_seed(match_seed, i as u16));
        }
        let arrivals = a.outside.len() + b.outside.len();
        assert_eq!(arrivals > 0, format.trades_rubble(), "{format:?} round {i}: {arrivals} arrivals");
    }
    b
}

#[test]
fn a_full_race() {
    let b = full_match(Format::Race, 1);
    let ends: Vec<End> =
        b.matches[0].rounds[0].iter().map(|r| seat_end(r.replays[0].as_ref().unwrap()).unwrap().end).collect();
    assert!(ends.contains(&End::Goal));
}

#[test]
fn a_full_clash() {
    let b = full_match(Format::Clash, 2);
    for r in &b.matches[0].rounds[0] {
        for p in r.replays.iter().flatten() {
            let e = seat_end(p).unwrap();
            assert!(matches!(e.end, End::TimeUp | End::ToppedOut), "each plays its own candle: {e:?}");
        }
    }
}

#[test]
fn a_full_dig_race() {
    full_match(Format::DigRace, 3);
}

#[test]
fn a_full_last_standing() {
    full_match(Format::LastStanding, 4);
}

#[test]
fn a_full_duel() {
    full_match(Format::Duel, 5);
}

/// Each seat plays its own style: a Duel of the two, either seat's, is proved like any other.
#[test]
fn a_full_duel_of_the_two_styles() {
    for arcade in [[false, true], [true, false]] {
        let b = proved(&Config { arcade, ..Config::new(Format::Duel, 12) });
        for r in &b.matches[0].rounds[0] {
            for (p, arcade) in r.replays.iter().flatten().zip(arcade) {
                assert_eq!(p.header.settings.arcade(), arcade);
                let end = seat_end(p).unwrap();
                assert!(end.lines > 0, "{end:?}");
            }
        }
    }
}

#[test]
fn the_bench_is_deterministic() {
    let cfg = Config::new(Format::Duel, 6);
    let (a, b) = (run(&cfg), run(&cfg));
    assert_eq!(a.digests(), b.digests());
    assert_eq!((a.messages, a.end), (b.messages, b.end));
    assert_eq!(a.matches[0].rounds, b.matches[0].rounds);
    // Another channel schedule is another match.
    let mut other = cfg.clone();
    other.channel.seed += 1;
    assert_ne!(run(&other).digests(), a.digests());
}

#[test]
fn two_runs_alike_top_out_together_and_the_round_is_played_again() {
    let mut cfg = Config::new(Format::Duel, 7);
    cfg.alike_rounds = 1;
    let b = run(&cfg);
    let (rounds, winner) = agreed(&b.matches[0]);
    assert!(winner.is_some());
    assert_eq!(rounds[0].claimed, RoundResult::Void);
    let [Some(a), Some(c)] = &rounds[0].replays else { panic!() };
    let (ea, ec) = (seat_end(a).unwrap(), seat_end(c).unwrap());
    assert_eq!((ea.end, ec.end), (End::ToppedOut, End::ToppedOut));
    assert_eq!(ea.at, ec.at, "the same run on both seats");
    assert!(a.outside.is_empty() && c.outside.is_empty(), "nothing cleared, nothing sent");
    // The next round is a new seed, and the match goes on to its winner.
    let next = rounds[1].replays[0].as_ref().unwrap();
    assert_eq!(next.header.seed, round_seed(7, 1));
    assert_ne!(next.header.seed, a.header.seed);
    assert!(b.matches[0].proof.iter().all(|p| *p == Some(Verdict::Verified)));
}

#[test]
fn a_lost_peer_voids_the_round_or_forfeits_it() {
    for policy in [LostPeer::VoidUnlessToppedOut, LostPeer::Forfeit] {
        let mut cfg = Config::new(Format::Duel, 8);
        cfg.rules.lost_peer = policy;
        cfg.drop = Some(Dropout { seat: 1, at: 9 * SECOND, told_after: 1_500 * MS });
        let b = run(&cfg);
        let m = &b.matches[0];
        assert!(m.abandoned);
        assert_eq!(m.winner[0], None, "a lost peer ends the match with no winner");
        let last = m.rounds[0].last().expect("the round in play");
        assert!(last.replays[1].is_none() && last.replays[0].is_some());
        let left = seat_end(last.replays[0].as_ref().unwrap()).unwrap();
        assert_eq!(left.end, End::Quit, "the seat left stopped");
        match policy {
            LostPeer::VoidUnlessToppedOut => {
                assert_eq!(last.claimed, RoundResult::Void);
                assert_eq!(m.proof[0], Some(Verdict::Verified), "a void round needs nothing more");
            }
            LostPeer::Forfeit => {
                assert_eq!(last.claimed, RoundResult::Won(0));
                assert_eq!(m.proof[0], Some(Verdict::Unverified(Reason::LostPeer)));
            }
        }
        // (and a claim the policy does not give is a mismatch)
        let mut forged = m.rounds[0].clone();
        forged.last_mut().unwrap().claimed = RoundResult::Won(1);
        assert!(matches!(verify_match(&forged, &cfg.rules, None), Verdict::Mismatch(Reason::Result { .. })));
    }
}

#[test]
fn a_rematch_is_a_new_match_on_a_new_seed() {
    let mut cfg = Config::new(Format::Race, 9);
    cfg.rules.rounds = 1;
    cfg.rematch = true;
    let b = run(&cfg);
    assert_eq!(b.matches.len(), 2);
    let seeds: Vec<u64> = b.matches.iter().map(|m| agreed(m).0[0].replays[0].as_ref().unwrap().header.seed).collect();
    let second = round_seed(9, u16::MAX);
    assert_eq!(seeds, [round_seed(9, 0), round_seed(second, 0)]);
    for m in &b.matches {
        assert!(agreed(m).1.is_some());
        assert_eq!(m.proof, [Some(Verdict::Verified), Some(Verdict::Verified)]);
    }
}

/// Plays a tampered replay again and writes the end and digest it reaches, as a cheat would.
fn reseal(r: &mut Replay) {
    let mut p = r.player().expect("plays");
    p.advance(r.header.end_time);
    let h = &p.session().replay().header;
    (r.header.end_time, r.header.digest) = (h.end_time, h.digest);
}

/// The key events before `t`, for an outside event moved to `t`.
fn after_at(r: &Replay, t: Micros) -> u32 {
    r.events.iter().take_while(|e| e.t <= t).count() as u32
}

#[test]
fn each_tampering_is_caught() {
    let rules = DuelRules::default();
    let b = run(&Config::new(Format::Duel, 10));
    let (rounds, winner) = agreed(&b.matches[0]);
    // A round where seat 0 took at least two attacks, the first sent after a second of play.
    let round = rounds
        .iter()
        .find(|r| {
            let [Some(a), Some(_)] = &r.replays else { return false };
            a.outside.len() >= 2 && a.outside[0].t > 2 * SECOND
        })
        .expect("a round with attacks");
    let [Some(r0), Some(r1)] = round.replays.clone() else { unreachable!() };
    let claimed = round.claimed;
    assert_eq!(verify_round([&r0, &r1], &rules, claimed), Verdict::Verified);
    assert_eq!(verify_round([&r1, &r0], &rules, claimed), Verdict::Verified, "in either order");
    let mut p1 = r1.player().unwrap();
    p1.advance(r1.header.end_time);
    let sent = p1.session().sent().to_vec();
    let check = |r: Replay| verify_round([&r, &r1], &rules, claimed);

    // A dropped attack: the next arrival's number is one never sent in its place.
    let mut t = r0.clone();
    t.outside.remove(0);
    reseal(&mut t);
    assert!(matches!(check(t), Verdict::Mismatch(Reason::NotSent { seat: 0, number: 1 })));
    // Changed rows.
    let mut t = r0.clone();
    t.outside[0].rows += 1;
    reseal(&mut t);
    assert!(matches!(check(t), Verdict::Mismatch(Reason::Rows { seat: 0, number: 0 })));
    // A changed hole.
    let mut t = r0.clone();
    t.outside[0].hole = (t.outside[0].hole + 1) % 10;
    reseal(&mut t);
    assert!(matches!(check(t), Verdict::Mismatch(Reason::Hole { seat: 0, number: 0 })));
    // An arrival moved before its sending, past the clocks' skew.
    let mut t = r0.clone();
    let early = sent[0].t - sent[0].t % MS - (rules.skew_ms as Micros + 1) * MS;
    t.outside[0].t = early;
    t.outside[0].after = after_at(&t, early);
    reseal(&mut t);
    assert!(matches!(check(t), Verdict::Mismatch(Reason::Early { seat: 0, number: 0 })), "{:?}", sent[0]);
    // A forged result, of the round and of the match.
    let forged = match claimed {
        RoundResult::Won(s) => RoundResult::Won(1 - s),
        RoundResult::Void => RoundResult::Won(0),
    };
    assert!(matches!(verify_round([&r0, &r1], &rules, forged), Verdict::Mismatch(Reason::Result { .. })));
    let other = winner.map(|w| 1 - w);
    assert!(matches!(verify_match(rounds, &rules, other), Verdict::Mismatch(Reason::Match(_))));
    assert!(matches!(verify_match(&rounds[1..], &rules, winner), Verdict::Mismatch(Reason::Match(_))));
    assert_eq!(verify_match(rounds, &rules, winner), Verdict::Verified);
    // Other rules than the match's.
    let looser = DuelRules { late_ms: 9_000, ..rules };
    assert!(matches!(verify_round([&r0, &r1], &looser, claimed), Verdict::Mismatch(Reason::Header(_))));
    // A seat's replay with its digest changed.
    let mut t = r0.clone();
    t.header.digest ^= 1;
    assert!(matches!(check(t), Verdict::Mismatch(Reason::Digest(0))));
}

#[test]
fn an_arrival_later_than_the_window_is_unverified() {
    // A stall on the joiner's side of the channel: its messages from 20 s to 30 s wait 3.5 s more. The replays agree
    // with each other; they cannot show the arrival was not withheld.
    let mut cfg = Config::new(Format::Duel, 11);
    cfg.stall = Some((20 * SECOND, 30 * SECOND, 3_500 * MS));
    let b = run(&cfg);
    let m = &b.matches[0];
    let late = m.verdicts[0].iter().chain(&m.verdicts[1]).find(|v| **v != Verdict::Verified);
    assert!(matches!(late, Some(Verdict::Unverified(Reason::Late { seat: 0, .. }))), "{late:?}");
    assert!(matches!(m.proof[0], Some(Verdict::Unverified(Reason::Late { .. }))));
}

#[test]
fn a_long_duel_s_proof_is_timed() {
    let mut cfg = Config::new(Format::Duel, 12);
    cfg.rules.rounds = 1;
    cfg.bots = [
        BotConfig { mistakes: 0, panic: 0, ..BotConfig::new(21) },
        BotConfig { mistakes: 0, panic: 0, ..BotConfig::new(22) },
    ];
    let b = run(&cfg);
    let (rounds, winner) = agreed(&b.matches[0]);
    let r = rounds.last().unwrap();
    let [Some(a), Some(c)] = &r.replays else { panic!() };
    let clock = std::time::Instant::now();
    let v = verify_match(rounds, &cfg.rules, winner);
    let took = clock.elapsed();
    assert_eq!(v, Verdict::Verified);
    let (ea, ec) = (seat_end(a).unwrap(), seat_end(c).unwrap());
    let bytes = |p: &Replay| {
        let mut out = Vec::new();
        p.encode(&mut out);
        out.len()
    };
    eprintln!(
        "a long duel: {} rounds, {:.1} s and {:.1} s of play, {} and {} pieces' keys, {} and {} arrivals, replays {} and {} bytes; verify_match took {:?}",
        rounds.len(),
        ea.time as f64 / 1e6,
        ec.time as f64 / 1e6,
        a.events.len(),
        c.events.len(),
        a.outside.len(),
        c.outside.len(),
        bytes(a),
        bytes(c),
        took
    );
    assert!(ea.time.max(ec.time) > 60 * SECOND, "long enough to be worth timing");
}
