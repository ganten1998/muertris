# Contract notes: L3 (game-play)

No signature, derive or variant order of DESIGN.md 7.1 was changed. Everything below is an addition, or a
reading of the design that other lanes depend on.

## Additions beyond 7.1

| Module | Item | For |
|---|---|---|
| clock | `GameClock::continuing(app_ms, from) -> GameClock` | resuming a suspended run (see below) |
| session | `Session::replay_valid() -> bool` | whether the log still plays the run back (false after an undo, in practice, after a resume with keys held) |
| save | `SaveFile::finish_run(&Session, date) -> RunSaved { rank, replay }` | one call at the results: lifetime, the replay, records, replay upkeep |
| save | `ReplayStore::{ids, len, is_empty, last_of(mode)}` | the records and replay pages |
| records | `Records::{rank_of, boards, replay_ids, is_best_replay}` | the records page, replay upkeep |
| replay | `KEEP_MAX` (32 KiB), `Replay::encoded_len()` | the size a kept replay may reach |
| modes | `short_description(id)`, `variant_setting(id)` | the mode select row; the setting a variant choice is remembered in |
| modes | `STANDARD_CURVE`, `Curve::{Standard, Gentle, Steep}` (`from_index`, `row_time`, `gravity`), `SLOW`, `LEVEL_MAX` | the gravity of 7.5 as data |
| settings | `SettingDef::{clamp, stepped(v, forward, big)}` | menus: one press steps a value, a long press steps further |
| settings | `Settings::{variant, set_variant, reset_page(page)}`, `page_label(page)`, `unit_label(unit)` | the settings pages |
| score | the points and attack tables, `points`, `attack`, `is_difficult`, the trial's grade tables, `GradeMeter`, `SECTIONS`, `section_of`, `section_timing` | 7.1 names the module only ("points, attack, grades"); its contents are public so the help page can show them |

The i18n helpers for the clear notice and the grade (`clear_word`, `notice_words`, `grade_label`) and
`End::label` were removed with their strings: the app draws those words from its own table (`text.rs`), so each
word lives in one table.

## Time

- `Session::now()` and `Session::next_deadline()` are in the caller's time, the `t` passed in.
- `View.now`, `View.lock_due` and `ClearNotice.at` are game time. The two differ only after a practice undo,
  which puts the game back but not the caller's clock. A screen that measures an animation from `notice.at`
  should compare it with `View.now`, not with its own `t`.
- Inputs are logged at whole milliseconds; an input earlier than `now()` happens at `now()`.

## Suspend and resume (for L4)

- Call `release_all(t)` before `Session::encode`, as the pause does. A run encoded with keys held comes back with
  none held (soft drop let go), and its replay is no longer valid; it plays on, but cannot be verified.
- A decoded session's `now()` is where it left off. DESIGN 8.7 says a resumed run starts with a fresh
  `GameClock`, but `GameClock::new` reads 0, and the session would wait (with every input landing at `now()`)
  until the clock caught up. Use `GameClock::continuing(clock_ms(), session.now())`: it starts paused, on the
  pause screen, and `resume` starts it.
- Practice's undo entries are not suspended; new ones gather as play goes on.

## Results (for L4)

`save.finish_run(&session, now_seconds)` once, when `session.outcome()` is first `Some`. It counts the lifetime,
keeps the replay when it is valid and at most 32 KiB, enters the records, keeps each mode's newest replay and every
replay a record holds, and pins each board's best. `RunSaved.rank` is the place on the board (0 = a new best);
`RunSaved.replay` is the id kept, if any.

## Readings of the design

- **Ranked.** A run is ranked unless it was quit, its mode has no metric, or it is a race that did not reach its
  goal. Custom runs are ranked on the custom board.
- **The trial's decay** runs only while a piece is in play (from its entry to its lock); the time left before the
  next point falls carries over between pieces.
- **Rubble.** Dig rows have no hole in the same column as the row above. Dig variants keep ten rows on the board
  while more are to come; the rubble left counts down as rubble rows clear.
- **Calm and practice** restart the board at a top out and count a fall; they end only when quit.
- **Practice** never keeps a replay, undo or not.

## Tuning the trial's grades

All of it is data in `crates/play/src/score.rs`; nothing else needs to change.

- A clear earns `GRADE_BASE` (10, 25, 40, 60 for 1 to 4 lines; a twist doubles it, a mini twist adds half) plus
  `GRADE_COMBO` (5) per combo step, times `1 + section / 2` (sections of 20 lines, counted from 0), in
  `grade_points`. The points fill a meter of `GRADE_POINTS` (100) per grade. `GRADE_MAX` is 18; the title needs grade 18, all 200 lines and
  a time under `TITLE_TIME` (8 minutes).
- `DECAY_MS[grade - 1]`: the time for one point to fall at each grade, 1200 ms at grade 1 down to 180 ms at 18.
  Raising the late entries makes high grades easier to hold.
- `SECTIONS`: per 20 lines, the gravity, lock delay, entry delay, clear delay and the entry after a clear (move
  resets stay at `TRIAL_MOVE_RESETS`, 15).
- A placement bot (the test helper in `crates/play/tests/common`) plays the 200-line trial to grade 18 in about
  110 s before it tops out at about 170 lines under the last sections' timing. Human runs on a device are the
  real check: a strong player should reach the teens and the title should be rare.
