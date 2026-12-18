//! Scripts: a line each, run against a launched app (DESIGN.md 9).
//!
//! ```text
//! # a comment (to the end of the line)
//! clock +N             the clocks move on N ms; the host's loop is held (nothing is ticked or drawn)
//! clock N              the clocks set forward to N ms (near 4294967296 to see the app's clock wrap)
//! run MS               the host's loop runs MS ms: it ticks every 30 ms (poll MS to change), drawing the passes
//!                      the app asked for (request_redraw) and owes, and cleaning what was refreshed fast
//! poll MS              the loop's wait for input when there is none (30, as Grimoire's)
//! key CODE down|up [MODS]   a key (an evdev code) pressed or let go: app_key and a KEY event
//! press CODE [MODS]    a key pressed and let go at once
//! tap ID               a finger down and up at the centre of the last pass's hit region ID: a TAP event
//! touch X Y            the same at (X, Y) of the body
//! setting KEY VALUE    the app's settings page saved a value: a SETTINGS event
//! pen near|away        the pen near the screen: the pause before a clean is 1.5 s, not 150 ms
//! draw                 a drawing pass now, refreshed Ui (the host's own reasons: the status bar's minute)
//! png PATH             the screen as a PNG, PATH under the output folder
//! stop                 the app left: app_stop, the state saved
//! relaunch             the app left and opened again from its saved state (a suspend and resume)
//! mark                 what follows is what `expect` counts since (the start, before any mark)
//! expect status TEXT       the last pass's status line is TEXT
//! expect status~ TEXT      it holds TEXT
//! expect text~ TEXT        a text the last pass showed holds TEXT
//! expect toast~ TEXT       a toast the app showed holds TEXT
//! expect closed | open     the app is closed, or still open
//! expect redraw | no-redraw    a redraw request stands, or none
//! expect hit ID            the last pass has a hit region ID
//! expect pixel X Y GRAY    the screen's pixel (X, Y) is GRAY
//! expect fast-only         since the mark, every refresh was Fast: no Ui, Clean or Full while live
//! expect no-queue          since the mark, no refresh waited behind another
//! expect count MODE N      since the mark, N refreshes of MODE (Fast, Ui, Clean, Full); <=N or >=N for a bound
//! expect fuel PCT          since the mark, every call used under PCT% of its budget
//! expect commands N        since the mark, no call drew more than N commands
//! expect gaps <MS          since the mark, every drawing pass came less than MS ms after the one before (under 150
//!                          a requested pass stays chained to the last, so fast)
//! expect paced MS          since the mark, no part of the play screen went again within MS ms of its last send (by
//!                          the status line's sent=: `all` and `every` send every part; `piece`, `pulse` and
//!                          `still` none)
//! ```
//!
//! Inputs on lines with no time between them are read as one batch, and the host ticks once after it. Every call
//! fails the script when it is stopped, uses more than half its budget or draws more than 2,500 commands (this
//! app's own targets, DESIGN.md 2.6).

use std::path::Path;

use crate::refresh::Mode;
use crate::{CallReport, Event, Sim, CALL_FUEL};

/// A script's limit for one call: half the budget.
pub const FUEL_LIMIT: u64 = CALL_FUEL / 2;
/// A script's limit for one call's drawing commands.
pub const COMMANDS_LIMIT: usize = 2_500;

/// Checks the calls made since `from` against the script's limits.
fn checked(sim: &Sim, from: usize) -> Result<(), String> {
    for e in &sim.events[from..] {
        let Event::Call(r) = e else { continue };
        let at = r.line;
        if let Some(err) = &r.error {
            return Err(format!("line {at}: {} was stopped: {err}", r.export));
        }
        if r.fuel > FUEL_LIMIT {
            return Err(format!(
                "line {at}: {} used {} of its budget ({}%, over half)",
                r.export,
                r.fuel,
                r.fuel_pct()
            ));
        }
        if r.commands > COMMANDS_LIMIT {
            return Err(format!("line {at}: {} drew {} commands (over {COMMANDS_LIMIT})", r.export, r.commands));
        }
    }
    Ok(())
}

/// A count and how it is compared: `N`, `<=N` or `>=N`.
fn bound(word: &str) -> Option<(std::cmp::Ordering, usize)> {
    use std::cmp::Ordering::*;
    if let Some(n) = word.strip_prefix("<=") {
        return Some((Less, n.parse().ok()?));
    }
    if let Some(n) = word.strip_prefix(">=") {
        return Some((Greater, n.parse().ok()?));
    }
    Some((Equal, word.parse().ok()?))
}

fn holds((how, n): (std::cmp::Ordering, usize), v: usize) -> bool {
    match how {
        std::cmp::Ordering::Less => v <= n,
        std::cmp::Ordering::Greater => v >= n,
        std::cmp::Ordering::Equal => v == n,
    }
}

/// Runs a script on a launched app; returns the log of every call and refresh, or the first failure.
pub fn run(sim: &mut Sim, script: &str, out: &Path) -> Result<Vec<String>, String> {
    let mut mark = sim.events.len();
    let mut log: Vec<String> = Vec::new();
    // (the calls since the last look are checked and logged: first the launch's)
    let mut logged = 0;
    let mut take = |sim: &Sim, log: &mut Vec<String>| -> Result<(), String> {
        let from = logged;
        logged = sim.events.len();
        log.extend(sim.events[from..].iter().map(|e| e.to_string()));
        checked(sim, from)
    };
    take(sim, &mut log)?;
    for (k, raw) in script.lines().enumerate() {
        let line = k + 1;
        let text = raw.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        let bad = || format!("line {line}: cannot read {text:?}");
        let num = |k: usize| -> Result<i64, String> { words.get(k).and_then(|v| v.parse().ok()).ok_or_else(bad) };
        let rest = |k: usize| words.get(k..).map_or(String::new(), |w| w.join(" "));
        let input = matches!(words[0], "key" | "press" | "tap" | "touch" | "setting");
        if !input {
            // (the batch read on the lines before ends here, and its tick is theirs)
            sim.end_batch();
            take(sim, &mut log)?;
        }
        sim.line = line;
        if input && !sim.is_open() {
            return Err(format!("line {line}: the app is closed"));
        }
        match words[0] {
            "clock" => {
                let arg = words.get(1).ok_or_else(bad)?;
                match arg.strip_prefix('+') {
                    Some(n) => sim.advance(n.parse().map_err(|_| bad())?),
                    None => sim.set_clock(arg.parse().map_err(|_| bad())?).map_err(|e| format!("line {line}: {e}"))?,
                }
            }
            "run" => sim.run(num(1)?.max(0) as u64),
            "poll" => sim.poll_ms = num(1)?.max(1) as u64,
            "key" => {
                let down = match words.get(2) {
                    Some(&"down") => true,
                    Some(&"up") => false,
                    _ => return Err(bad()),
                };
                let mods = if words.len() > 3 { num(3)? as i32 } else { 0 };
                sim.key(num(1)? as i32, mods, down);
            }
            "press" => {
                let (code, mods) = (num(1)? as i32, if words.len() > 2 { num(2)? as i32 } else { 0 });
                sim.key(code, mods, true);
                sim.key(code, mods, false);
            }
            "tap" => {
                sim.tap(num(1)? as i32).map_err(|e| format!("line {line}: {e}"))?;
            }
            "touch" => {
                sim.touch(num(1)? as i32, num(2)? as i32);
            }
            "setting" => {
                let key = words.get(1).ok_or_else(bad)?;
                sim.set_setting(key, &rest(2));
            }
            "pen" => {
                sim.host.pen_near = match words.get(1) {
                    Some(&"near") => true,
                    Some(&"away") => false,
                    _ => return Err(bad()),
                };
            }
            "draw" => {
                sim.draw();
            }
            "png" => {
                let path = out.join(words.get(1).ok_or_else(bad)?);
                sim.png(&path)?;
                log.push(format!("{line}: wrote {}", path.display()));
            }
            "stop" => {
                sim.stop();
            }
            "relaunch" => {
                sim.relaunch().map_err(|e| format!("line {line}: {e}"))?;
            }
            "mark" => mark = sim.events.len(),
            "expect" => {
                expect(sim, &words, &rest(2), mark).map_err(|e| format!("line {line}: expected {}: {e}", rest(1)))?
            }
            _ => return Err(bad()),
        }
        take(sim, &mut log)?;
    }
    sim.end_batch();
    take(sim, &mut log)?;
    Ok(log)
}

fn expect(sim: &Sim, words: &[&str], rest: &str, mark: usize) -> Result<(), String> {
    let what = *words.get(1).ok_or("nothing")?;
    let since = &sim.events[mark.min(sim.events.len())..];
    let refreshes =
        || since.iter().filter_map(|e| if let Event::Refresh(r, line) = e { Some((r, *line)) } else { None });
    let calls = || since.iter().filter_map(|e| if let Event::Call(c) = e { Some(c) } else { None });
    let fail = |why: String| Err(why);
    match what {
        "status" if sim.status() != rest => fail(format!("the status line is {:?}", sim.status())),
        "status~" if !sim.status().contains(rest) => fail(format!("the status line is {:?}", sim.status())),
        "text~" if !sim.texts().iter().any(|t| t.contains(rest)) => fail(format!("the texts are {:?}", sim.texts())),
        "toast~" if !sim.toasts.iter().any(|t| t.contains(rest)) => fail(format!("the toasts are {:?}", sim.toasts)),
        "closed" if sim.is_open() => fail("the app is open".into()),
        "open" if !sim.is_open() => fail(format!("the app is closed ({})", sim.error().unwrap_or("it asked to"))),
        "redraw" if sim.redraw().is_none() => fail("no redraw request stands".into()),
        "no-redraw" if sim.redraw().is_some() => fail(format!("a redraw request stands: {:?}", sim.redraw())),
        "hit" => {
            let id: i32 = rest.parse().map_err(|_| "a number")?;
            match sim.hits().iter().any(|h| h.0 == id) {
                true => Ok(()),
                false => fail(format!("the hit regions are {:?}", sim.hits().iter().map(|h| h.0).collect::<Vec<_>>())),
            }
        }
        "pixel" => {
            let n: Vec<i32> = words[2..].iter().filter_map(|w| w.parse().ok()).collect();
            let [x, y, g] = n[..] else { return fail("X Y GRAY".into()) };
            match sim.screen().get(x, y) {
                Some(p) if p as i32 == g => Ok(()),
                p => fail(format!("it is {p:?}")),
            }
        }
        "fast-only" => match refreshes().find(|(r, _)| r.mode != Mode::Fast) {
            Some((r, line)) => fail(format!("line {line} sent a {} refresh: {r}", r.mode.name())),
            None => Ok(()),
        },
        "no-queue" => match refreshes().find(|(r, _)| r.wait() > 0) {
            Some((r, line)) => fail(format!("line {line} sent a refresh that waited {} ms: {r}", r.wait())),
            None => Ok(()),
        },
        "count" => {
            let mode = words.get(2).and_then(|m| Mode::parse(m)).ok_or("a mode: Fast, Ui, Clean or Full")?;
            let want = words.get(3).and_then(|w| bound(w)).ok_or("a count: N, <=N or >=N")?;
            let n = refreshes().filter(|(r, _)| r.mode == mode).count();
            match holds(want, n) {
                true => Ok(()),
                false => fail(format!("{n} {} refreshes", mode.name())),
            }
        }
        "fuel" => {
            let pct: u64 = rest.trim_end_matches('%').parse().map_err(|_| "a share in percent")?;
            match calls().find(|c| c.fuel * 100 >= pct * CALL_FUEL) {
                Some(c) => fail(format!("line {}: {c}", c.line)),
                None => Ok(()),
            }
        }
        "commands" => {
            let n: usize = rest.parse().map_err(|_| "a number")?;
            match calls().find(|c: &&CallReport| c.commands > n) {
                Some(c) => fail(format!("line {}: {c}", c.line)),
                None => Ok(()),
            }
        }
        "gaps" => {
            let ms: u64 = rest.strip_prefix('<').and_then(|n| n.trim().parse().ok()).ok_or("<MS, a time in ms")?;
            let passes: Vec<&CallReport> = calls().filter(|c| c.export == "app_draw").collect();
            match passes.windows(2).find(|w| w[1].at - w[0].at >= ms) {
                Some(w) => fail(format!(
                    "line {}: a pass at {} came {} ms after the one before",
                    w[1].line,
                    w[1].at,
                    w[1].at - w[0].at
                )),
                None => Ok(()),
            }
        }
        "paced" => {
            let ms: u64 = rest.parse().map_err(|_| "a time in ms")?;
            // (when each part last went, and the last pass that sent every part)
            let mut last: Vec<(&str, u64)> = Vec::new();
            let mut all: Option<u64> = None;
            for c in calls().filter(|c| c.export == "app_draw") {
                let Some(sent) = c.status.split(' ').find_map(|f| f.strip_prefix("sent=")) else { continue };
                match sent {
                    "all" | "every" => {
                        last.clear();
                        all = Some(c.at);
                    }
                    "piece" | "pulse" | "still" => {}
                    part => {
                        let before = last.iter().find(|(p, _)| *p == part).map(|&(_, at)| at).or(all);
                        if let Some(at) = before.filter(|&at| c.at - at < ms) {
                            return fail(format!("line {}: {part} went at {} and again at {}", c.line, at, c.at));
                        }
                        last.retain(|(p, _)| *p != part);
                        last.push((part, c.at));
                    }
                }
            }
            Ok(())
        }
        "status" | "status~" | "text~" | "toast~" | "closed" | "open" | "redraw" | "no-redraw" => Ok(()),
        _ => fail("no such expectation".into()),
    }
}

/// What a run came to: its calls and refreshes counted, for the last lines of the report.
pub fn summary(sim: &Sim) -> Vec<String> {
    let calls: Vec<&CallReport> = sim.calls().collect();
    let most_fuel = calls.iter().max_by_key(|c| c.fuel);
    let most_commands = calls.iter().map(|c| c.commands).max().unwrap_or(0);
    let mut out = vec![format!(
        "calls: {} (most fuel {}, most commands {most_commands})",
        calls.len(),
        most_fuel.map_or("none".to_string(), |c| format!("{} {}% at line {}", c.fuel, c.fuel_pct(), c.line))
    )];
    let count = |m: Mode| sim.refreshes().filter(|r| r.mode == m).count();
    let waited = sim.refreshes().filter(|r| r.wait() > 0).count();
    let most_wait = sim.refreshes().map(|r| r.wait()).max().unwrap_or(0);
    out.push(format!(
        "refreshes: Fast {} Ui {} Clean {} Full {} (waited {waited}, longest {most_wait} ms)",
        count(Mode::Fast),
        count(Mode::Ui),
        count(Mode::Clean),
        count(Mode::Full)
    ));
    let memory = calls.iter().map(|c| c.memory).max().unwrap_or(0);
    out.push(format!(
        "memory: at most {memory} bytes ({} KiB of {} KiB); state: {} bytes (of {})",
        memory / 1024,
        crate::imports::MEMORY_MAX / 1024,
        sim.state_len(),
        crate::imports::STATE_MAX
    ));
    out.push(format!("status: {}", sim.status()));
    out
}
