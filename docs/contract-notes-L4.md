# Contract notes from lane L4 (the app)

No public signature of DESIGN.md changed in `game-app`. These are what the app needs from the other crates
beyond DESIGN.md 7.1, and where it refines DESIGN.md 8.

## Used from `game-play` beyond 7.1 (present on `lane/l3-play`)

The app calls these helpers of lane L3's; if they move, the app's settings, intro and results pages move with
them:

- `settings::SettingDef::stepped(v, forward, big)`: a menu's step for every kind.
- `settings::page_label(Page)`, `settings::unit_label(Unit)`: page titles and number units.
- `Settings::variant(mode)`, `Settings::set_variant`, `Settings::reset_page(page)`; `modes::variant_setting(mode)`,
  `modes::short_description(mode)`.
- `i18n::text(lang, id)` for every `TextId` (mode names, setting labels, help, choices, actions).
- `SaveFile::finish_run(&Session, date) -> RunSaved { rank, replay }`: records, replays and the last-run slot
  of a finished or quit run in one call (it replaced the app's own bookkeeping; the two proposals this file
  made earlier, `ReplayStore` iteration and `Records::rank_of`, are both in L3 now).
- `Session::replay_valid()`: Watch replay is offered only when it is true.
- `GameClock::continuing(app_ms, from)`: a resumed run's clock goes on from the session's own time.

## Refinements of DESIGN.md 8 (measured in `host-sim`)

- **A settling pass after a whole one (8.5).** After a pass that sends every zone (`sent=all`: the first pass of
  a run, a resume, a pace or page change) the app asks for its next pass in 300 ms, not 100, and that next pass
  sends only the pulse mark. The host refreshes the first pass of a chain as Ui (271 ms), so a zone sent at once
  after it waited behind the whole board; now nothing in live play waits (`expect no-queue` in every play
  script) and every refresh after the first is Fast.
- **An ended board ignores game keys.** Once a run has ended (the board shows its end word for 2.5 s) a key
  bound to a game action does nothing; only an unbound confirm key skips to the results. Before, a hard drop
  held through the top out went on to the results and then pressed Again.
- **Title focus.** The Title opens on its first row each time it is entered.
- **The play status line** (below) carries `level=` and `rubble=` for the scripts.

## Behaviour other lanes may rely on

- The status line (`status` import, read by `host-sim`'s `expect status`) is `screen=<name> focus=<n>` on every
  screen; play and replay append `phase=<countdown|playing|rest|ended> sent=<all|board|notice|next|hold|stats|
  pulse|still> lines=<n> pieces=<n>`, then `level=<n>` and `rubble=<n>` in the modes that have them. Screen
  names: title, mode-select, mode-intro, play, pause, results, records, replay, settings, settings-page,
  controls, capture, help, about.
- Hit ids: a menu's item `i` is id `i`; a part of item `i` (a chip, a number's "-" 1 and "+" 2) is
  `1000 + 16 * i + part`; Back 990, the pager's arrows 991 and 992. In play the pause mark is id 0. The capture's
  Cancel is 1 and Clear 2.
- During a cleaning rest (Clean every N lines) the game clock is stopped for 500 ms; every held action is let go
  when it begins, and game keys pressed or let go during it are not played.
- `tools/host-sim/scripts/{race,climb,dig,trial}.txt` are written by `make scripts` (a plain player in
  `crates/app/src/bot.rs`, run natively on host-sim's clocks). A change to the rules, the randomizer or the
  default keys changes the runs: write them again, and `make sim` checks them on `app.wasm`.
