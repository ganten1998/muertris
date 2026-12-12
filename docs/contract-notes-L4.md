# Contract notes from lane L4 (the app)

No public signature of DESIGN.md changed in `game-app`. These are what the app needs from the other crates
beyond DESIGN.md 7.1, and what it proposes.

## Used from `game-play` beyond 7.1 (present on `lane/l3-play`)

The app calls these helpers of lane L3's; if they move, the app's settings and intro pages move with them:

- `settings::SettingDef::stepped(v, forward, big)`: a menu's step for every kind.
- `settings::page_label(Page)`, `settings::unit_label(Unit)`: page titles and number units.
- `Settings::variant(mode)`, `Settings::reset_page(page)`; `modes::variant_setting(mode)`,
  `modes::short_description(mode)`.
- `i18n::text(lang, id)` for every `TextId` (mode names, setting labels, help, choices, actions).

## Proposals

1. **`ReplayStore` iteration** (`ids()` or `retain(f)`). DESIGN 7.9 keeps each mode's last run's replay as well
   as the records' replays. The store has only `put`, `get` and `remove`, so the app can remove a last-run replay
   it knows of in this session (it keeps their ids in memory), but not one left by an earlier session that no
   record names: that one stays until the store's own limit pushes it out. With `ids()` the app would drop, at
   load, every unpinned replay no record and no last-run slot names. Alternatively, the save file could carry
   the last-run id per mode (a `SaveFile` field), which makes "the last run" survive a restart too.
2. **`Records::rank_of(&Outcome, &Stats) -> Option<usize>`**. To keep a new best's replay pinned, the app must
   know the rank before the record names the replay; it inserts into a clone of the records first, then into
   the real ones. A rank query would avoid the clone (cheap, but a clone of every board).

## Behaviour other lanes may rely on

- The status line (`status` import, read by `host-sim`'s `expect status`) is `screen=<name> focus=<n>` on every
  screen; play and replay append `phase=<countdown|playing|rest|ended> sent=<all|board|notice|next|hold|stats|
  pulse|still> lines=<n> pieces=<n>`. Screen names: title, mode-select, mode-intro, play, pause, results, records,
  replay, settings, settings-page, controls, capture, help, about.
- Hit ids: a menu's item `i` is id `i`; a part of item `i` (a chip, a number's "-" 1 and "+" 2) is
  `1000 + 16 * i + part`; Back 990, the pager's arrows 991 and 992. In play the pause mark is id 0. The capture's
  Cancel is 1 and Clear 2. The Title opens on its first row each time it is entered.
- During a cleaning rest (Clean every N lines) the game clock is stopped for 500 ms; every held action is let go
  when it begins, and game keys pressed or let go during it are not played.
