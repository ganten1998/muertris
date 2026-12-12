//! Scripts: a line each, run against a loaded app (DESIGN.md 9).
//!
//! ```text
//! # a comment
//! clock +N          the app's clock moves on N ms (clock N: set to N)
//! key CODE down|up  a KEY event (CODE an evdev number)
//! press CODE        a KEY event down, then up
//! tap ID            a TAP on the last pass's hit region ID
//! draw              a drawing pass
//! run MS            MS of the app's clock, drawing each pass the app asked for when its time comes
//! png PATH          the canvas as a PNG, PATH under the output folder
//! stop              app_stop
//! expect status TEXT     the status line is TEXT
//! expect status~ TEXT    the status line holds TEXT
//! expect closed          the app asked to close
//! expect redraw          a redraw request stands
//! expect no-redraw       none stands
//! ```
//!
//! Every call fails the script when it is stopped, uses more than half its budget or draws more than 2,500
//! commands (this app's targets, DESIGN.md 2.6).

use std::path::Path;

use crate::{CallReport, Sim, CALL_FUEL};

/// A script's limit for one call: half the budget.
pub const FUEL_LIMIT: u64 = CALL_FUEL / 2;
/// A script's limit for one call's drawing commands.
pub const COMMANDS_LIMIT: usize = 2_500;

/// Checks a call against the script's limits, and logs it.
fn checked(log: &mut Vec<String>, line: usize, r: CallReport) -> Result<CallReport, String> {
    log.push(format!(
        "{line}: {} fuel={} ({}%) commands={} result={:?}",
        r.export,
        r.fuel,
        r.fuel_pct(),
        r.commands,
        r.result
    ));
    if let Some(e) = &r.error {
        return Err(format!("line {line}: {} was stopped: {e}", r.export));
    }
    if r.fuel > FUEL_LIMIT {
        return Err(format!("line {line}: {} used {} of its budget (over half)", r.export, r.fuel));
    }
    if r.commands > COMMANDS_LIMIT {
        return Err(format!("line {line}: {} drew {} commands (over {COMMANDS_LIMIT})", r.export, r.commands));
    }
    Ok(r)
}

/// Runs a script; returns its log, or the first failure.
pub fn run(sim: &mut Sim, script: &str, out: &Path) -> Result<Vec<String>, String> {
    let mut log = Vec::new();
    for (k, raw) in script.lines().enumerate() {
        let line = k + 1;
        let text = raw.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        let bad = || format!("line {line}: cannot read {text:?}");
        let num = |w: Option<&&str>| -> Result<i64, String> { w.and_then(|v| v.parse().ok()).ok_or_else(bad) };
        match words[0] {
            "clock" => {
                let arg = words.get(1).ok_or_else(bad)?;
                if let Some(n) = arg.strip_prefix('+') {
                    sim.advance(n.parse().map_err(|_| bad())?);
                } else {
                    let to: u32 = arg.parse().map_err(|_| bad())?;
                    sim.state_mut().clock = to;
                }
            }
            "key" => {
                let code = num(words.get(1))? as i32;
                let down = match words.get(2) {
                    Some(&"down") => true,
                    Some(&"up") => false,
                    _ => return Err(bad()),
                };
                checked(&mut log, line, sim.key(code, 0, down))?;
            }
            "press" => {
                let code = num(words.get(1))? as i32;
                checked(&mut log, line, sim.key(code, 0, true))?;
                checked(&mut log, line, sim.key(code, 0, false))?;
            }
            "tap" => {
                let id = num(words.get(1))? as i32;
                checked(&mut log, line, sim.tap(id))?;
            }
            "draw" => {
                checked(&mut log, line, sim.draw())?;
            }
            "run" => {
                let mut left = num(words.get(1))?.max(0) as u32;
                while left > 0 {
                    let wait = sim.state().redraw.map(|r| r.left(sim.state().clock)).unwrap_or(left);
                    let step = wait.min(left);
                    sim.advance(step);
                    left -= step;
                    if sim.redraw_due() {
                        checked(&mut log, line, sim.draw())?;
                    } else if step == 0 {
                        break;
                    }
                }
            }
            "png" => {
                let path = out.join(words.get(1).ok_or_else(bad)?);
                sim.png(&path)?;
                log.push(format!("{line}: wrote {}", path.display()));
            }
            "stop" => {
                checked(&mut log, line, sim.stop())?;
            }
            "expect" => {
                let what = words.get(1).ok_or_else(bad)?;
                let rest = text.splitn(3, ' ').nth(2).unwrap_or("").trim();
                let st = sim.state();
                let ok = match *what {
                    "status" => st.status == rest,
                    "status~" => st.status.contains(rest),
                    "closed" => st.closed,
                    "redraw" => st.redraw.is_some(),
                    "no-redraw" => st.redraw.is_none(),
                    _ => return Err(bad()),
                };
                if !ok {
                    return Err(format!("line {line}: expected {what} {rest:?}; status is {:?}", st.status));
                }
            }
            _ => return Err(bad()),
        }
    }
    Ok(log)
}
