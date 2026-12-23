# Design

Written 2026-12-12 by the architect session. This is the plan the four build lanes work from (section 14).
Working name: **Muertris**. The name and the package id live in one place, `crates/app/src/brand.rs`, so the
rename LEGAL.md recommends stays cheap; the choice of name is still the owner's.

The game is a **Grimoire app package**: one WebAssembly module that Grimoire's app host runs on the Kindle
Scribe, on the Supernote (Manta, and Nomad when Grimoire supports it) and in Grimoire's desktop builds, installed
and updated through Grimoire's Package Store (or the Developer-mode import folder while it is unpublished). The
Kindle-native plan of BRIEF.md (its own A2 scheduler, evdev, FBInk) is a later phase (section 13); its device
knowledge still holds and is why the refresh plan below looks the way it does.

Contents:

1. Decisions in force
2. What Grimoire gives an app (read from the host's code)
3. Architecture and crate layout
4. Shared root files (verbatim)
5. `game-core`: the rules (API and semantics)
6. `game-handling`: held inputs over time (API and semantics)
7. `game-play`: sessions, modes, records, replays, settings, the save file
8. `game-app`: the Grimoire app (screens, keys, renderer, refresh plan, packaging)
9. `tools/host-sim`: the app run outside Grimoire
10. Gates
11. Room to grow
12. Notes for Grimoire's host (proposals)
13. Later: the native Kindle front-end
14. Lane contracts
15. Words
16. Designer feedback
17. Versus

---

## 1. Decisions in force

These were made before this document and are not reopened here.

- **Platform.** A Grimoire app package (`type: app`, `spec.runtime: wasm`). "Both platforms" means the Kindle
  Scribe and the Supernote: one build runs on both through Grimoire's app host.
- **All Rust.** A Cargo workspace: pure rules (`crates/core`), pure handling (`crates/handling`), sessions and
  data (`crates/play`), the wasm app (`crates/app`), and tools (`tools/`). Rules and handling are integer-only,
  run on a clock the caller passes, and build and test natively.
- **Legal** (LEGAL.md). An original game in its genre. 10 columns, **22 visible rows** by default (20 in 0.3.9 and 0.3.10). Our own mode
  names (Spanish, Día de Muertos) with a plain English description each. Words: section 15.
- **Looks.** Crisp 1-bit black and white during play (a fast e-ink refresh shows grays as black or white). A
  restrained Día de Muertos touch: a small marigold (cempasúchil) mark and plain double rules in play; in the
  menus an ornate frame (Talavera tiles, papel picado scallops, marigolds) and a quiet wallpaper (8.8). No skulls
  or bones anywhere: the calavera of 0.1 to 0.2 was a miss (the owner, 0.3.0). Blocks are clean squares with a
  few skins. Menus are Grimoire's own elements through the package kit.
- **Sound.** None. Grimoire's app host has no audio call, and the e-ink devices have no speaker for one. A host
  audio call would be a later Grimoire feature (section 12).
- **Keys.** The standard competitive keyboard layout by default, every action rebindable, two key slots and two
  controller slots per action (section 8.2). Controllers mapped too.
- **Settings.** All the competitive toggles, persisted with `storage:app-local` (section 7.10).
- **Modes.** Eight (section 7.4), records per mode and board, deterministic replays (seed plus input events).

---

## 2. What Grimoire gives an app (read from the host's code)

Sources, all in `~/Library/Caches/grimoire-grimacs-ro` at `cd1f52b0` (main, 2.5.0-beta.0):
`docs/APPS.md`, `docs/KIT.md`, `rust/src/apphost.rs`, `rust/src/kithost.rs`, `rust/src/wasmhost.rs`,
`rust/src/hidkeys.rs`, `rust/src/app.rs` (`app_event_screens`, `app_flush_in`), `rust/src/display.rs`,
`rust/src/shortcuts.rs`, `rust/src/util.rs`. Where the docs and the code differ, the code is quoted.

### 2.1 Exports

| export | signature | we export it? |
|---|---|---|
| `memory` | the one linear memory | yes |
| `app_draw` | `(width: i32, height: i32, scale_milli: i32, elapsed_ms: i32)` | yes |
| `kit_event` | `(kind: i32, id: i32, a: i32, b: i32, c: i32) -> i32` | yes: every key and touch arrives here |
| `app_status_bar` | `() -> i32` | yes, returns 0 (no status bar: section 8.6) |
| `app_stop` | `()` | yes: suspends a game and saves |
| `app_key` | `(code, mods, down)` | **no**: a call of it always owes a drawing pass (below) |
| `app_pointer` | `(phase, x, y, source)` | **no**: the same reason |

A call of a host's own export "says nothing of the picture, so it owes one" (`kithost.rs`, KIT.md "How a pass
follows input"). With only `kit_event`, a key that changes nothing on screen can return 0 and owe nothing. That
is what keeps play off the slow refresh (2.5).

### 2.2 Imports we use

Module `grimoire` (APPS.md, `apphost.rs` `install_imports`):

```text
fill_rect(x, y, w, h, gray)                          outline_rect(x, y, w, h, thickness, gray)
text(x, y, w, h, ptr, len, px_milli, face, center, gray)
text_width(ptr, len, px_milli, face) -> i32          text_height(px_milli, face) -> i32
state_get(ptr, cap) -> i32                           state_set(ptr, len)
request_redraw(after_ms)                             close()
toast(ptr, len, ms)                                  now() -> i64      (wall clock, epoch seconds)
time_text(ptr, cap) -> i32                           battery_percent() -> i32
status(ptr, len)                                     (a line tests read)
```

Module `grimoire_kit`, level 1 (KIT.md): `level`, `version`, `metric`, `clock_ms`, `text`, `measure_width`,
`button`, `icon_button`, `row`, `chip`, `select`, `checkbox`, `card`, `divider`, `icon`, `fill`, `frame`,
`clip`, `clip_clear`, `hit`, `list_page`, `pager`, `key_char`. A module that imports a kit call this Grimoire
lacks does not open ("This app needs a newer Grimoire"), so import only level-1 calls, with exactly these
signatures (`kithost.rs` `KIT_CALLS`): `level() -> i32`, `version(ii) -> i32`, `metric(i) -> i32`,
`clock_ms() -> i64`, `text(iiiiiiii) -> i32`, `text_lines(iiiiiiiii) -> i32`, `measure_width(iii) -> i32`,
`measure_height(iiii) -> i32`, `button(iiiiiiiiii) -> i32`, `icon_button(iiiiiiii) -> i32`,
`row(iiiiiiiiiii) -> i32`, `chip(iiiiiiii) -> i32`, `field(iiiiiiiiiiii) -> i32`, `select(iiiiiiiii) -> i32`,
`checkbox(iiiiiiii) -> i32`, `card(iiiii)`, `divider(iii)`, `icon(iiiiiii)`, `fill(iiiii)`, `frame(iiiiiii)`,
`line(fffffi)`, `clip(iiii)`, `clip_clear()`, `hit(iiiii)`, `list_page(iiiii) -> i64`, `pager(iiiiiii) -> i32`,
`event_points(ii) -> i32`, `key_char(ii) -> i32`.

### 2.3 Keys

- **Codes are Linux evdev codes** (`hidkeys.rs`, `shortcuts.rs` `KEY_NAMES`): Esc 1, Backspace 14, Tab 15,
  Enter 28, Space 57, F1 59, arrows Up 103 / Left 105 / Right 106 / Down 108, letters by evdev (A 30, C 46,
  P 25, R 19, U 22, X 45, Z 44). A controller's buttons are codes 288 to 767: South 304, East 305, North 307,
  West 308, L1 310, R1 311, L2 312, R2 313, Select 314, Start 315, the D-pad Up 544 / Down 545 / Left 546 /
  Right 547 (the hat decodes to these), and the analog triggers LT 766 (0x2fe) and RT 767 (0x2ff). Over the
  Kindle's Bluetooth helper a pad's buttons are numbered from 304 in report order, so which physical button is
  "South" varies by pad: the Controls page learns by pressing (8.3).
- **Modifiers** arrive as bits in KEY's `a`: Ctrl 1, Shift 2, Alt 4, Meta 8 (`shortcuts.rs`).
- **A lone modifier key makes no event.** `hidkeys_event` returns nothing for codes 29, 97, 42, 54, 56, 100,
  125, 126, pressed or let go ("held, never an event of its own"). So Shift and Ctrl cannot be game keys under
  Grimoire 2.5. The defaults keep C (hold) and Z (rotate left), which work, and still list Shift and Ctrl in
  the second slots so they work the day the host passes them (12.1). The help screen says so.
- **Esc is the app's Back** on a Grimoire that honours the manifest's `spec.back_key: app` (Grimoire PR #521,
  metric `BACK_KEY` 51 answers 1): Esc (and a button bound to Grimoire's `back`) arrives as an ordinary key. The
  game makes it Back in the menus, the pause in play (Esc again resumes), the cancel of a key capture, and Leave on
  the Title. The two-finger swipe still leaves. On an older Grimoire Esc still leaves the app, which runs
  `app_stop` and suspends a run (8.7). Pause is also F1 and P (and Start on a pad).
- **A2 for play** on a Grimoire that honours the manifest's `spec.quick_refresh: true` (Grimoire issue #599,
  PR #601): a fast pass whose changed part is black and white before and after goes out as A2 on the Kindle,
  8 frames (94 ms) against DU's 16 (188 ms) at room temperature, so the next frame waits half as long. Play draws
  only 0 and 255 (the tests hold it), so a move, a rotation and a fall go out as A2; a pass that changes text in
  grays (the score after a clear) stays DU, as do the menus. A Grimoire without the key ignores it.
- **Kindle: Settings > Shortcuts must be on.** On a Kindle a paired keyboard or controller is read only while
  Settings > Shortcuts is on; with it off the app gets no keys. The help screen says so.
- **No autorepeat** reaches the app from the Kindle or the Supernote (value-2 events are dropped, and the
  Supernote port passes only `repeat == 0` key records). Handling makes its own repeats. The game does not rely
  on it: a down of a key already down within `REPEAT_MS` (2 s) of its last down is taken as a repeat and changes
  nothing, so a host that passed repeats on as presses would not slide a held piece a column a repeat.
- **Releases can be lost.** A detached keyboard or pad sends no releases to the app (`hid_changed` does not tell
  apps), and Grimoire passes a KeyUp to an app only while the device is awake (`app.rs`). So the play screen
  keeps the codes it saw go down for game actions, with the time of each one's last down: a down of a code
  already down more than `REPEAT_MS` after its last down is that key's lost release and a new press; sooner it
  is a repeat, and the up that follows lets the key go (so one press and release of the key mends a lost
  release, whenever it comes); an up of a code not seen down is nothing, and a pause, a rest or
  the app leaving lets every code go (`Run::release_all`, which releases each action once per key holding it).
  A key held as a pad switches off stays held for the game until that key is pressed again, or the run pauses
  (12.6).
- **No event time.** KEY carries the code, the modifiers and down/up; its `c` is 0. The app reads `clock_ms()`
  in the call and uses that as the input's time. The host reads at most 64 input events (or 8 ms of handling)
  before its tick, so the error is a few milliseconds plus however long the host was busy (12.2).
- **A release read late is played early (0.3.5).** The host reads no keys while it runs one of the app's calls,
  and a drawing pass on the Kindle takes about 50 ms (its log: `app_tick took 51 ms` through a run). A tap's
  release, read after the pass its own press owed, measured a hold of the pass's length: over DAS 80 and 100,
  so double and triple taps shifted as holds (the owner's report of 2026-12-17; the Kindle's replay shows key
  times bunched about 100 ms apart, four events in one millisecond). The app keeps when each of its calls began
  and returned (`App::last_call`). A release read right after a call that took at least as long as the wait
  since it returned may have gone up at any moment since that call began, so it is played at the session's time,
  as early as the game allows (`Run::release_time`): the hold is what the session saw, and DAS charges only on a
  draw that found the key still down. A release read at once (the host waited longer than the call took) keeps
  its time, and so does a direction already charged (its auto shifts drawn as it was held). Presses keep their
  time: one read late starts DAS late, never early.
- **A key is played at its own time (0.3.6).** Grimoire 2.5.0 gives each KEY event the key's own time in `c`, on
  the app's clock: the kernel's on the Kindle, the OS's on a computer (Grimoire #586). A key the host timed is
  played at that time (`Run::key_time`), pressed or let go, however late it was read: a hold is as long as the
  finger made it, and a sequence of keys comes out the same whether the host was drawing, refreshing the panel or
  idle. The session plays nothing before its own time, so a key the game already went past is played at that
  time. A time of 0 (an older Grimoire) or one older than the clock's longest gap, 2 s, is not taken, and the
  0.3.5 rule above decides. The owner's words (2026-12-17): "A good player sees a spot for a specific piece's
  shape in their stack, then presses a sequence of inputs to get that specific spot in a specific orientation in
  their stack. What happens between A (seeing the spot) and B (the spot being occupied as envisioned) doesn't
  really matter, as long as that sequence can be quickly and RELIABLY be reproduced by a skilled or even novice
  player."
- The Supernote port feeds keyboards and controllers through the same `hidkeys` rules; its side strip's keys
  are filtered out before they reach the core.

### 2.4 Clocks

- `grimoire_kit.clock_ms()` is the **app's clock**: `util.rs` `now_ms()`, CLOCK_MONOTONIC milliseconds as a
  `u32` that wraps after about 49.7 days. It is what `request_redraw` counts in and what Grimoire's headless
  runner holds still with a scenario's `clock` line. **The game clock is built on it** (7.3).
- `grimoire.now_ms()` is the **wall clock** (`SystemTime`, epoch milliseconds) in the code, not the app's clock
  as APPS.md's wording suggests. Do not use it for timing; `now()` (epoch seconds) dates records.
- `app_draw`'s `elapsed_ms` is ignored (the game reads `clock_ms()`).

### 2.5 Drawing passes and refreshes (the rules that shape play)

From `apphost_tick`, `KitInput`, `app_flush_in` and `display.rs`:

- **Every pass redraws the whole body.** The host fills the body white, runs every command the module issues in
  that pass, then compares the screen with a copy kept before the pass and refreshes **one rectangle: the
  bounding box of every changed pixel** (`canvas_changed_rect`). A pass that changes nothing refreshes nothing.
- **A pass input owes** (a `kit_event` that returned nonzero) is drawn at the next tick. With no finger down it
  is refreshed `Ui` (GL16, about 271 ms, no flash). **Every 30th `Ui` refresh is promoted to `Full`**, a
  whole-screen GC16 flash (`ui_refreshes_since_full >= 30`). Menus live with that, as Grimoire's own screens do.
- **A pass the app asked for** (`request_redraw`, at least the host's floor later, one request standing, the
  soonest) is refreshed `Fast` (DU, about 188 ms, grays shown as black or white) when it is **chained**: within the
  pause (150 ms, or 1.5 s with the pen near) of the app's last fast refresh (`quick_at`, moved only by a pass that
  changed something), or while a fast refresh is still owed its clean. Otherwise it is a **rested** pass, refreshed
  `Ui`. The floor is 100 ms, and 50 on the Supernote port after Grimoire #542, which answers it as kit metric 52
  `REDRAW_MIN` (ms; a Grimoire from before answers -1, and holds requests to 100). The loop wakes 30 ms after an
  iteration ends when no input comes, and the tick only then takes a request that has come due, so a request for
  100 ms brings its pass 120 ms after the last on a fast host, and one for 50 ms brings it 60 ms after (8.5).
- **Everything refreshed fast is owed one `Clean`** (GC16 of that rectangle alone: a flash of that part) a pause
  after the last fast refresh or the last chained pass that changed nothing (`apphost_wear_tick`). A pass that
  changed nothing is chained only within 150 ms of the last pass that changed something, so with passes 100 to
  120 ms apart, about 250 ms without a change lets the clean out. During play that would flash the board every time
  a slow piece hangs still for a moment. The pulse (8.5) exists to prevent it.
- **A Grimoire that holds the clean** (#651) answers 1 for kit metric 53 `HOLDS_CLEAN`: for an app whose manifest sets
  `quick_refresh`, the clean waits while the app's next requested pass is due within the pause, whether the passes
  change anything or not, until nothing has changed for 10 s. An app that wants it sooner asks for a pass later than
  the pause. Every Grimoire before it answers -1. Play sends such a host no pulse but where the hold starts or is
  about to end (8.5).
- **Asked-for passes are not paced by the panel.** Input passes wait while the last fast refresh still shows
  (`display_fast_busy`); requested passes do not. Two fast refreshes of overlapping rectangles closer than the
  waveform (DU about 188 ms on the Scribe at room temperature, longer when cold) queue in the e-ink driver
  (BRIEF.md: up to about 300 ms behind), and a stream of them builds a backlog. The app paces itself (8.5) and
  12.3 proposes the host fix.
- `kit` `line` and round corners are anti-aliased (gray edges). The play screen uses only axis-aligned
  `fill_rect` and `outline_rect`, so its pixels are pure black or white.

### 2.6 Budgets and limits (per call of the module)

| limit | value |
|---|---|
| instructions (the module's own plus the host's charge for each import) | 30,000,000 |
| drawing commands | 4,096 |
| hit regions | 512 |
| bytes of one text / all texts | 1,024 / 65,536 |
| memory | one memory, 48 MiB at most |
| saved state | 262,144 bytes (`state/runtime.bin`) |
| a function's first call | about 7 instructions per byte of its code, once |

Charges that matter here: every import 500; `fill_rect` and `outline_rect` 1 per 32 pixels; `text` per byte 32
per pixel of height up to 64 px; kit `row` with icon and switch about 98,000; `state_set` 1 per 4 bytes. A call
that runs out is stopped and the app is closed with a toast. Targets for this app: a play pass under 6,000,000
(20%) and 2,500 commands at worst; a menu pass under 9,000,000; `app.wasm` under 512 KiB.

### 2.7 State, settings, capabilities

- `storage:app-local` gives `state_get`/`state_set` on `state/runtime.bin`, at most 256 KiB, **one blob**:
  `state_set` replaces all of it, and the host writes the file after every call that set it. So the app never
  calls `state_set` during live play (8.7).
- The manifest's `settings` rows are a host-owned page; this app declares none and keeps every setting in its
  own blob.
- No `network:http`.

### 2.8 Manifest, install, updates

- `package.yaml` (APPS.md "A manifest"), `type: app`, `artifact.path: app.wasm` with its SHA-256 and size,
  `capabilities: [storage:app-local]`, `min_grimoire_version: 2.3.0` (kit level 1), `platforms: [all]`,
  `spec: {runtime: wasm, icon: icon.ico, icon_sha256, icon_size, status_bar: false}`. An `.ico` icon is at
  most 256 KiB; its PNG or BMP entries are decoded by Grimoire's picture worker.
- **While unpublished**: Developer mode on (Settings > System), the package folder (`package.yaml`, `app.wasm`,
  `icon.ico`) copied into the data folder's `packages/import/` (on a Kindle `/mnt/us/grimoire/packages/import/`),
  then open the Package Store: it offers the package on its trust page. A newer version, or the same version
  rebuilt, is offered again; the app's `state/` is kept when the installed copy came from the import folder too.
- **Published**: an entry in Grimoire's signed catalog (`grimoire-notes/package-store-contents`), which pins the
  artifact's SHA-256 and the capabilities; the Store then installs and updates it. That is the owner's step.

---

## 3. Architecture and crate layout

```text
Cargo.toml                 workspace (section 4, verbatim)
rust-toolchain.toml        1.97.1 + wasm32-unknown-unknown (section 4, verbatim)
rustfmt.toml               max_width 120, use_small_heuristics "Max" (the skeleton's; every lane formats with it)
Makefile                   test, wasm, sim, pack, check (L4)
crates/
  core/      game-core       no_std, no alloc, no deps, integer-only: the rules (L1)
  handling/  game-handling   no_std, no alloc, no deps, integer-only: DAS, ARR, DCD, SDF (L2)
  play/      game-play       no_std + alloc, deps: core, handling: sessions, modes, scoring, records,
                             replays, settings model, save file, its own strings (L3)
  app/       game-app        cdylib + rlib, deps: core, handling, play: ABI bindings, screens, renderer,
                             keys, strings, brand (L4)
tools/
  host-sim/  host-sim        bin + tests, deps: wasmi =2.0.3, png: loads app.wasm with fake host imports,
                             meters fuel per call, models the host's refresh rules, renders PNGs,
                             runs the word check (L2)
  pack/      pack            bin, deps: game-app (rlib, for brand.rs): builds dist/<id>/ (L4)
  arcade-model/              Python, no crate: the Arcade style's turns in a model of their own, which wrote the
                             turns and the fewest moves the tests hold the code to (6.3)
  build-package.sh           builds app.wasm in release, then runs pack (the skeleton's; L4 keeps it working)
docs/  BRIEF.md LEGAL.md DESIGN.md (this) DEVICE-TEST.md (L4, the owner's checks)
```

Dependency graph: `core` and `handling` know nothing of each other; `play` joins them; `app` draws `play`.
`handling` does not depend on `core` on purpose: the two lanes build in parallel, and `play` maps one's
outputs to the other's commands (7.2).

**Toolchain.** Rust 1.97.1 (the toolchain Grimoire pins), from rustup, with `wasm32-unknown-unknown`
installed for it. On the owner's Mac the `cargo` on `PATH` is Homebrew's (1.99.1, no wasm target), so every
command runs with the rustup toolchain first on `PATH`:

```sh
export PATH="$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin:$PATH"
cargo test -p game-core
cargo build -p game-app --release --target wasm32-unknown-unknown    # target/wasm32-unknown-unknown/release/game_app.wasm
```

If the target is missing: `rustup target add wasm32-unknown-unknown --toolchain 1.97.1`. One cargo build at a
time per agent; the machine is shared with Grimoire builds.

**wasm features.** Grimoire builds its engine with wasmi's `Config::default()` plus fuel (its `rust/Cargo.toml` asks
for "2.0.2", its `Cargo.lock` builds 2.0.3; 2.0.2 is yanked). Rust 1.97's
wasm32 default features (sign-ext, mutable-globals, multivalue, reference-types, bulk-memory,
nontrapping-fptoint) are all in that default; SIMD is not, so never enable `+simd128`. `tools/host-sim` loads
the module with exactly Grimoire's config, so a module Grimoire would refuse fails there first.

**Conventions.**
- Comments say why, in Grimoire's style (plain sentences, no em dashes).
- No `unsafe` in `core`, `handling`, `play` (`#![forbid(unsafe_code)]`); `app` keeps its `unsafe` to the ABI
  module and the one global.
- No floats in `core`, `handling`, `play` outside `#[cfg(test)]`. The app uses `f32` only for kit `line`
  arguments, which the play screen does not use.
- No `HashMap` or anything with random iteration order in game logic.
- `panic = "abort"`; the app never panics on purpose: a panic is a trap, and the host closes the app.
- Every UI string in English and Spanish. No em dashes anywhere in strings, docs or comments.

**The determinism contract** (core, handling, play): given the same seed, settings and the same input events at
the same times, the same state and the same events result, on every target, however often and at whatever times
the caller advances the clock in between. Every lane tests it.

---

## 4. Shared root files (verbatim)

Every lane needs the workspace to build, and the lanes work in parallel, so these two files are created by
**every lane** from the blocks below, **byte for byte**, with the command given (git then merges identical
additions without a conflict). Do not edit them by hand in a lane; changes go through the integrator.

```sh
awk '/^<!-- file: Cargo.toml -->$/{f=1;next} f&&/^```/{if(p){exit}p=1;next} p' docs/DESIGN.md > Cargo.toml
awk '/^<!-- file: rust-toolchain.toml -->$/{f=1;next} f&&/^```/{if(p){exit}p=1;next} p' docs/DESIGN.md > rust-toolchain.toml
```

<!-- file: Cargo.toml -->
```toml
[workspace]
resolver = "2"
members = ["crates/*", "tools/*"]
# (Python, no crate)
exclude = ["tools/arcade-model"]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "GPL-3.0-or-later"
rust-version = "1.97"

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

<!-- file: rust-toolchain.toml -->
```toml
[toolchain]
channel = "1.97.1"
targets = ["wasm32-unknown-unknown"]
```

The glob `members` lets each lane's branch build with only the crates it has. **No lane commits
`Cargo.lock`**; the integrator commits the workspace's lock once all lanes are in. Crate manifests take
`version.workspace = true`, `edition.workspace = true`, `license.workspace = true`.

---

## 5. `game-core`: the rules

Package `game-core`, lib `game_core`, `crates/core`. `#![no_std]`, no alloc, no dependencies.

### 5.1 Public API (exact)

Bodies are the lane's; signatures, names, derives and variant order are fixed. Private fields are the lane's.

```rust
#![no_std]
#![forbid(unsafe_code)]

pub mod piece;
pub mod board;
pub mod kicks;
pub mod rng;
pub mod queue;
pub mod game;

pub use board::{Board, Cell, RowMask, COLS, ROWS, VISIBLE_DEFAULT, VISIBLE_MAX, VISIBLE_MIN};
pub use game::{
    Command, Event, Game, Gravity, HeldInput, LockReport, MoveResets, Phase, Rules, Sink, SoftDrop, Spin,
    SpinRule, Timing, TopOut, PREVIEW_MAX,
};
pub use kicks::{kick_offsets, Kicks};
pub use piece::{Active, Dir, Piece, Rot, Turn};
pub use queue::{Queue, Randomizer};
pub use rng::Rng;

/// Game time: microseconds since the session's start. Inputs arrive in whole milliseconds.
pub type Micros = u64;
pub const MS: Micros = 1_000;
pub const SECOND: Micros = 1_000_000;
/// Bumped whenever a change would make an old replay play differently. 2: the rules of 0.2 and 0.3.1;
/// 3 (0.3.2): pieces enter above the field. 4 (0.3.4): an early direction moves the next piece as it enters;
/// the Arcade control style. 5 (0.3.7): DAS, ARR and DCD count whole frames. 6 (0.3.9): a lock ends the game
/// only when the whole piece lies above the field, and the height setting's first choice is 20 rows. 7 (0.3.11):
/// that first choice is 22 rows again, 20 no longer offered; a run may be given rubble from outside (17.2).
/// 8 (0.3.12, never published): an Arcade control style in whole frames; none of its runs plays any more. 9 (0.3.13):
/// the Arcade control style has turns and kicks of its own, and all else is the player's (6.3).
pub const ENGINE_VERSION: u16 = 9;
/// The oldest engine whose replays and suspended runs still play: engine 2's by `Rules::enter_above` off.
pub const ENGINE_OLDEST: u16 = 2;
/// Whether runs of an engine still play: 2 to 7, and 9.
pub const fn plays(engine: u16) -> bool;
/// Whether runs of an engine enter their pieces above the field (engine 3 on).
pub const fn enters_above(engine: u16) -> bool;
/// Whether runs of an engine keep a direction pressed before a piece entered for it (engine 4 on, 6.2).
pub const fn keeps_early_shift(engine: u16) -> bool;
/// Whether runs of an engine may be played in the Arcade control style (engine 4 on, 6.2).
pub const fn knows_arcade(engine: u16) -> bool;
/// Whether the Arcade style has turns and kicks of its own in runs of an engine (engine 9 on, 6.3); before, it was what
/// the two drop keys mean alone (6.2).
pub const fn turns_arcade(engine: u16) -> bool;
/// Whether runs of an engine count DAS, ARR and DCD in whole frames (engine 5 on, 6.2): the session makes its
/// handler with `Timing::Frames`, else `Timing::Exact`.
pub const fn counts_frames(engine: u16) -> bool;
/// Whether runs of an engine end at a lock only when the whole piece lies above the field (engine 6 on, 5.2 Top
/// outs); before, when any cell of it did.
pub const fn locks_out_whole(engine: u16) -> bool;
/// The field's height at the height setting's first choice in runs of an engine: 20 in engine 6, 22 in every other.
pub const fn first_height(engine: u16) -> u8;
/// The rows over the visible field a piece in play may reach (0.3.2): 2.
pub const ABOVE_ROWS: u8 = 2;
```

```rust
// piece.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Piece { I = 0, O = 1, T = 2, S = 3, Z = 4, J = 5, L = 6 }

impl Piece {
    pub const ALL: [Piece; 7] = [Piece::I, Piece::O, Piece::T, Piece::S, Piece::Z, Piece::J, Piece::L];
    pub const fn index(self) -> usize;
    pub const fn from_index(i: u8) -> Option<Piece>;
    pub const fn letter(self) -> char;
    /// The side of the piece's box: 2 for O, 4 for I, 3 for the rest.
    pub const fn box_size(self) -> i8;
    /// The four cells at `rot`, as (x, y) inside the box, y up, (0, 0) the box's bottom-left cell.
    pub const fn cells(self, rot: Rot) -> [(i8, i8); 4];
    /// Where the box's bottom-left cell enters on the board, for a field `visible_rows` high: by engine 2's rule, and
    /// above the field (5.2, Entry).
    pub const fn spawn(self, visible_rows: u8) -> (i8, i8);
    pub const fn spawn_above(self, visible_rows: u8) -> (i8, i8);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Rot { #[default] Spawn = 0, Right = 1, Half = 2, Left = 3 }

impl Rot {
    pub const fn turned(self, turn: Turn) -> Rot;
    pub const fn index(self) -> usize;
    pub const fn from_index(i: u8) -> Option<Rot>;
}

/// A rotation command: right (clockwise), left (counterclockwise), a half turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Turn { Cw = 0, Ccw = 1, Half = 2 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Dir { Left = 0, Right = 1 }

impl Dir {
    pub const fn dx(self) -> i8; // -1, +1
}

/// The piece in play: its kind, rotation and the board place of its box's bottom-left cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Active { pub piece: Piece, pub rot: Rot, pub x: i8, pub y: i8 }

impl Active {
    /// Its four cells on the board.
    pub const fn cells(&self) -> [(i8, i8); 4];
    pub const fn moved(self, dx: i8, dy: i8) -> Active;
}
```

```rust
// board.rs
pub const COLS: usize = 10;
pub const ROWS: usize = 40;
pub const VISIBLE_MIN: u8 = 20;
pub const VISIBLE_MAX: u8 = 24;
pub const VISIBLE_DEFAULT: u8 = 22;

/// A set of board rows: bit y is row y (row 0 at the bottom).
pub type RowMask = u64;

/// One cell: empty, a piece's block, or garbage. Stored as 0 (empty), 1..=7 (piece index + 1), 8 (garbage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Cell(u8);

impl Cell {
    pub const EMPTY: Cell = Cell(0);
    pub const GARBAGE: Cell = Cell(8);
    pub const fn of(p: Piece) -> Cell;
    pub const fn is_empty(self) -> bool;
    pub const fn is_garbage(self) -> bool;
    pub const fn piece(self) -> Option<Piece>;
    pub const fn raw(self) -> u8;
    pub const fn from_raw(v: u8) -> Option<Cell>;
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Board { /* private: [[Cell; COLS]; ROWS] */ }

impl Default for Board { fn default() -> Board; }

impl Board {
    pub const fn new() -> Board;
    /// The cell at (x, y). Outside the walls and below the floor reads GARBAGE; above the top row, EMPTY.
    pub fn get(&self, x: i8, y: i8) -> Cell;
    /// Whether (x, y) blocks a piece: a filled cell, a wall or the floor.
    pub fn occupied(&self, x: i8, y: i8) -> bool;
    /// Sets a cell; ignored outside the board.
    pub fn set(&mut self, x: u8, y: u8, c: Cell);
    pub fn fits(&self, a: &Active) -> bool;
    pub fn row_full(&self, y: u8) -> bool;
    pub fn full_rows(&self) -> RowMask;
    /// Removes the rows in `rows` and moves everything above them down. Returns how many went.
    pub fn collapse(&mut self, rows: RowMask) -> u8;
    /// The number of rows up to and including the highest one with a block (0 for an empty board).
    pub fn height(&self) -> u8;
    pub fn is_empty(&self) -> bool;
    /// Rows holding at least one garbage cell.
    pub fn garbage_rows(&self) -> u8;
    /// Adds one garbage row at the bottom, full but for column `hole`, moving everything up a row.
    /// False when a block was pushed past the top row (the caller's top out).
    pub fn push_garbage_row(&mut self, hole: u8) -> bool;
}
```

```rust
// kicks.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Kicks { #[default] Standard = 0, None = 1 }

/// The offsets a turn of `piece` from `from` tries, in order; the first is always (0, 0).
/// Standard: 5 for a quarter turn, 7 for a half turn. None: (0, 0) alone. O: (0, 0) alone.
pub fn kick_offsets(kicks: Kicks, piece: Piece, from: Rot, turn: Turn) -> &'static [(i8, i8)];
```

```rust
// rng.rs
/// PCG32 (XSH-RR): 64-bit state, a stream per use. The game's only source of chance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rng { /* state: u64, inc: u64 */ }

impl Rng {
    pub const fn new(seed: u64, stream: u64) -> Rng;
    pub fn next_u32(&mut self) -> u32;
    /// Uniform in 0..n for n >= 1, without bias (rejection).
    pub fn below(&mut self, n: u32) -> u32;
    pub const fn to_parts(self) -> (u64, u64);
    pub const fn from_parts(state: u64, inc: u64) -> Rng;
}

/// The streams: pieces, garbage holes, a mode's own chance.
pub mod streams {
    pub const PIECES: u64 = 1;
    pub const GARBAGE: u64 = 2;
    pub const MODE: u64 = 3;
}
```

```rust
// queue.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Randomizer { #[default] Bag7 = 0, Bag14 = 1, History = 2 }

/// The pieces to come, generated far enough ahead for every preview.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Queue { /* private */ }

impl Queue {
    pub fn new(randomizer: Randomizer, seed: u64) -> Queue; // Rng::new(seed, streams::PIECES)
    /// The i-th piece to come (0 = the next), for i < PREVIEW_MAX.
    pub fn peek(&self, i: usize) -> Piece;
    /// Puts `p` in the place of the i-th piece to come, for i < PREVIEW_MAX (`Game::put_next`).
    pub fn put(&mut self, i: usize, p: Piece);
    pub fn take(&mut self) -> Piece;
    pub fn randomizer(&self) -> Randomizer;
}
```

```rust
// game.rs
pub const PREVIEW_MAX: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gravity {
    /// Pieces fall only by soft or hard drop.
    None,
    /// One row every so many microseconds (at least 1).
    Every(Micros),
    /// A piece is at the floor the moment it enters or moves (the fastest gravity).
    Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftDrop {
    /// Gravity times this factor (1..=40); with Gravity::None, from one row a second.
    Factor(u8),
    /// To the floor at once, without locking.
    Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoveResets { Limit(u8), Unlimited }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SpinRule {
    /// Twists of the T piece by the corner rule.
    #[default]
    TPiece = 0,
    /// The T piece as above, and any other piece that rotated into a place it cannot leave (a mini twist).
    AllPieces = 1,
    Off = 2,
}

/// What stays fixed for a whole game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rules {
    pub visible_rows: u8,        // VISIBLE_MIN..=VISIBLE_MAX, default 22 (20 in 0.3.9 and 0.3.10)
    pub kicks: Kicks,
    pub half_turns: bool,        // 180 rotation allowed
    pub hold: bool,
    pub initial_rotation: bool,  // a rotation held as a piece enters turns it
    pub initial_hold: bool,      // hold held as a piece enters swaps it
    pub randomizer: Randomizer,
    pub spins: SpinRule,
    pub enter_above: bool,       // 0.3.2: pieces enter above the field (5.2, Entry); off = engine 2's rule
    pub whole_lock_out: bool,    // 0.3.9: with enter_above, a lock out only wholly above (5.2, Top outs);
                                 // off = engines 3 to 5's lock out of any cell above
    pub arcade: bool,            // 0.3.13: the Arcade style (6.3), which sets the kicks and the half turns itself
}
impl Default for Rules { fn default() -> Rules; }
                                 // 22, Standard, true, true, false, false, Bag7, TPiece, true, true, false

/// The engine's own tests and moves, which `Game` itself uses, for a caller that works out moves without a game
/// (the coach's solver, 7.13).
impl Rules {
    /// These rules as a game keeps them: a field in its range, and nothing the other rules decide.
    pub fn settled(self) -> Rules;
    /// Clear of the walls, the floor and the stack, and under the ceiling (the rows over the field, entering above).
    pub fn fits(&self, board: &Board, a: &Active) -> bool;
    /// Where `piece`'s box enters (5.2, Entry), before its one-row drop.
    pub const fn entry_place(&self, piece: Piece) -> (i8, i8);
    /// The rotation it enters at, which previews and hold show it at: `Rot::Spawn` but in the Arcade style.
    pub const fn entry_rot(&self, piece: Piece) -> Rot;
    /// That drop: one row down when the row under it is free (entering above), else where it is.
    pub fn entry_drop(&self, board: &Board, a: Active) -> Active;
    /// The piece turned where it is, before any kick is tried (the Arcade style's states: 6.3).
    pub const fn turned_in_place(&self, a: Active, turn: Turn) -> Active;
    /// A turn: the first kick that fits and its index; None when none fits or the rules refuse it.
    pub fn turned(&self, board: &Board, a: Active, turn: Turn) -> Option<(Active, u8)>;
}

/// What a mode may change between pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Timing {
    pub gravity: Gravity,
    pub lock_delay: Micros,
    pub move_resets: MoveResets,
    /// Entry delay after a lock that cleared nothing.
    pub entry_delay: Micros,
    /// Entry delay after a clear's rows have gone.
    pub clear_entry_delay: Micros,
    /// How long full rows stay before they collapse.
    pub clear_delay: Micros,
}
impl Default for Timing { fn default() -> Timing; } // Every(1 s), 500 ms, Limit(15), 0, 0, 0

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Shift(Dir),
    ShiftToWall(Dir),
    /// Soft drop starts (Some) or stops (None).
    SoftDrop(Option<SoftDrop>),
    HardDrop,
    /// The Arcade style's hard drop key begins to work or stops (6.3): while it works the piece goes to rest whenever
    /// it can fall, without locking.
    Drop(bool),
    /// Its soft drop: locks the piece in play at once if it rests.
    Lock,
    Rotate(Turn),
    Hold,
}

/// What the player holds as the next piece enters (initial rotation and initial hold).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct HeldInput { pub turn: Option<Turn>, pub hold: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopOut {
    /// The next piece had no room to enter.
    BlockOut,
    /// A piece locked wholly above the visible rows once its clear is counted (`whole_lock_out`, engine 6); with
    /// a cell above them (`enter_above`, engines 3 to 5); or, by the old rule, wholly above them having cleared
    /// nothing.
    LockOut,
    /// Garbage pushed the stack, or the piece, past the top (`whole_lock_out`: the stack past the rows over the
    /// field).
    PushedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase { Ready, Falling, Entry, Clearing, Over(TopOut), Stopped }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Spin { #[default] None = 0, Mini = 1, Full = 2 }

/// What one lock did. A difficult clear is four lines, or any clear with a twist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LockReport {
    pub piece: Piece,
    pub at: Micros,
    pub lines: u8,
    pub cleared: RowMask,
    pub garbage_cleared: u8,
    pub spin: Spin,
    /// Clearing locks in a row before this one (0: the first of a chain). 0 when lines == 0.
    pub combo: u16,
    /// Difficult clears in a row, this one counted (0 when this clear was not difficult or cleared nothing).
    pub streak: u16,
    /// This difficult clear followed another with no easy clear between.
    pub streak_bonus: bool,
    pub clean_board: bool,
    pub soft_rows: u8,
    pub hard_rows: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A piece entered. `from_hold`: it came out of hold (a hold, or an initial hold).
    Spawned { piece: Piece, from_hold: bool, initial_turn: Option<Turn> },
    Shifted { dir: Dir, columns: u8 },
    /// Fell one row by gravity or soft drop (`soft`), or several at once under Instant gravity.
    Fell { rows: u8, soft: bool },
    Rotated { turn: Turn, kick: u8 },
    Held { piece: Piece },
    Landed,
    Locked(LockReport),
    Collapsed { rows: u8 },
    Garbage { rows: u8 },
    ToppedOut(TopOut),
    BoardRestarted,
}

/// Where the game sends its events, in the order they happen.
pub trait Sink { fn event(&mut self, e: &Event); }
impl Sink for () { fn event(&mut self, _: &Event) {} }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game { /* private */ }

impl Game {
    pub const SNAPSHOT_MAX: usize = 1024;

    /// A new game on an empty board. Nothing happens before `start` (Phase::Ready until then).
    pub fn new(rules: Rules, timing: Timing, seed: u64, start: Micros) -> Game;
    /// The same with a board the caller prepared (the dig mode's rubble, practice).
    pub fn with_board(rules: Rules, timing: Timing, seed: u64, start: Micros, board: Board) -> Game;

    /// Runs every deadline at or before `t`, each at its own time, in time order: Ready's end, gravity rows,
    /// the lock, entry delay, the clear's collapse. A `t` earlier than `now()` does nothing.
    pub fn advance(&mut self, t: Micros, sink: &mut dyn Sink);
    /// The earliest moment `advance` has something to do; None when nothing is pending.
    pub fn next_deadline(&self) -> Option<Micros>;
    /// Advances to `t`, then applies the command at `t`. Whether it changed anything.
    pub fn command(&mut self, t: Micros, cmd: Command, sink: &mut dyn Sink) -> bool;
    /// What the player holds now, for the next piece to enter.
    pub fn set_held_input(&mut self, held: HeldInput);
    /// No key held any more; the piece in play, if this is the moment it entered, enters again with none (practice's
    /// undo, 7.2).
    pub fn let_go(&mut self);
    /// Advances to `t`, then the mode's new timing: gravity at once, the rest from their next use.
    pub fn set_timing(&mut self, t: Micros, timing: Timing, sink: &mut dyn Sink);
    /// Advances to `t`, then garbage rows from the bottom, `holes[0]` lowest. The piece in play rides up
    /// with the stack; ToppedOut(PushedOut) when anything passes the top.
    pub fn add_garbage(&mut self, t: Micros, holes: &[u8], sink: &mut dyn Sink);
    /// After a top out (or at any time): a fresh board and play goes on with the next piece (calm modes).
    pub fn restart_board(&mut self, t: Micros, board: Board, sink: &mut dyn Sink);
    /// Advances to `t`, then empties the board and nothing else: the piece in play stays (falling again if it
    /// rested on what went), no new piece (`BoardRestarted`). The coach's drills (7.13).
    pub fn clear_board(&mut self, t: Micros, sink: &mut dyn Sink);
    /// The i-th piece to come (i < PREVIEW_MAX) is `piece` from now on, in the randomizer's place: the coach's
    /// program (7.13).
    pub fn put_next(&mut self, i: usize, piece: Piece);
    /// Ends the game at `t` (a goal reached, time up, the player quit): Phase::Stopped.
    pub fn stop(&mut self, t: Micros);

    pub fn now(&self) -> Micros;
    pub fn phase(&self) -> Phase;
    pub fn rules(&self) -> &Rules;
    pub fn timing(&self) -> &Timing;
    pub fn board(&self) -> &Board;
    pub fn active(&self) -> Option<Active>;
    /// Where a hard drop would put the piece in play.
    pub fn ghost(&self) -> Option<Active>;
    pub fn hold(&self) -> Option<Piece>;
    /// Hold allowed by the rules and not yet used by this piece.
    pub fn hold_available(&self) -> bool;
    /// The i-th piece to come, for i < PREVIEW_MAX.
    pub fn next(&self, i: usize) -> Piece;
    /// The rows waiting to collapse (Phase::Clearing), else 0.
    pub fn clearing(&self) -> RowMask;
    pub fn grounded(&self) -> bool;
    pub fn lock_due(&self) -> Option<Micros>;
    pub fn soft_drop(&self) -> Option<SoftDrop>;
    /// How fast a piece falls: the gravity, as soft drop held changes it.
    pub fn speed(&self) -> Gravity;
    pub fn pieces(&self) -> u32;
    pub fn lines(&self) -> u32;
    /// The running combo after the last lock (None after a lock that cleared nothing).
    pub fn combo(&self) -> Option<u16>;
    pub fn streak(&self) -> u16;
    pub fn spawns(&self) -> u32;
    /// Bumped by every change of anything a screen draws.
    pub fn revision(&self) -> u32;

    /// The whole state as bytes (suspend, undo, digests). `out` must hold SNAPSHOT_MAX bytes.
    pub fn encode(&self, out: &mut [u8]) -> usize;
    pub fn decode(bytes: &[u8]) -> Option<Game>;
    /// FNV-1a (32-bit) of `encode`'s bytes: replays and tests compare it.
    pub fn digest(&self) -> u32;
}
```

### 5.2 Semantics

An Arcade game (`Rules::arcade`, engine 9) is this section's too, but for its turns and kicks and the rotation its
pieces enter at: 6.3.

**Coordinates.** x 0..10 left to right, y 0..40 bottom to top. The board is 40 rows; rows 0..visible_rows are
shown. A piece's box is N x N (N = `box_size`), cells listed y up from the box's bottom-left; `Active.x/y` is
that corner's board place.

**Shapes at `Rot::Spawn`** (other rotations by turning the box: a cell (x, y) turned right becomes
(y, N - 1 - x); O is the same in every rotation). A test derives every rotation from these and compares with
the const table:

| piece | N | cells at Spawn |
|---|---|---|
| I | 4 | (0,2) (1,2) (2,2) (3,2) |
| O | 2 | (0,0) (1,0) (0,1) (1,1) |
| T | 3 | (1,2) (0,1) (1,1) (2,1) |
| S | 3 | (1,2) (2,2) (0,1) (1,1) |
| Z | 3 | (0,2) (1,2) (1,1) (2,1) |
| J | 3 | (0,2) (0,1) (1,1) (2,1) |
| L | 3 | (2,2) (0,1) (1,1) (2,1) |

**Entry.** Since 0.3.2 (engine 3, `Rules::enter_above`) a piece enters **above the field**, as modern titles do:
its entry place is `spawn_above(v)`, `spawn(v)` two rows up, where every piece's lowest cells are in row v, the
first hidden row (with 22 visible rows: rows 22 and 23, the I in row 22). If the row under it is free it drops
one row at once, so on an open board it shows in the top visible row and the one over it, as it did before; on
a stack one row from the top it stays where it entered, its lower cells in that last row or over it, and plays on
(the owner's case: an O over a stack with one row of room no longer ends the game). An initial rotation or hold
acts at the entry place, before the drop. Only a piece that does not fit its entry place is a **block out**. A
piece in play never goes higher than `ABOVE_ROWS` (2) over the field: a move, turn or kick that would take a
cell to row v + 2 or above is refused, so the piece in play is always drawn (8.4, the rows over the well). If
gravity is Instant the piece drops to the floor as it enters.

The rule before 0.3.2 (`enter_above` off, the rule engine 2's replays and suspended runs keep, 7.9): `spawn(v)` is
(3, v - 3) for J, L, S, T, Z, (3, v - 4) for I and (4, v - 2) for O: every box's top meets the top visible row.
With 22 visible rows every piece enters in the top two visible rows (rows 20 and 21), centred, J, L and T flat
side down, and the I in row 20, the row of the T's flat side (the standard convention: the I uses only the lower
of the two entry rows). A piece that does not fit there is a block out, and the piece in play may rise to row 39.

**Standard kicks** (quarter turns), offsets (dx, dy) with y up, tried in order until one fits. J, L, S, T, Z:

| from -> to | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Spawn -> Right | (0,0) | (-1,0) | (-1,+1) | (0,-2) | (-1,-2) |
| Right -> Spawn | (0,0) | (+1,0) | (+1,-1) | (0,+2) | (+1,+2) |
| Right -> Half | (0,0) | (+1,0) | (+1,-1) | (0,+2) | (+1,+2) |
| Half -> Right | (0,0) | (-1,0) | (-1,+1) | (0,-2) | (-1,-2) |
| Half -> Left | (0,0) | (+1,0) | (+1,+1) | (0,-2) | (+1,-2) |
| Left -> Half | (0,0) | (-1,0) | (-1,-1) | (0,+2) | (-1,+2) |
| Left -> Spawn | (0,0) | (-1,0) | (-1,-1) | (0,+2) | (-1,+2) |
| Spawn -> Left | (0,0) | (+1,0) | (+1,+1) | (0,-2) | (+1,-2) |

I:

| from -> to | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Spawn -> Right | (0,0) | (-2,0) | (+1,0) | (-2,-1) | (+1,+2) |
| Right -> Spawn | (0,0) | (+2,0) | (-1,0) | (+2,+1) | (-1,-2) |
| Right -> Half | (0,0) | (-1,0) | (+2,0) | (-1,+2) | (+2,-1) |
| Half -> Right | (0,0) | (+1,0) | (-2,0) | (+1,-2) | (-2,+1) |
| Half -> Left | (0,0) | (+2,0) | (-1,0) | (+2,+1) | (-1,-2) |
| Left -> Half | (0,0) | (-2,0) | (+1,0) | (-2,-1) | (+1,+2) |
| Left -> Spawn | (0,0) | (+1,0) | (-2,0) | (+1,-2) | (-2,+1) |
| Spawn -> Left | (0,0) | (-1,0) | (+2,0) | (-1,+2) | (+2,-1) |

**Half turns** (our own table, every piece but O, from any rotation): (0,0), (0,+1), (+1,0), (-1,0), (+1,+1),
(-1,+1), (0,-1). Refused when `rules.half_turns` is false. With `Kicks::None` every turn tries (0,0) only. O
always turns in place (its cells do not move) and reports `Rotated { kick: 0 }`.

**Gravity.** While a piece is in play and not grounded, it falls one row at `fall_at`, then `fall_at` moves on by
the interval: `g` for `Every(g)`; with soft drop `Factor(f)`, `max(1, base / f)` where base is `g`, or one
second under `Gravity::None`. Each row falls at its own time, inside `advance`, never at the caller's `t`.
When the interval changes at `t` (soft drop on or off, `set_timing`), `fall_at = min(fall_at, t + new)`: a change
never delays a row already due sooner. Under `Instant` gravity, or soft drop `Instant`, the piece goes to the
floor at once whenever it enters or moves (one `Fell { rows }`). A piece that cannot fall is grounded: `Landed`.

**Lock delay.** When a piece lands at `t`: `lock_due = t + lock_delay` (0 locks at once). A successful shift or
turn while `lock_due` is set resets it to `now + lock_delay` if fewer than the limit of resets have been used
(`Unlimited`: always), and counts one. A move that leaves the piece ungrounded clears `lock_due` (gravity resumes
from the move's time) but keeps the count. Reaching a row lower than any this piece reached before sets the count
back to 0. At `lock_due`, still grounded, the piece locks.

**Hard drop** moves the piece to its ghost and locks it at once (`hard_rows` = rows moved). **Soft drop** rows are
counted in `soft_rows`. `SoftDrop(Some(..))` and `SoftDrop(None)` are kept whatever the phase, so a soft drop held
through the entry delay works on the next piece.

**Hold.** `Hold` while a piece is in play, `rules.hold` set and hold not yet used by this piece: the piece goes
to hold; the old hold piece (or the queue's next) enters at its spawn place unturned: `Held`, then `Spawned {
from_hold: true }`. Hold is available again after the next lock.

**Initial rotation and hold.** As a piece enters from the queue: if `rules.initial_hold` and the held input says
hold, and hold is available, the swap happens first (the event says `from_hold`). Then if
`rules.initial_rotation` and a turn is held (a half turn only when allowed), the piece enters turned if that
fits without kicks, unturned otherwise.

**Locking and clears.** A lock writes the cells, then: full rows? With `clear_delay` > 0 the phase is `Clearing`
until `t + clear_delay` (the rows stay on the board, `clearing()` names them), then `Collapsed`, then the entry
delay `clear_entry_delay`. With `clear_delay` 0 the rows go at once. Without a clear, the entry delay is
`entry_delay`. An entry delay of 0 brings the next piece at the same moment (`Locked` then `Spawned`).

**Twists** (`SpinRule::TPiece` and `AllPieces`). A lock of a T whose last successful action was a turn
(a shift or a fall by gravity or soft drop after it cancels that; a hard drop of zero rows does not) is a twist
when at least three of the four corner cells of its 3x3 box ((0,0), (2,0), (0,2), (2,2)) are occupied (walls and
floor count). It is a **full** twist when both front corners are occupied (Spawn: (0,2) and (2,2); Right: (2,2)
and (2,0); Half: (0,0) and (2,0); Left: (0,0) and (0,2)), or when the turn used kick 4; otherwise **mini**.
Under `AllPieces`, any other piece whose last action was a turn and that can move neither left, right nor up is a
mini twist. `Off`: no twists.

**Combo, streak, clean board.** `combo` counts clearing locks in a row (the first clear of a chain reports 0); a
lock that clears nothing ends the chain. Difficult clears in a row build `streak`; an easy clear (1 to 3 lines
without a twist) sets it back to 0; locks that clear nothing leave it. `streak_bonus` is set on a difficult clear
that follows another. `clean_board`: the board is empty after the clear.

**Garbage.** `add_garbage` pushes rows in at the bottom (each full but for its hole). A piece in play rides up
with the stack; if that would take any block past row 39, the game ends with `PushedOut`. With `enter_above` the
piece rides no higher than the rows over the field: there it stays as the stack comes up under it (landing on
it), and if the stack would take its place, the game ends with `PushedOut`; by the old rule it rides on to row
39. With `whole_lock_out` (engine 6) the stack may stand in the rows over the field, which the screen shows, and
rubble that would lift any of it past them ends the game with `PushedOut`; engines 3 to 5's stack rides on to row
39. A garbage row
added while rows are waiting to collapse is added after the collapse. Garbage that comes at the very moment the
piece in play entered, while that piece is still where it settled, goes in under it instead: the piece enters
again at its entry place over the new rows (no second `Spawned`; a block out if the place is taken now), as if
the rows had come before it. That is what a mode's answer to a lock meets with no entry or clear delay: the
dig race tops its rubble up after the clear that let the next piece in, and that piece must not be lifted out
of view.

**Top outs.** Block out (the entry place taken), lock out (a lock that leaves the piece wholly above the field:
since 0.3.9, engine 6, `Rules::whole_lock_out`, every cell of it that its lock leaves on the board at row >=
visible_rows once the rows its lock fills are taken away; a lock that leaves only some of them there plays on, those
cells staying in the rows over the field, which the screen shows, and the next piece a block out if they take its
entry place. Engines 3 to 5, `enter_above` alone: any of its cells there; so in both a lock over the top that clears
lines and comes back under it plays on, and a lock out ends the game at the lock with its full rows left on the
board. By the old rule, a lock wholly at rows >= visible_rows that cleared nothing), pushed out (garbage past the
top, 5.2 Garbage). The owner's runs of 0.3.7 and 0.3.8 had ended seven times in eight on a lock that left one or
two cells over the field. Each ends with `ToppedOut` and `Phase::Over`. `restart_board` replaces the board, keeps hold and
the queue, ends combo and streak, and brings the next piece at once (`BoardRestarted`, `Spawned`). The coach's two
calls (0.3.10, 7.13) change no rule and no engine: `clear_board` empties the board under the piece in play, which
stays where it is (`BoardRestarted` alone; a piece that rested on what went falls again from that moment), and
`put_next(i, piece)` puts a piece in the place of the i-th to come, the randomizer's pieces behind it as dealt.

**Commands and phases.** Shift, turns, hard drop and hold act only in `Falling`; elsewhere they return false and
emit nothing (initial rotation and hold work through the held input). Nothing acts in `Over` or `Stopped`.

**Order at one moment.** Inside `advance(t)`, deadlines run in time order; two at the same moment run in the
order: Ready's end, collapse, entry, gravity, lock. A `command(t, ..)` runs after every deadline at or before `t`.

**Snapshot.** `encode` writes a version byte and every field, `decode` refuses a wrong version or any value out
of range; `decode(encode(g)) == g`. `digest` hashes the snapshot. The version byte is also the entry rule:
3 for a game whose pieces enter above the field, 2 for the old rule, the very bytes engine 2 wrote (so an engine
2 replay ends on the digest it was recorded with); 4 for one that ends at a lock wholly above the field (engine 6),
and 5 for the Arcade style (engine 9), whose layout ends with whether its hard drop key works.
Decode refuses a piece in play above the rows it may reach.

### 5.3 Tests the lane writes

Shapes and rotations against the table; every kick row; the PCG32 reference outputs (seed 42, stream 54:
`0xa15c02b7, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e`); each 7 of `Bag7` holds every piece
once and each 14 of `Bag14` every piece twice; `History` never repeats the last piece more than chance allows
over 10,000 pieces and never starts with S, Z or O; gravity row times exact to the microsecond; soft drop factors
and instant; lock delay, resets, the limit and the step reset; hold rules; initial rotation and hold; entry and
clear delays (0 and not); twist, mini twist (by corners and by kick 4) on boards written as ASCII art in the
tests; combo, streak, clean board; garbage with a piece in play; each top out; `restart_board`; the snapshot
round trip; the Arcade style's (6.3); and **determinism**: 1,000 seeded random command streams, each run once with a
single `advance` per command and once with `advance` called at random extra moments in between, must give equal digests
and equal event lists. `cargo test -p game-core` under 30 s.

---

## 6. `game-handling`: held inputs over time

Package `game-handling`, lib `game_handling`, `crates/handling`. `#![no_std]`, no alloc, no dependencies, no
dependency on `game-core`.

### 6.1 Public API (exact)

```rust
#![no_std]
#![forbid(unsafe_code)]

pub type Micros = u64;
pub const MS: Micros = 1_000;
/// Frames a second, for `Timing::Frames`.
pub const FRAME_HZ: u64 = 60;
/// The moment frame `k` starts: frames are counted from time 0, the session's start.
pub const fn frame_time(k: u64) -> Micros;
/// The first frame that starts at or after `t`.
pub const fn frame_at_or_after(t: Micros) -> u64;
/// The whole frames a wait of `us` takes: the fewest that last at least `us`, give or take half a millisecond.
pub const fn frames_of(us: Micros) -> u64;
/// When a wait of `n` frames that starts at `t` ends: `n` frames after the first frame at or after `t`.
pub const fn frames_after(t: Micros, n: u64) -> Micros;

/// How DAS, ARR and DCD are counted: in microseconds (engines 2 to 4) or in whole frames (engine 5 on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Timing { Exact, Frames }

/// The game actions a player holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Action { Left = 0, Right = 1, SoftDrop = 2, HardDrop = 3, RotateCw = 4, RotateCcw = 5, Rotate180 = 6, Hold = 7 }

impl Action {
    pub const COUNT: usize = 8;
    pub const ALL: [Action; 8];
    pub const fn index(self) -> usize;
    pub const fn from_index(i: u8) -> Option<Action>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side { Left = 0, Right = 1 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftSpeed { Factor(u8), Instant }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HandlingConfig {
    /// Delayed auto shift: how long a direction is held before it repeats.
    pub das: Micros,
    /// Auto repeat rate: time between repeats; 0 sends the piece to the wall.
    pub arr: Micros,
    /// After a turn, a hold or a new piece, repeats wait this long (0: no wait).
    pub dcd: Micros,
    pub soft: SoftSpeed,
}

impl Default for HandlingConfig { fn default() -> HandlingConfig; } // 133 ms, 0, 0, Factor(20)

impl HandlingConfig {
    pub const DAS_MS: (u32, u32) = (50, 500);
    pub const ARR_MS: (u32, u32) = (0, 200);
    pub const DCD_MS: (u32, u32) = (0, 200);
    pub const SDF: (u8, u8) = (1, 40);
    /// Every value moved into its range.
    pub fn clamped(self) -> HandlingConfig;
}

/// What handling asks of the game, at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Output {
    Shift(Side),
    ShiftToWall(Side),
    SoftOn(SoftSpeed),
    SoftOff,
    HardDrop,
    RotateCw,
    RotateCcw,
    Rotate180,
    Hold,
}

/// What the game tells handling back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice { Spawned, Rotated, Held, Fell }

/// Where outputs go, in time order.
pub trait Outputs { fn output(&mut self, t: Micros, o: Output); }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct HeldSet(u8);

impl HeldSet {
    pub const fn contains(self, a: Action) -> bool;
    pub const fn is_empty(self) -> bool;
    pub const fn bits(self) -> u8;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler { /* private */ }

impl Handler {
    /// A handler that counts its waits in microseconds (`Timing::Exact`).
    pub fn new(cfg: HandlingConfig) -> Handler;
    pub fn with_timing(cfg: HandlingConfig, timing: Timing) -> Handler;
    pub fn config(&self) -> HandlingConfig;
    pub fn timing(&self) -> Timing;
    pub fn set_config(&mut self, cfg: HandlingConfig);
    /// An input began holding `a` at `t`. A direction or soft drop already held by another input changes
    /// nothing; a one-shot (a turn, hard drop, hold) acts on every input's press.
    pub fn press(&mut self, t: Micros, a: Action, out: &mut dyn Outputs);
    /// An input let `a` go at `t`; the action ends when its last input lets go. A release of an action
    /// that is not held is ignored.
    pub fn release(&mut self, t: Micros, a: Action, out: &mut dyn Outputs);
    /// Everything let go at `t` (pause, the app leaving).
    pub fn release_all(&mut self, t: Micros, out: &mut dyn Outputs);
    pub fn notice(&mut self, t: Micros, n: Notice, out: &mut dyn Outputs);
    /// The next repeat (or the end of a DCD wait that has one waiting), if any.
    pub fn next_deadline(&self) -> Option<Micros>;
    /// Emits every repeat due at or before `t`, each at its own time.
    pub fn advance(&mut self, t: Micros, out: &mut dyn Outputs);
    pub fn held(&self) -> HeldSet;
    /// The direction auto shift follows (the newest held), if any.
    pub fn direction(&self) -> Option<Side>;
    /// Whether that direction has been held past DAS.
    pub fn charged(&self) -> bool;
    /// Presses counted so far (a direction's or soft drop's 0 to 1 transitions, every press of a one-shot), for
    /// keys per piece.
    pub fn presses(&self) -> u32;
}
```

### 6.2 Semantics

The same in both control styles.

- **One-shot actions.** HardDrop, RotateCw, RotateCcw, Rotate180 and Hold output on every input's press, at the
  press's time: a second key bound to the same turn, pressed while the first is still down, turns again (a roll
  of X then Up is two right turns). The action stays held (for initial rotation and hold) until its last input
  lets go. SoftDrop outputs `SoftOn(config.soft)` on its press and `SoftOff` on its release; a direction or soft
  drop held by two inputs is held once, and a second input's press changes nothing.
- **A direction.** Pressing Left or Right outputs `Shift` at once, makes it *the* direction, and starts its DAS:
  the charge moment is `t + das`. At the charge moment the direction is **charged**: with `arr` 0 it outputs
  `ShiftToWall`; otherwise `Shift`, then one `Shift` every `arr`.
- **Both held.** The newest press wins and starts its own DAS. Letting the newest go hands auto shift to the
  other, still held, whose DAS **restarts** at the release (no shift on the hand-over).
- **Charged with ARR 0** (the piece hugs the wall): on `Notice::Spawned`, `Rotated`, `Held` and `Fell`, output
  `ShiftToWall` again (after any DCD wait). **Charged with ARR above 0**: on `Spawned`, output `Shift` at once
  and repeat every `arr` from there ("a charged direction moves a new piece at once").
- **DCD.** `Spawned`, `Rotated` and `Held` at `t` set `dcd_until = t + dcd`; an auto shift due before it waits
  until it. Fresh presses never wait.
- **Ties.** Outputs at one moment come in the order the inputs and notices arrived; repeats due at a moment come
  before an input at the same moment (the caller advances first).
- **Config changes** apply from the next scheduling (a running DAS keeps its charge moment).
- **Frames** (engine 5, 0.3.7; the owner's ruling of 2026-12-17: "the frame DAS is just how the app has to work
  now, no option"). DAS, ARR and DCD count whole frames of a 60th of a second, on one grid from time 0, the
  session's start (the game's time, so an undo's new handler keeps the grid). A setting in whole milliseconds counts
  the fewest frames that last at least that long, give or take half a millisecond (`frames_of`: 67 ms is 4 frames,
  68 to 83 ms are 5, 84 to 100 ms are 6, 101 to 117 ms are 7), and the settings show the count ("100 ms (6
  frames)"). A wait that starts at `t` runs from the first frame at or after `t`: a press charges `frames_of(das)`
  frames after it, a repeat comes `frames_of(arr)` frames after the one before, and a DCD wait ends
  `frames_of(dcd)` frames after its notice (a wait of no frames ends at once: ARR 0 is the wall, DCD 0 no wait). So
  a direction charges after a hold of at least `n` frames and under `n + 1`, by the part of a frame its press fell
  in: **a tap shorter than DAS never slides**, and a hold a frame longer always does. The presses themselves, the
  one-shots, and the trips to the wall a notice brings stay at their own moments: nothing waits for a frame but
  auto shift. Engines 2 to 4 count microseconds (`Timing::Exact`), so their replays and suspended runs play as
  recorded.
- **A direction before the piece** (engine 4, 0.3.4; the session, not handling). A direction pressed while no
  piece is in play (the countdown, an entry delay, a line clear delay) has nothing to shift, but its DAS runs. If
  it is still the direction held when the next piece enters and DAS is not yet past, the piece enters and moves
  one column at once, as it would have had it been there for the press; past DAS, auto shift takes it on as
  above. A press let go before the piece entered moves nothing: a press for a piece not yet seen, often a late
  one meant for the piece before, does not place the next. Engine 2 and 3 runs play without it.
- **Control style** (setting 5, a Handling setting). Standard: the hard drop key drops and locks; soft drop never
  locks. Arcade: its own turns, and these two keys the other way round (6.3), with records of its own (7.8). In engines
  4 to 7 it was the two keys alone, and their replays and suspended runs still play so: a press of the hard drop key
  took the piece to the floor once (`Command::Drop`, on and off), however long the key was held, and soft drop held
  locked every piece that rested.

Tests: each rule above as an exact timeline of outputs (DAS 133, ARR 0 and 33, DCD 0 and 50, both directions,
hand-over, DCD around spawns, charged spawns, soft drop, double presses from two inputs, release_all); frames: the
counts a setting names, the grid and its inverse, charges, repeats and DCD on the grid, a charged spawn, an ARR
under half a millisecond, and a tap under DAS at every part of a frame; the determinism property under both
timings (random presses and notices with random extra `advance` calls give equal output lists).

### 6.3 The Arcade style (engine 9, 0.3.13)

With the control style Arcade a run is a Standard run, by the same handler, clock and settings, but for three things:
its turns, a soft drop that locks, and a hard drop key that does not. DAS, ARR, DCD, the soft drop factor, the delays,
the previews and every other setting are the player's and work as they do in Standard, Catrina's curve is the same, and
a key acts at the moment it is pressed. Only 180 rotation and Kicks say nothing here (7.10).

**The pieces.** Each state is one of 5.2's rotations in the same box, so the board, the drawing and the saves know
nothing new:

| piece | enters as | its states, in the order a right turn takes them |
|---|---|---|
| T, J, L | `Half` (flat side up) | `Half`, `Left`, `Spawn` with its box one row lower, `Right` |
| S | `Half` | `Half`, `Left`: either turn goes to the other |
| Z | `Half` | `Half`, `Right`: either turn goes to the other |
| I | `Spawn` | `Spawn`, `Right`: either turn goes to the other |
| O | `Spawn` | the same: a turn does nothing but count as a turn |

So every state of T, J, L, S and Z stands on the same row: turning never lifts a piece off the floor or puts it there.
A piece enters where 5.2 puts its box, and takes 5.2's row down as it does.

**A turn.** Rotate right turns right; Rotate left and Rotate 180 both turn left, the 180 key being a second left key.
The turned piece is tried, in this order:

1. in place;
2. for I and O, nowhere else;
3. for T, J and L, the four cells of the turned piece in place are read as a page is, the top row first and each from
   left to right: if the first one that is taken (by a block, a wall or the floor) is in the middle column of the box,
   the turn is refused;
4. one column right, then one column left. Never up or down: else the turn is refused.

A turn held as the piece enters (the Initial rotation setting) is tried in place only, as in Standard. A twist is 5.2's
corner rule; there is no fifth kick here.

**Soft drop locks.** The piece falls at the player's soft drop speed, and the moment soft drop is held and the piece
rests, it locks. Held on from one piece into the next it goes on working, piece after piece.

*The guard*: where a piece would be on the stack at once, one press would lock piece after piece before anyone had seen
them. There soft drop held since before a lock still takes the next piece down but does not lock it, until it is let go
or pressed again (on a second key too); its lock delay runs as ever. That is with Instant gravity or an Instant soft
drop, in all of Catrina, and wherever a piece comes down to the stack within an ordinary press: 100 ms
(`Session::at_once`), counted as finesse counts a piece's room (7.14), from two rows under the field's top to the
stack's highest cell, at the speed soft drop gives. (The taps measured on the Manta are 53 to 91 ms.) So one press of
100 ms or less locks one piece, at any speed and over any stack. At 20 x, on the field of 22 rows, the guard holds from
level 9 on whatever the stack; at level 8 from a stack of 6 rows, at level 7 of 10, at level 5 of 15, at level 1 of 18.
Under that, soft drop held on goes piece after piece.

*The coach*: there, with an Instant soft drop, the press that locked a drill's piece does not take the next one down
either, until it is let go or pressed again. It is still down as the next piece enters, and an I on the floor cannot
stand up: ten of the lists the coach shows could not be played as shown (7.15 plays them all).

**The hard drop key does not lock.** The piece goes to rest and lives on: it can still slide and turn, and it locks by
soft drop or by its lock delay. While the key is held the piece stays down: moved off a ledge, it goes to rest again.
Held since before the last lock, or since before a hold in play, the key does nothing until it is pressed again; one
pressed in the wait for a piece works as the piece enters. The rows it takes count as soft drop rows, and give back lock
time as any fall does (Lock delay, 5.2) and no more.

**Where it is.** `Rules::arcade` (core) decides the state a piece enters in, the states and the places a turn is tried
in, `Command::Drop` keeps a piece down, and the session (7.2) gives the keys their meaning: `Rotate180` a left turn, the
hard drop key `Command::Drop`, and `Command::Lock` when soft drop is held, the piece rests and the guard does not hold.

**Tests.** The turns are written a second time in `tools/arcade-model/arcade_model.py`, which knows nothing of this
code; where the two differ, the model is right. It recorded 4,000 turns (every piece, state and way on random boards)
and the fewest moves to every place on the empty field, `crates/play/tests/vectors/arcade/`, which `arcade.rs` and
`finesse_audit.rs` hold the code to. That the rest is Standard's (`session.rs`): under random settings, their extremes
too, and random keys without a turn or a hard drop, 10,000 runs of O and I pieces give the same events at the same
times in both styles, and so do 4,000 of O pieces with turns. The drop keys (`arcade_runs.rs`): random keys looked at
every millisecond, each rule by hand, the same run from its replay and from a suspension at any moment, practice's undo,
and a damaged save; and one press of 100 ms locks one piece at every level, at five soft drop factors and over stacks up
to 18 rows (`session.rs`). `make sim` plays `arcade.txt`.

---

## 7. `game-play`: sessions, modes, records, replays, settings, the save file

Package `game-play`, lib `game_play`, `crates/play`. `#![no_std]` with `extern crate alloc`. Depends on
`game-core` and `game-handling`. Owns its own strings (mode names and descriptions, variants, setting pages,
labels and help, choices, units, action names) in English and Spanish; the clear words, statistics and grades are
the app's (`text.rs`), so each word is in one table.

### 7.1 Public API used by the app (exact)

```rust
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;

pub use game_core;
pub use game_handling;

pub mod clock;    // GameClock
pub mod finesse;  // the coach (7.13): solve, Solution, Keys, Book, CoachBooks, Program, CoachRun, Drill
pub mod i18n;     // Lang, TextId, text()
pub mod modes;    // ModeId, ModeInfo, VariantInfo, Metric, catalogue, gravity curves
pub mod records;  // Records, Record, BoardKey, RuleSet
pub mod replay;   // Replay, ReplayHeader, InputEvent, ReplayPlayer
pub mod save;     // SaveFile, ReplayStore, Lifetime
pub mod score;    // points, attack, grades
pub mod session;  // Session, Start, Status, End, Outcome, View, Hud, ClearNotice, Grade
pub mod settings; // Settings, SettingId, SettingDef, Kind, Page, Scope, Bindings, PlayAction, Looks, ...
pub mod stats;    // Stats
pub mod versus;   // the duel's rules, formats, matches and their proof (17)
pub mod wire;     // versus messages (17.5)
```

```rust
// clock.rs
/// Game time from the app's clock (`clock_ms`, a u32 that wraps): whole milliseconds as Micros, frozen while
/// paused. A jump of more than MAX_GAP_MS while running (the device slept, the host stalled) is not counted:
/// the clock pauses at the reading before it, and `take_gap` says so once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameClock { /* private */ }

impl GameClock {
    pub const MAX_GAP_MS: u32 = 2_000;
    pub fn new(app_ms: u32) -> GameClock;           // game time 0 at app_ms, running
    pub fn read(&mut self, app_ms: u32) -> Micros;
    pub fn pause(&mut self, app_ms: u32);
    pub fn resume(&mut self, app_ms: u32);
    pub fn is_paused(&self) -> bool;
    pub fn take_gap(&mut self) -> bool;
}
```

```rust
// i18n.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Lang { #[default] En = 0, Es = 1 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextId(pub u16);

/// This crate's strings. Every TextId has both languages (a test checks it).
pub fn text(lang: Lang, id: TextId) -> &'static str;
```

```rust
// modes.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ModeId {
    Vigilia = 0, Carrera = 1, Vela = 2, Ofrenda = 3, Cripta = 4, Catrina = 5, Tierra = 6, Taller = 7, Escuela = 8,
}

impl ModeId {
    pub const ALL: [ModeId; 9];
    pub const fn from_index(i: u8) -> Option<ModeId>;
}

/// How a board's records are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric { TimeLow, ScoreHigh, GradeHigh, SurvivalHigh, None }

#[derive(Clone, Copy, Debug)]
pub struct VariantInfo { pub label: TextId }

#[derive(Clone, Copy, Debug)]
pub struct ModeInfo {
    pub id: ModeId,
    pub name: TextId,          // the Spanish name, the same in both languages
    pub description: TextId,   // a plain description, in each language
    pub variants: &'static [VariantInfo],  // at least one
    pub default_variant: u8,
    pub metric: Metric,
    /// The settings shown on the mode's intro page (its own options, ids 70 and up).
    pub options: &'static [SettingId],
    /// The rule settings this mode sets itself (shown as "set by this mode" and not applied).
    pub fixed: &'static [SettingId],
}

pub fn modes() -> &'static [ModeInfo; 8];
pub fn mode(id: ModeId) -> &'static ModeInfo;
```

```rust
// session.rs
#[derive(Clone, Debug)]
pub struct Start {
    pub mode: ModeId,
    pub variant: u8,
    pub seed: u64,
    /// A copy of the settings at the start: handling, rules, the mode's options.
    pub settings: Settings,
    /// A 1 s "ready" before the first piece (DAS may charge during it).
    pub countdown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Countdown, Playing, Finished }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End { Goal, TimeUp, ToppedOut, Quit }

/// A grade of the expert trial: 1..=18, and 19 for the Catrina title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Grade(pub u8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub mode: ModeId,
    pub variant: u8,
    pub end: End,
    pub time: Micros,          // play time, the countdown excluded
    pub score: u64,
    pub lines: u32,
    pub grade: Option<Grade>,
    /// Whose board the run counts on (7.8).
    pub rules: RuleSet,
    /// Whether this run may enter the records at all (not a quit, a mode with records).
    pub ranked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearNotice {
    pub lines: u8,
    pub spin: Spin,
    pub piece: Piece,
    pub combo: u16,
    pub streak: u16,
    pub clean_board: bool,
    pub at: Micros,
    pub serial: u32,           // counts notices, so a repeat of the same words shows again
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Hud {
    pub time: Micros,
    pub time_left: Option<Micros>,
    pub lines: u32,
    pub lines_goal: Option<u32>,
    pub level: Option<u16>,
    pub score: Option<u64>,
    pub pieces: u32,
    pub pps_x100: u32,         // pieces per second x 100
    pub kpp_x100: u32,         // key presses per piece x 100
    pub apm_x10: u32,          // attack per minute x 10
    pub attack: u32,
    pub grade: Option<Grade>,
    pub grade_points: Option<u8>,   // 0..=99 toward the next grade
    pub rubble_left: Option<u32>,
    pub falls: Option<u32>,         // calm modes: boards restarted
    pub drill: Option<u16>,         // the coach: the drill in play, from 1, of `drills`
    pub drills: Option<u16>,
    pub fewest: Option<u16>,        // the coach: drills done with the fewest keys
}

pub struct View<'a> {
    pub board: &'a Board,
    pub visible_rows: u8,
    pub active: Option<Active>,
    pub ghost: Option<Active>,
    pub hold: Option<Piece>,
    pub hold_enabled: bool,
    pub hold_available: bool,
    /// The previews the settings show (Looks::previews of them), next first.
    pub next: [Option<Piece>; PREVIEW_MAX],
    pub clearing: RowMask,
    pub countdown_left: Option<Micros>,
    pub notice: Option<ClearNotice>,
    pub hud: Hud,
    pub status: Status,
    pub lock_due: Option<Micros>,
    pub now: Micros,
    /// The coach (Escuela): the drill's place and keys, and how the last one went.
    pub coach: Option<CoachView>,
}

pub struct CoachView {
    pub drill: u16,                                   // drills done
    pub drills: u16,                                  // the program's
    pub target: Option<([(i8, i8); 4], Keys)>,        // the drill in play: its place's cells at rest, its keys
    pub last: Option<(Drill, Keys)>,                  // the last drill and its place's keys
}

pub struct Session { /* private */ }

impl Session {
    pub const COUNTDOWN: Micros = 1_000 * MS;
    pub fn new(start: Start) -> Session;
    /// A run of an engine from ENGINE_OLDEST to ENGINE_VERSION, by that engine's entry rule (7.9).
    pub fn with_engine(start: Start, engine: u16) -> Session;
    pub fn press(&mut self, t: Micros, a: Action);
    pub fn release(&mut self, t: Micros, a: Action);
    pub fn release_all(&mut self, t: Micros);
    /// Runs the game, handling and the mode to `t` (7.2).
    pub fn advance(&mut self, t: Micros);
    pub fn next_deadline(&self) -> Option<Micros>;
    pub fn now(&self) -> Micros;
    pub fn status(&self) -> Status;
    pub fn view(&self) -> View<'_>;
    pub fn stats(&self) -> &Stats;
    pub fn outcome(&self) -> Option<&Outcome>;
    /// Ends the run as a quit at `t` (from the pause screen); a quit enters no record.
    pub fn quit(&mut self, t: Micros);
    pub fn replay(&self) -> &Replay;
    pub fn start(&self) -> &Start;
    pub fn game(&self) -> &Game;
    /// Practice only: back to the moment the last piece entered.
    pub fn can_undo(&self) -> bool;
    pub fn undo(&mut self, t: Micros) -> bool;
    /// For suspending a run when the app leaves (7.11), with the run's engine; `decode` refuses an engine outside
    /// ENGINE_OLDEST..=ENGINE_VERSION.
    pub fn encode(&self) -> alloc::vec::Vec<u8>;
    pub fn decode(bytes: &[u8]) -> Option<Session>;
    /// The coach (7.13): the program a new run deals (only before its first piece); its drills and results; the
    /// fewest keys found for its rules; place `i`'s keys as the run's style presses them.
    pub fn set_program(&mut self, program: Program) -> bool;
    pub fn coach(&self) -> Option<&CoachRun>;
    pub fn solution(&self) -> Option<&Solution>;
    pub fn coach_keys(&self, i: u8) -> Option<Keys>;
}
```

```rust
// stats.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stats {
    pub time: Micros,
    pub pieces: u32,
    pub lines: u32,
    pub presses: u32,
    pub attack: u32,
    pub score: u64,
    pub singles: u32, pub doubles: u32, pub triples: u32, pub quads: u32,
    pub twists: u32, pub mini_twists: u32,
    pub max_combo: u16,
    pub max_streak: u16,
    pub clean_boards: u32,
}

impl Stats {
    pub fn pps_x100(&self) -> u32;
    pub fn kpp_x100(&self) -> u32;
    pub fn apm_x10(&self) -> u32;
}
```

```rust
// records.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleSet { Standard, Arcade, Custom }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardKey { pub mode: ModeId, pub variant: u8, pub rules: RuleSet }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub time_ms: u32,
    pub score: u64,
    pub lines: u32,
    pub pieces: u32,
    pub pps_x100: u16,
    pub kpp_x100: u16,
    pub apm_x10: u16,
    pub grade: u8,             // 0: none
    pub date: u32,             // epoch seconds, from grimoire.now()
    pub engine: u16,
    pub replay: Option<u16>,   // its id in the ReplayStore
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Records { /* private */ }

impl Records {
    pub const PER_BOARD: usize = 5;
    /// Enters a finished, ranked run. Returns its rank (0 = best) when it made the board.
    pub fn insert(&mut self, outcome: &Outcome, stats: &Stats, date: u32, replay: Option<u16>) -> Option<usize>;
    pub fn board(&self, key: BoardKey) -> &[Record];
    pub fn best(&self, key: BoardKey) -> Option<&Record>;
    pub fn remove_replay(&mut self, id: u16);
}
```

```rust
// replay.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputEvent { pub t: Micros, pub action: Action, pub down: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayHeader {
    pub engine: u16,
    pub mode: ModeId,
    pub variant: u8,
    pub seed: u64,
    pub settings: Settings,    // what the run used (handling, rules, mode options)
    pub countdown: bool,
    pub end_time: Micros,
    pub digest: u32,           // Game::digest at the end
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay { pub header: ReplayHeader, pub events: alloc::vec::Vec<InputEvent> }

impl Replay {
    pub fn encode(&self, out: &mut alloc::vec::Vec<u8>);
    pub fn decode(bytes: &[u8]) -> Option<Replay>;
    /// Plays it again from the start by its own engine's rules; None outside ENGINE_OLDEST..=ENGINE_VERSION.
    pub fn player(&self) -> Option<ReplayPlayer>;
    /// Runs it to its end and compares the digest.
    pub fn verify(&self) -> bool;
}

pub struct ReplayPlayer { /* private */ }

impl ReplayPlayer {
    pub fn advance(&mut self, t: Micros);
    pub fn session(&self) -> &Session;
    pub fn done(&self) -> bool;
}
```

```rust
// settings.rs
/// Everything bindable in play: the eight game actions, then the app's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PlayAction {
    Left = 0, Right = 1, SoftDrop = 2, HardDrop = 3, RotateCw = 4, RotateCcw = 5, Rotate180 = 6, Hold = 7,
    Pause = 8, Restart = 9, Undo = 10,
}

impl PlayAction {
    pub const COUNT: usize = 11;
    pub const ALL: [PlayAction; 11];
    pub const fn game(self) -> Option<Action>;
    pub const fn from_index(i: u8) -> Option<PlayAction>;
    pub fn label(self) -> TextId;
}

/// Two keyboard slots and two controller slots per action: [key 1, key 2, pad 1, pad 2]; 0 is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings { pub slots: [[u16; 4]; PlayAction::COUNT] }

impl Bindings {
    pub fn defaults() -> Bindings;
    /// The action a code is bound to, if any (a code is bound to at most one slot).
    pub fn lookup(&self, code: u16) -> Option<PlayAction>;
    /// Binds `code` to a slot. A code bound elsewhere moves here: returns the slot it left.
    pub fn bind(&mut self, a: PlayAction, slot: usize, code: u16) -> Option<(PlayAction, usize)>;
    pub fn clear(&mut self, a: PlayAction, slot: usize);
}

/// The ids of 7.10. A value is never reused, even when a setting goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum SettingId {
    Das = 1, Arr = 2, Sdf = 3, Dcd = 4,
    LockDelay = 10, MoveResets = 11, EntryDelay = 12, ClearDelay = 13, Hold = 14, Previews = 15,
    InitialRotation = 16, InitialHold = 17, HalfTurns = 18, Kicks = 19, Randomizer = 20, Twists = 21,
    FieldHeight = 22,
    Ghost = 30, GhostStyle = 31, Skin = 32, Grid = 33, BoardSize = 34, Invert = 35,
    ShowTime = 36, ShowLines = 37, ShowPps = 38, ShowKpp = 39, ShowAttack = 40, ShowLevelScore = 41,
    ShowNotice = 42,
    Pace = 50, CleanEvery = 51, Pulse = 52,
    Language = 60, Countdown = 61, RestartHold = 62,
    VigiliaGoal = 70, VigiliaStartLevel = 71, VigiliaCurve = 72, CarreraLines = 73, CarreraGravity = 74,
    VelaMinutes = 75, OfrendaGravity = 76, CriptaRows = 77, TierraPace = 78,
    TallerGravity = 79, TallerLevel = 80, TallerRubble = 81, TallerUndo = 82,
}

impl SettingId {
    pub const fn from_u8(v: u8) -> Option<SettingId>;
    /// The two settings the Arcade style decides itself (6.3, 7.10).
    pub const fn set_by_arcade(self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page { Handling, Rules, Looks, Screen, General, Mode(ModeId) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope { Handling, Rule, Look, Screen, General, ModeOption }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit { None, Ms, Times, Rows, Lines, Percent }

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle,
    /// One of these labels; the value is the index.
    Choice(&'static [TextId]),
    /// A number. `special` names one value in words ("Instant" for ARR 0, "No limit" for 31 resets).
    Number { min: u32, max: u32, step: u32, big_step: u32, unit: Unit, special: Option<(u32, TextId)> },
}

#[derive(Clone, Copy, Debug)]
pub struct SettingDef {
    pub id: SettingId,
    pub page: Page,
    pub scope: Scope,
    pub kind: Kind,
    pub default: u32,
    pub label: TextId,
    pub help: TextId,
}

/// Every setting, in page order. Settings pages are drawn from this table alone.
pub fn setting_defs() -> &'static [SettingDef];
pub fn setting_def(id: SettingId) -> &'static SettingDef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum GhostStyle { Outline, Dots, Corners }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Skin { Tones, Solid, Hollow, Dotted, Symbols }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Grid { None, Dots, Lines }
/// Hold's preview cell as a share of a board cell: `of_cell()` is (1, 2), (3, 5), (4, 5), (1, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum HoldSize { Small, Standard, Large, BoardCell }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldPlace { LeftTop, LeftBottom, RightAboveNext, RightBelowNext }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wallpaper { None, Marigolds, PapelPicado, Candles, Talavera, Petals }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowStats { pub time: bool, pub lines: bool, pub pps: bool, pub kpp: bool, pub attack: bool, pub level_score: bool, pub notice: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    pub ghost: Option<GhostStyle>,
    pub skin: Skin,
    pub grid: Grid,
    pub previews: u8,
    pub board_scale_pct: u8,
    pub invert: bool,
    pub show: ShowStats,
    pub hold_size: HoldSize,
    pub hold_place: HoldPlace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenPrefs { pub pace_ms: u16, pub clean_every_lines: u8, pub pulse: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct General { pub lang: Lang, pub countdown: bool, pub restart_hold: bool }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings { /* private: values by id */ pub bindings: Bindings }

impl Settings {
    pub fn defaults() -> Settings;
    pub fn get(&self, id: SettingId) -> u32;
    /// Sets a value, moved into its range.
    pub fn set(&mut self, id: SettingId, v: u32);
    pub fn handling(&self) -> HandlingConfig;
    pub fn rules(&self) -> Rules;
    pub fn looks(&self) -> Looks;
    pub fn screen(&self) -> ScreenPrefs;
    pub fn general(&self) -> General;
    /// Whose board a run of `mode` in `engine` counts on by these settings (7.4, Standard, Arcade and custom).
    pub fn rule_set(&self, mode: ModeId, engine: u16) -> RuleSet;
}
```

```rust
// save.rs
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Lifetime { pub games: [u32; 9], pub pieces: u64, pub lines: u64, pub play_ms: u64 }

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ReplayStore { /* private: (id, kind, bytes) */ }

impl ReplayStore {
    /// Keeps a replay; returns its id. `pinned` replays (a board's best) go last when room runs out.
    pub fn put(&mut self, bytes: alloc::vec::Vec<u8>, pinned: bool) -> u16;
    pub fn get(&self, id: u16) -> Option<&[u8]>;
    pub fn remove(&mut self, id: u16);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveFile {
    pub settings: Settings,
    pub records: Records,
    pub replays: ReplayStore,
    pub suspended: Option<alloc::vec::Vec<u8>>,  // Session::encode of a run the app left
    pub lifetime: Lifetime,
    pub coach: CoachBooks,                        // the coach's books (7.13)
    /* private: sections of a newer version, kept as they were */
}

impl SaveFile {
    pub const MAX: usize = 256 * 1024;
    pub fn new() -> SaveFile;
    /// Never fails: a damaged or unknown section falls back to its defaults (and an unknown one is kept).
    pub fn decode(bytes: &[u8]) -> SaveFile;
    /// At most MAX bytes: unpinned replays go first, oldest first, then pinned ones (their records stay).
    pub fn encode(&mut self) -> alloc::vec::Vec<u8>;
}
```

### 7.2 How a session runs

`Session` owns a `Game`, a `Handler`, the mode's state (`ModeRun`, private), the `Stats`, the replay log and the
last clear notice. Handling outputs map to commands one to one (`Shift(Side)` to `Shift(Dir)`, `SoftOn(s)` to
`SoftDrop(Some(..))`, and so on); game events map back to notices (`Spawned`, `Rotated`, `Held`, `Fell`).

```text
advance(t):
  loop:
    next = the earliest of game.next_deadline(), mode.next_deadline(), handler.next_deadline(), if <= t
    none: break
    at one moment the order is game, then mode, then handler:
      game:    game.advance(next); its events go to the mode (on_lock, on_top_out), to the stats, and as
               notices to the handler, whose outputs become commands at `next`
      mode:    mode.on_deadline(next): rubble rising, time up, a grade's decay
      handler: handler.advance(next); outputs become commands at `next`
  game.advance(t); handler.advance(t)

press(t, a):   advance(t); log (t, a, down); handler.press(t, a); outputs become commands at t;
               game.set_held_input(from handler.held(): turn Cw, else Ccw, else Half; hold)
release(t, a): the same with handler.release
```

A command's events can bring notices and those more outputs at the same moment; the loop drains them before it
moves on (each notice gives at most one output, so it ends; the Arcade style of engines 4 to 7, whose held soft drop
locks a piece as it lands, stops at 300 locks of one moment, `SAME_MOMENT_LOCKS`, under a third of a call: where every
piece enters on the stack and a full field only restarts it would go on for ever; engine 9 has the guard, 6.3). The mode
reacts to `Locked` (levels, goals, grade points, rubble refill) by calling `set_timing`, `add_garbage`, `stop` or
`restart_board` at the lock's time.

**In the Arcade style** (engine 9, 6.3) the loop is the same, with the hard drop key as `Command::Drop`, held down, and
the 180 key as a left turn. When nothing more is waiting at a moment, and soft drop is held, the piece rests and the
guard does not hold, the loop gives `Command::Lock`: so a move made at that very moment is made first.

**Practice's undo** goes back to a piece's entry with no key held (`Game::let_go`): the piece enters again unturned and
nothing but gravity takes it down, whatever was held then. A key still down at the undo counts from its next press.

### 7.3 Clock and pause

The app keeps one `GameClock` per run and reads it in every call: `t = clock.read(clock_ms())`. Pause freezes
it (`pause`, `resume`); the session is told `release_all(t)` as the pause begins, which the replay log records
(one release for each input holding an action, so two keys on soft drop are two releases).
A gap over 2 s while running pauses the run (the app shows the pause screen). The countdown is game time 0 to
1 s; play time is measured from the first piece.

### 7.4 Modes

Names are Spanish in both languages. Variants are part of a records board's key; options are not.

| id | name | in English | variants | ends | record metric |
|---|---|---|---|---|---|
| 0 | **Vigilia** | Level climb: 15 levels of 10 lines; pieces fall faster each level. | 150 lines, Endless | the goal, or a top out | score, high |
| 1 | **Carrera** | Line race: clear 40 lines as fast as you can. | 20, 40 (default), 100 lines | the goal | time, low |
| 2 | **Vela** | Score attack: score all you can before the candle burns down. | 2 minutes, 3 minutes (default) | time up, or a top out | score, high |
| 3 | **Ofrenda** | Calm: endless play with no hurry. A full board is cleared and play goes on. | one | the player leaves | none |
| 4 | **Cripta** | Dig race: clear the rows of rubble as fast as you can. | 10 (default), 18, 100 rows | all rubble cleared | time, low |
| 5 | **Catrina** | Expert trial: 200 lines; gravity climbs to instant by line 100, then the delays shrink. Earn a grade from 1 to 18, and the Catrina title. | one | 200 lines, or a top out | grade high, then lines high, then time low |
| 6 | **Tierra** | Survival: rubble rises from below, faster and faster. Last as long as you can. | Calm, Standard (default), Fierce | a top out | time survived, high |
| 7 | **Taller** | Practice by your own settings. Choose the gravity and the rubble, undo a piece. No records. | one | the player leaves | none |
| 8 | **Escuela** | Finesse coach: learn the fewest keys for every spot. | one (Drills) | the program's last drill, or the player leaves | none |

Per mode (all integer; a game's `Timing` takes lock delay, move resets, entry delay and clear delay from the
settings unless the mode fixes them):

- **Vigilia.** Level = start level + lines / 10 (start level 1..15, an option; a start above 1 makes the run
  custom). Gravity from the chosen curve (7.5) at the level, through level 20 (Endless keeps level 20's speed
  beyond). 150 lines: the game stops at the lock that reaches 150. Score (7.6) shown with level and lines.
- **Carrera.** Gravity option: None, Slow (one row a second, default), Climb (the standard curve by
  1 + lines / 10), Instant. Stops at the lock that reaches the goal. Time shown to the second during play and to
  the millisecond on the results.
- **Vela.** The candle starts at the first piece; at the limit the game stops. Gravity: the standard curve by
  1 + lines / 10. Score and time left shown.
- **Ofrenda.** Gravity option: None, Slow (default), Climb (capped at level 10). A top out restarts the board
  (`restart_board`, empty) and counts a fall. No score; lines, pieces and falls shown. No records; lifetime
  lines count.
- **Cripta.** The board starts with min(rows, 10) rows of rubble, each with one hole, never in the same column as
  the row below (garbage stream). With 18 or 100 rows, after each lock the rubble is topped up from below to keep
  10 rubble rows on the board while any remain to come. Done when `garbage_cleared` adds up to the rows. Gravity:
  Slow. Rubble left shown.
- **Catrina.** The mode fixes the timing by section of 20 lines (the player's lock, entry and clear settings do
  not apply; handling, hold, previews, kicks, 180 and the randomizer do):

  | lines | gravity | lock delay | entry delay | clear delay | entry after a clear |
  |---|---|---|---|---|---|
  | 0-19 | 1 row / 1000 ms | 500 ms | 200 ms | 300 ms | 200 ms |
  | 20-39 | 1 row / 250 ms | 500 | 200 | 300 | 200 |
  | 40-59 | 1 row / 60 ms | 500 | 200 | 250 | 200 |
  | 60-79 | 1 row / 16 ms | 500 | 200 | 250 | 150 |
  | 80-99 | 1 row / 4 ms | 500 | 150 | 200 | 150 |
  | 100-119 | Instant | 500 | 150 | 200 | 150 |
  | 120-139 | Instant | 450 | 150 | 150 | 100 |
  | 140-159 | Instant | 400 | 120 | 120 | 100 |
  | 160-179 | Instant | 350 | 100 | 100 | 80 |
  | 180-199 | Instant | 300 | 100 | 80 | 80 |

  Move resets: 15 throughout. **Grades** (our own system): the run starts at grade 1 with 0 points. A clear earns
  `(base + 5 * combo) * (1 + section / 2)` points, base 10 / 25 / 40 / 60 for 1 to 4 lines, doubled for a full
  twist and times 3/2 for a mini twist, `section = lines before the clear / 20`. While a piece is in play the
  points fall by one every `decay(grade)` ms: 1200, 1000, 900, 800, 700, 650, 600, 550, 500, 450, 400, 360, 320,
  290, 260, 230, 200, 180 for grades 1 to 18 (never below 0). At 100 points the grade rises (the rest carries),
  at most 18. Clearing all 200 lines at grade 18 within 8 minutes earns the **Catrina** title (grade 19). Tune
  with the owner on a device; the tables are data.
- **Tierra.** A rubble row rises every interval: Calm starts at 12 s and shortens by 1 s every 30 s to 4 s;
  Standard 8 s, by 0.5 s every 20 s, to 2 s; Fierce 5 s, by 0.5 s every 15 s, to 1 s. Each new row's hole is the
  last row's column with chance 7 in 10, else another column (mode stream). Gravity: Slow. Time survived shown.
- **Taller.** Every setting applies. Options: gravity None / Slow / Level n (1..20) / Instant; rubble at the
  start 0..18 rows; undo on or off (the last 32 entries kept as `Game` snapshots; undo returns to the moment the
  last piece entered and drops the replay, which is not kept in practice). A top out restarts the board as in
  Ofrenda. No records.
- **Escuela** (0.3.10). The finesse coach, 7.13: a program of drills on an empty field, each piece's place shown
  with the fewest keys to it. Option: gravity None (default) or Slow. The mode fixes hold off, initial hold off
  and the randomizer (the program deals the pieces); every Rule setting else applies, so the keys are the
  player's own (half turns, initial rotation, kicks, the control style). No records, no replay; lifetime counts
  its games.

In the Arcade style (6.3) every mode keeps its goals, options, gravity and delays.

**Standard, Arcade and custom** (`Settings::rule_set(mode, engine)`, `RuleSet`). A run in the Standard style is on the
standard board when, at its start, every Rule setting was at its default and every option of the mode (other than the
variant) too. One in the Arcade style is on the Arcade board by the same rule, but that 180 rotation and Kicks, which it
decides itself (7.10), may stand anywhere. Any other run is custom. Otherwise handling and looks never matter. (In
engines 4 to 7 the Arcade style changed no rule, and its runs are on the standard board.) The records page shows the
standard board, or from a run's results the run's own, with the other two one tap away.

### 7.5 Gravity curves

The **standard** curve gives the time per row at level L (1..20) as `(0.8 - (L - 1) * 0.007) ^ (L - 1)`
seconds, rounded to the microsecond: level 1 is 1,000,000 us, level 2 is 793,000 us, down to under 1 ms at level
20. It lives in `game-play` as a `const [Micros; 20]`; a test computes the formula with `f64` (tests may use
floats) and compares every entry. **Gentle** at L is standard at `(L + 1) / 2`; **steep** at L is standard at
`min(20, L + L / 2)`. Vigilia's curve option picks one; Slow is `Every(1 s)`.

### 7.6 Points, attack

Points (Vigilia and Vela; times the level unless said):

| clear | points |
|---|---|
| single, double, triple, quad | 100, 300, 500, 800 |
| mini twist with 0, 1, 2 lines | 100, 200, 400 |
| twist with 0, 1, 2, 3 lines | 400, 800, 1200, 1600 |
| a difficult clear with `streak_bonus` | the clear's points times 3/2 |
| combo | 50 * combo |
| clean board after 1, 2, 3, 4 lines | 800, 1200, 1800, 2000 (3200 for a quad with `streak_bonus`) |
| soft drop, hard drop (not times the level) | 1 per row, 2 per row |

Attack (a statistic in every mode, the rubble a clear would send): single 0, double 1, triple 2, quad 4; twist
single 2, double 4, triple 6; mini twist single 0, double 1; +1 with `streak_bonus`; combo bonus by `combo`:
0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 4, 4, then 5; clean board +5.

### 7.7 Statistics shown

Time (m:ss during play, m:ss.mmm on the results), lines (and the goal), level, score, pieces per second, key
presses per piece, attack per minute, and per mode: time left, rubble left, grade and its progress, falls; and in
every mode but the coach's, finesse: the clean percent and the faults (0.3.11, 7.14). Which show is a Looks setting
(7.10).

### 7.8 Records

One board per (mode, variant, rule set: standard, Arcade or custom, 7.4), five records each, ordered by the mode's
metric (ties: the earlier date stays above). A finished, ranked run is offered to `Records::insert` with the date from
`grimoire.now()`. Quits and practice enter nothing. Lifetime counts (games per mode, pieces, lines, play time)
grow with every run.

### 7.9 Replays

A replay is the header (engine version, mode, variant, seed, the settings the run used, countdown, end time, the
final digest) and the input events: each `(t, action, down)` as a varint of the milliseconds since the last
event and one byte `action << 1 | down`. A 40-line race is about 2 KB, a 150-line climb about 10 KB. The app keeps
the **last run of each mode** and the **best run of each board** (`ReplayStore`, pinned); a replay over 32 KiB is
not kept. Replays play back at 1x on the play screen (8.3), and `verify` is how the tests prove determinism: a
session driven by random inputs at random times, replayed from its log, ends with the same digest.

**Old engines.** 0.3.2 changed how pieces enter (engine 3, 5.2 Entry). The rule is not a setting: it is the
engine's, kept in the header every replay and suspended run already carries. A replay or suspended run of engine
2 (0.2 to 0.3.1) plays by `Session::with_engine(start, 2)`, whose game has `Rules::enter_above` off, so its pieces
enter as they did when it was recorded and it ends on its digest (`tests/device_run.rs` plays a replay recorded on
the Manta under 0.2 to its end). Its snapshot is written as version 2, byte for byte as engine 2 wrote it, and a
resumed engine 2 run stays engine 2 to its end, its replay too. Records keep the engine they were set under. New
runs are engine 3. An engine older than ENGINE_OLDEST (2) or newer than this one is refused.

0.3.4's engine 4 adds the early direction and the Arcade control style (6.2). Engine 3's runs play without
either, so their replays and suspended runs end on their digests; a version before 0.3.4 refuses engine 4's.
0.3.7's engine 5 counts DAS, ARR and DCD in whole frames (6.2); engines 2 to 4 count microseconds as they were
recorded, and a version before 0.3.7 refuses engine 5's replays and suspended runs.
0.3.9's engine 6 ends a game at a lock only when the whole piece lies above the field (5.2, Top outs), and makes
the height setting's first choice, its default, 20 rows (22 moved to the setting's end). Engines 3 to 5's runs
keep the lock out of any cell above and 22 rows at that first choice (`Settings::rules_of`, `first_height`: a
replay keeps the setting's choice, not its rows), so they end on their digests; their snapshots keep version 3
and engine 6's are version 4. A version before 0.3.9 refuses engine 6's replays and suspended runs.
0.3.11's engine 7 makes the height setting's first choice, its default, 22 rows again (the owner's ruling of
2026-12-21, section 16) and offers 22 and 24 rows only. Engine 6's runs keep 20 rows at that first choice and 22 at
its third (`first_height`, `Settings::rules_of`): their replays and suspended runs are read with engine 6's three
choices (`Settings::decode_values_of`), so they end on their digests and are written back to the bit (`replay::
tests::an_engine_6_run_keeps_its_field_height_to_the_bit`). Engine 7's snapshots are version 4, as engine 6's.
Engine 7's replays and suspended runs may carry rubble from outside, written after the key events (17.2); an older
engine's are the same bytes as before. A version before 0.3.11 refuses engine 7's replays and suspended runs.
0.3.13's engine 9 gives the Arcade style turns and kicks of its own (6.3); a Standard run of it is engine 7's to the bit
but for the number (`arcade_runs.rs`, `a_standard_run_of_engine_9_is_engine_7s`). Engine 8 (0.3.12, never published)
played the style by delays of its own, and none of its runs plays any more, the Standard style's neither (`plays`): a
replay or suspended run of it is passed over as one from a newer version is, and nothing else in the save is lost. A
record made with it stays on its board, its row drawn as one without a replay (`Record::watchable`). The Arcade style of
engines 4 to 7, the two drop keys alone (6.2), plays back and goes on as it was recorded, with no finesse judged or
shown, as its fewest keys are held nowhere any more: a run of it suspended in any mode but the coach's comes back to the
same end, written again as a run suspended before 0.3.11 is; a coach run of it is refused (`tests/engine7.rs`, on what
engine 7's own code recorded in both styles in every mode). An Arcade game's snapshot is version 5.

**Taps in play** (`taps`, 0.3.8). The tap meter (8.3) reads the kept replays' taps of Left and Right: a hold of
one direction (its press and release, the other direction not held meanwhile: auto shift follows the newer, 6.2)
let go before it charged is a **tap**; one that charged (DAS after the press as the run's engine counts it,
`charge_at`: frames from engine 5, microseconds before), was let go within 50 ms of the charge and was followed
within 600 ms by a press the other way with no hard drop between is a **slip**, a tap that ran past DAS and whose
slide was taken back; any other hold that charged is a **slide**. The meter offers the shortest DAS longer than every
tap and slip. Taps made on their own run shorter than taps in play (the owner's, 2026-12-17: often under 30 ms on
the meter, 45 to 107 ms in play, slips 55 to 107 ms), so the offer reads play only. Runs of both
control styles are read, but none of engine 8's. The meter reads them all in the one call that opens it, some 300,000
instructions a KiB of the host's 30,000,000, so it reads the newest that fit in 44 KiB together (`READ_MAX`; a save may keep
256 KiB).

**Runs whose keys came in steps** (0.3.14). A keyboard read ten times a second gives every key the time of a reading: in
such a run a tap lasts nothing or a whole step, some 100 ms, and its true length is not there. Read as any other, it
would offer a DAS longer than its step for as long as it is kept, long after the keyboard is read as it should be. So
`taps::in_steps` looks at a run's keys 40 at a time, each stretch half over the one before, at the gaps between them (those
of 25 ms to a second). A stretch came in steps when no two keys are nearer than 40 ms but those of one reading (5 ms or
less apart: one gap in fifteen at least, and twice as many as gaps of 6 to 24 ms, which no reading makes), and nine gaps of
ten are within a fifth of a whole number of steps.
A run with one such stretch is not read, only counted (`Taps::stepped`), and the meter says so in one line: a run paused
while the keyboard was read late and gone on with after (Continue) holds both kinds of keys, and its first ones would still
offer the step. The keys of one reading keep a slow player's run in: taps all about as long as each other are near one step
of that length too, but no key comes with another there, or many come nearly so (a drop pressed as the direction is let go).
It takes 20 gaps to tell, some ten pieces: a
shorter run is taken as the last one told before it, or the first after it. Measured on the owner's kept runs, a stretch
from every key on: 1,592 of 1,617 told where the keys came in steps, none of 32,677 where they did not; and with the first
tenth or more of a run put in steps of 102 ms, all 23 runs. Not told: a slow player's keys in steps when no tap is shorter
than some 80 ms, until enough of them share a reading; a tap read as one step is then near its own length.

### 7.10 Settings (ids are stable forever)

Values are `u32`. A Choice's value is its index. Ranges clamp on load and on `set`.

| id | setting | page | scope | kind and range | default |
|---|---|---|---|---|---|
| 1 | DAS | Handling | Handling | 50..500 ms, typed | 70 |
| 2 | ARR | Handling | Handling | 0..200 ms, typed; 0 "Instant" | 0 |
| 3 | Soft drop factor | Handling | Handling | 1..41 x, 41 "Instant" | 20 |
| 4 | DCD | Handling | Handling | 0..200 ms, typed | 0 |
| 5 | Control style | Handling | Handling | Standard, Arcade (6.3) | Standard |
| 10 | Lock delay | Rules | Rule | 100..2000 ms, typed | 500 |
| 11 | Move resets | Rules | Rule | 0..31, 31 "No limit" | 15 |
| 12 | Entry delay | Rules | Rule | 0..500 ms, typed | 0 |
| 13 | Line clear delay | Rules | Rule | 0..1000 ms, typed | 0 |
| 14 | Hold | Rules | Rule | toggle | on |
| 15 | Previews | Rules | Rule | 0..6 | 5 |
| 16 | Initial rotation | Rules | Rule | toggle | off |
| 17 | Initial hold | Rules | Rule | toggle | off |
| 18 | 180 rotation | Rules | Rule | toggle | on |
| 19 | Kicks | Rules | Rule | Standard kicks, No kicks | Standard |
| 20 | Randomizer | Rules | Rule | 7-bag, 14-bag, Classic (random with history) | 7-bag |
| 21 | Twists | Rules | Rule | T piece, All pieces, Off | T piece |
| 22 | Field height | Rules | Rule | 22 rows, 24 rows (engine 6, 0.3.9 and 0.3.10: 20, 24, 22 rows) | 22 rows |
| 30 | Ghost piece | Looks | Look | toggle | on |
| 31 | Ghost style | Looks | Look | Outline, Dots, Corners | Outline |
| 32 | Block skin | Looks | Look | Tones, Hollow, Dotted, Symbols, Solid | Tones |
| 33 | Grid | Looks | Look | None, Dots, Lines | Dots |
| 34 | Board size | Looks | Look | 60..100 %, step 5 | 100 |
| 35 | Light on dark | Looks | Look | toggle | off |
| 36 | Show time | Looks | Look | toggle | on |
| 37 | Show lines | Looks | Look | toggle | on |
| 38 | Show pieces per second | Looks | Look | toggle | on |
| 39 | Show keys per piece | Looks | Look | toggle | off |
| 40 | Show attack | Looks | Look | toggle | off |
| 41 | Show level and score | Looks | Look | toggle | on |
| 42 | Show clear words | Looks | Look | toggle | on |
| 43 | Hold size | Looks | Look | Small (1/2 of a board cell), Standard (3/5), Large (4/5), As the board (a whole cell) | Standard |
| 44 | Hold place | Looks | Look | Left, top; Left, bottom; Right, above Next; Right, below Next | Left, top |
| 47 | Next size | Looks | Look | Standard (the first 3/5 of a board cell, the others 1/2), Large (4/5, 3/5), Larger (a whole cell, 4/5), As the board (every one a whole cell); smaller where the column cannot hold them (8.4) | Standard |
| 45 | Wallpaper | Looks | Look | None, Marigolds, Papel picado, Candles, Talavera tiles, Petals (the menus', 8.8) | Marigolds |
| 46 | Screen border | Looks | Look | None, Verja, Catedral, Tracería (the menus', 8.8) | Verja |
| 48 | Finesse | Looks | Look | Percent and faults, Percent, Faults, Off (7.14) | Percent and faults |
| 50 | Screen pace | Screen | Screen | 50..400 ms, typed (held to the host's floor: 50 plays as 100 on a host whose floor is 100, 8.5) | 200 |
| 51 | Screen clean | Screen | Screen | At pauses only, Every 10 lines, Every 20 lines, Every 40 lines | At pauses only |
| 52 | Keep the board fast | Screen | Screen | toggle (the pulse, 8.5) | on |
| 60 | Language | General | General | English, Español | English |
| 61 | Countdown | General | General | toggle | on |
| 62 | Restart by holding | General | General | toggle (hold R 0.4 s; off: at once) | on |
| 70 | Vigilia: goal | Mode(Vigilia) | ModeOption | 150 lines, Endless (the variant) | 150 lines |
| 71 | Vigilia: start level | Mode(Vigilia) | ModeOption | 1..15 | 1 |
| 72 | Vigilia: gravity curve | Mode(Vigilia) | ModeOption | Standard, Gentle, Steep | Standard |
| 73 | Carrera: lines | Mode(Carrera) | ModeOption | 20, 40, 100 (the variant) | 40 |
| 74 | Carrera: gravity | Mode(Carrera) | ModeOption | None, Slow, Climb, Instant | Slow |
| 75 | Vela: minutes | Mode(Vela) | ModeOption | 2, 3 (the variant) | 3 |
| 76 | Ofrenda: gravity | Mode(Ofrenda) | ModeOption | None, Slow, Climb | Slow |
| 77 | Cripta: rows | Mode(Cripta) | ModeOption | 10, 18, 100 (the variant) | 10 |
| 78 | Tierra: pace | Mode(Tierra) | ModeOption | Calm, Standard, Fierce (the variant) | Standard |
| 79 | Taller: gravity | Mode(Taller) | ModeOption | None, Slow, Level, Instant | Slow |
| 80 | Taller: level | Mode(Taller) | ModeOption | 1..20 | 1 |
| 81 | Taller: rubble | Mode(Taller) | ModeOption | 0..18 rows | 0 |
| 82 | Taller: undo | Mode(Taller) | ModeOption | toggle | on |
| 83 | Escuela: gravity | Mode(Escuela) | ModeOption | None, Slow | None |

A new setting takes the next free id and one row of `setting_defs()`; the pages, the storage and the clamping follow
from the table. Hold size and place, the wallpaper and the screen border (43 to 46, 0.3.0) are Looks: they never
move a run to the custom board. A save written before the screen border reads every value it holds unchanged and
takes Verja, the default, for the border (`a_save_from_0_3_0_reads_unchanged_and_the_border_round_trips`). Block
skin 3 was the Calavera skin until 0.3.0; a save that holds it reads as Symbols, the skin that took its number. The
variant settings (70, 73, 75, 77, 78) remember the variant last chosen on the mode's intro page; `Start.variant` is
what a run uses, and `rule_set` ignores them. Previews and field height are Rule settings, so changing them
moves a run to the custom board; ghost and every Look are not. Finesse (48, 0.3.11) is a Look, the last row of the
Looks page, and the one setting neither a replay's header nor a suspended run carries (`encode_values` leaves it
out, 7.14): it is the watcher's choice, not the run's, so a replay's bytes are what they were before it. A save
written before it has no id 48 and reads the default.

**What the Arcade style decides** (0.3.13, `SettingId::set_by_arcade`): 180 rotation and Kicks (18 and 19), and nothing
else. Its runs read neither, so neither makes one custom. With the style chosen the Rules page shows the two as words in
their place, not to be changed: "180 rotation: a left turn (Arcade)", "Kicks: a column right, or else left (Arcade)". Every
other row is the player's own, shown and changed as in Standard. The player's values of the two stay as
they are and are back with the Standard style. "Reset this page" leaves them too while the style is chosen, as the page
says nothing of them (`a_page_reset_in_arcade_leaves_what_it_does_not_show`). That each row changes what the next run
does: `with_arcade_chosen_each_row_changes_the_next_run`.

**Typed settings** (0.3.0). Every setting in milliseconds (DAS, ARR, DCD, lock delay, entry delay, line clear
delay, Screen pace: `SettingDef::typed()` answers their range) is typed in on the number pad (8.3), any whole
number in its range: the owner found stepping them with "-" and "+" a hassle. None needs a step: the engine counts
in microseconds (DAS, ARR and DCD in whole frames from engine 5, 6.2, and their fields show the frames a value
counts) and the pacer works at every pace from 50 to 400 (its property test runs odd paces such as 73,
137 and 333). Their table steps are 1 (big 10); the app never steps them. A value means what it meant: a save
written before 0.3.0 reads unchanged (`settings_saved_before_0_3_0_read_unchanged`).

**Handling defaults for e-ink** (0.2.1). The panel shows a move about 0.3 s after its press, and a tap lasts 50 to
120 ms. The defaults before 0.2.1 (DAS 133 ms, ARR instant, handling's own `HandlingConfig::default`) suit a fast
screen: on the Manta a tap at DAS 50 charged and went to the wall, and a press held until its first step showed
crossed the board (the owner's run of 2026-12-14: 27 of 54 moves to the wall; `crates/play/tests/device_run.rs`
plays its replay). So the game's defaults are `DAS_DEFAULT_MS` 300 and `ARR_DEFAULT_MS` 100: a tap is one column,
a press held until its step shows is a column or two more. The range stays 50..500 for players who want speed.
Old data keeps its meaning:

- `Settings::encode_values(changed_only)` always writes the Handling rows, so a replay or a suspended run no
  longer depends on whichever defaults a later version has.
- Replays and suspended runs written before 0.2.1 lack the Handling rows at their defaults; they decode onto
  `Settings::replay_base()` (the defaults with the old handling), so they play as they were played and the
  engine version stays.
- A save written before 0.2.1 has no Handling mark (`HANDLING_MARK` 0xfe at the end of the settings section): its
  Handling page takes the new defaults once, on load; the mark is written from then on, and a value set later
  is kept.
- 0.3.3 lowers the defaults to DAS 100 ms and ARR 10 ms (the owner's ruling of 2026-12-16) and writes the mark
  as 2. A save marked 1 (0.2.1 to 0.3.2) whose DAS and ARR are still exactly that era's defaults (300, 100)
  takes the new ones once, on load; any other value is kept.
- 0.3.4 sets them to DAS 70 ms and ARR instant (the owner's ruling of 2026-12-16) and writes the mark as 3. A
  save whose DAS and ARR are still exactly the defaults of the version that marked it (mark 1: 300 and 100;
  mark 2: 100 and 10) takes the new ones once; the same pair under another mark was set by the player and is
  kept.
- 0.3.7 sets DAS to 100 ms, six frames (the owner's ruling of 2026-12-17: "set the default at 100"), with ARR
  instant, and writes the mark as 4. A save still at 70 and 0 under mark 3 takes them once; 70 under mark 4 was
  set by the player.

**The field height of an older save** (0.3.11). Engine 6's height setting (0.3.9 and 0.3.10) offered 20, 24 and
22 rows, 20 first; engine 7's offers 22 and 24, 22 first. A settings section written by 0.3.11 or later ends with a
second mark, `HEIGHT_MARK` (0xfd, value 1) after the handling mark: its height is engine 7's choice. A section
without it holds engine 6's choice (or, before 0.3.9, one of 22 and 24) and is carried over once, on load: 20 rows
become 22, 22 and 24 stay (`a_height_written_by_0_3_9_or_0_3_10_is_carried_over_once`); the next save writes the
mark.

**Default bindings** (`Bindings::defaults`; evdev codes; key 1, key 2, pad 1, pad 2):

| action | key 1 | key 2 | pad 1 | pad 2 |
|---|---|---|---|---|
| Move left | Left 105 | | D-pad Left 546 | |
| Move right | Right 106 | | D-pad Right 547 | |
| Soft drop | Down 108 | | D-pad Down 545 | |
| Hard drop | Space 57 | | D-pad Up 544 | |
| Rotate right | Up 103 | X 45 | East 305 | North 307 |
| Rotate left | Z 44 | Left Ctrl 29 (2.3) | South 304 | |
| Rotate 180 | A 30 | | West 308 | |
| Hold | C 46 | Left Shift 42 (2.3) | L1 310 | R1 311 |
| Pause | F1 59 | P 25 | Start 315 | |
| Restart | R 19 | | Select 314 | |
| Undo (practice) | U 22 | | L2 312 | |

(2.3): a lone modifier reaches no app under Grimoire 2.5; the slot is kept for the day it does.

### 7.11 The save file (`state/runtime.bin`)

```text
magic    4 bytes  "GSAV"
version  1 byte   1
sections, each:   tag u8, length u32 LE, payload, check u32 LE (FNV-1a 32 of the payload)
  1 SETTINGS  (id u8, value varint) pairs; unknown ids skipped, missing ids take their default; then
              (HANDLING_MARK 0xfe, n) since 0.2.1 and (HEIGHT_MARK 0xfd, 1) since 0.3.11 (7.10)
  2 BINDINGS  (action u8, slot u8, code u16 LE) triples; a missing triple takes its default; code 0 = empty
  3 RECORDS   (mode u8, variant u8, standard u8 (else custom), count u8, then per record: length u8 and its
              fields in Record's order, varints; a longer entry from a newer version is read for the fields known)
  4 REPLAYS   (id u16, pinned u8, length u32, the replay's bytes)
  5 SUSPEND   (engine u16, Session::encode bytes; from engine 7 on they end with the finesse count, 7.14)
  6 LIFETIME  varints: the games of modes 0 to 7, pieces, lines, play_ms, then (0.3.10) the games of mode 8, so
              an older version reads its own fields as before and skips the rest
  7 COACH     (0.3.10) format u8 (1), count u8 (2), then each book (half turns off, then on): the default
              program's next drill varint, the count of places marked varint, per place its index u8, mistakes
              varint, streak u8. Written only once a book holds something; a file without it reads as two
              empty books (`a_file_without_the_coach_reads_with_empty_books_and_writes_none_until_there_is_one`)
  8 RECORDS_ARCADE  (0.3.12) the Arcade boards, laid out as 3 (its standard byte is 1); only once there is one
  9 COACH_ARCADE    (0.3.12) the Arcade style's one book, laid out as 7 (its count is 1); only once it holds
              something
```

A section whose check fails, or that does not parse, takes its defaults; a tag this version does not know is
kept as it was and written back: so 0.3.11 keeps 8 and 9 for the next version, though it plays Arcade its old way. The
file is at most 256 KiB; replays give way first (`SaveFile::encode`).

Section 5 names the engine of the run in it (its first two bytes), not that of the version that writes the file, so an
older version still finds a run of its own that a newer one had in hand. **Going back a version** loses one thing: a run
finished in 0.3.11 drops the replays of the Arcade records of its mode, which 0.3.11 cannot see are held (the records
stay, in section 8).

### 7.12 Tests the lane writes

Every mode's rules (ends, goals, levels, timing switches, rubble top-up, rising rubble, falls, grades with decay
and the title); points and attack tables; records order and ties, standard and custom; replay round trip and
`verify` over 200 random sessions per mode; `GameClock` across the u32 wrap, pauses and a gap; the save file
round trip, a damaged section, an unknown section kept, the size cap; settings clamping; every `SettingId` has
one def and the ids are unique; every `TextId` has English and Spanish with no em dash; the gravity table against
the formula. The coach (7.13): the solver (`finesse.rs`), key counting, the programs and a book's round trip in
the save (`tests/coach.rs`). Finesse in every mode (7.14): the short cut and the decision against the full search
over random boards, the decision's moves against the engine's, the place of a lock, what is judged and what is not,
the count across a hold, a suspend, a replay and a versus seat (`finesse.rs`, `tests/finesse.rs`,
`tests/versus.rs`). The Arcade style's are in 6.3.

### 7.13 The finesse coach (Escuela, 0.3.10)

The owner's ask (16, 2026-12-18): a mode that shows the fewest keys that land each piece, by the player's control
style; a program that starts with every piece in every place in order, the keys shown for each, and later drills
what the player gets wrong most. `finesse.rs` holds it all; the session deals it; the app shows it.

- **Places.** A place is a piece's cells at rest on the empty field: one for each distinct shape of its four
  rotations and each column it fits, 162 in all, in program order I (17), O (9), T (34), S (17), Z (17), J (34),
  L (34); within a piece by shape (spawn, right, half, left, a shape already seen skipped), then from the left
  (`spot`, `spot_of`, `first_of`).
- **The solver** (`solve(&Rules)`): a search over one key at a time from where the piece enters (after its entry
  drop), each key the engine's own move through `Rules::fits`, `entry_drop` and `turned` (5.1), so the kicks, and the
  Arcade style's entry and turns, are the engine's, never a copy: tap left or right, hold left or right to the wall
  (DAS), turn right, left, half (when the rules allow it; in the Arcade style the 180 key is a second left turn). A
  place is reached where the piece rests dropped straight down from a state. The first paths to reach a place are its
  fewest; among them, fewer turns, then turns before shifts, then taps before holds (the `Move` order). A turn first
  may be **held while the piece enters** (initial rotation on): the path says so when the turned entry is where the
  turn after the entry puts it. With half turns on the longest path is 3 moves (4 without: a flipped T, J or L is two
  turns). It stops for a piece once each of its places is reached. Cost (measured 2026-12-21, wasmi's fuel): 3.9M fuel
  (13% of a call) in the Standard style and 3.7M in the Arcade style, once at a run's start and at a resume
  (`Session::with_engine`), the coach's and every other run's (7.14): some 11 ms at the Kindle's 350,000 fuel a ms
  (9).
- **Keys** (`Solution::keys`): a path's moves, then the style's fast way down: Standard, Hard drop (one key); Arcade,
  the drop key then Soft drop (two: the drop key takes the piece to the floor and does not lock it, and Soft drop locks
  a piece at rest at once, 6.3). **One number a place** (`Solution::fewest_moves`): its fewest moves in the air,
  whichever way the lock drops. In the Arcade style moves may follow the drop key, but on the empty field they save
  none: a turn there kicks a column at the walls alone (7.15). Kicks never change the fewest moves on the empty field
  (tested with standard kicks and none), and the books keep no counts, so the Standard style's books are kept per
  half-turn setting only (initial rotation only lets a turn be held earlier); the Arcade style, whose turns and places
  are its own, has one book.
- **Counting** (the session, as each press comes): a lock's presses as two counts, as handling counts presses (6.1),
  a key once however long it is held (a hold to the wall is one), two keys at the same moment two: its **moves**,
  presses of left, right and the turns (and of hold, off here, which does nothing: a key wasted); and its **drop**,
  presses of the hard drop key and of Soft drop, each counted on its own (`LockPresses`). A press in the countdown
  or an entry delay counts for the drill to come. A key still held from the last lock into this piece's entry counts
  for it too, once, when it acts on it: a turn held into the entry (initial rotation) that turns it; a direction
  that moves it (its early column, a charged hold's trip to the wall); Soft drop that drops it, in the Arcade style only
  when it locks it. (The press that locks an Arcade piece is most often still down as the next one enters, and at 20 x
  has taken it a row down after 50 ms: no drop of that piece's, which has its own press to come.)
- **The judge** (`finesse::clean(presses: LockPresses, fewest: u8, arcade: bool) -> bool`, public and pure: the coach
  judges each drill with it, and finesse in every mode each lock, 7.14: one judge). Clean is no more moves than the
  place's fewest and a drop of the style's own (`LockPresses::drop_is_clean`): Standard, the hard drop and Soft drop
  together at most once (a soft drop and the lock delay's wait stand for the hard drop; a soft drop then a hard drop
  is two, a fault); Arcade, the drop key at most once and Soft drop at most once (Soft drop held alone; the drop key
  then Soft drop; the drop key and the wait for the lock). Anything else is a fault: a wasted move with either drop,
  Soft drop twice, the drop key twice. Fewer moves are clean (a turn on the floor or while falling, the lock delay's
  wait, Slow gravity, a hold let go between repeats, 7.15). A drill is **right** when the piece rests on its place and
  its presses are clean; `Drill::judged` keeps it as keys and a fewest (the fewest with the drop the player used), so
  `Drill::correct` says the same, the drill and the book unchanged in the save. (The Arcade style of engines 4 to 7 is
  neither solved nor judged: 7.9.)
- **Chords.** Two keys at once are faster, never fewer, and safe only in open air: near a wall or the stack a turn
  may kick or a shift stop by which comes first, and a Bluetooth keyboard may send both in one report. The intro's
  help says so (`Str::CoachHelp`; with Arcade chosen, `Str::CoachHelpArcade`: what its two drop keys do).
- **The program** (`Program::next_for(book, seed)`): the default program, every place in order, from the book's
  bookmark (`Book::next`) until it has been played through once; then the **weak** places (missed, and not yet
  right three times in a row since), the most missed first, grouped by piece in round robin, each as many times as
  its streak lacks, padded to 21 drills with places drawn at random; with nothing weak, a review of 4 places a
  piece. A run's drills go into the book of its rules when it ends or is quit (`Book::record_run`);
  a quit moves the bookmark past the drills it played. Play in the other modes goes into it too (7.14).
- **The run**: the program deals its pieces through `Game::put_next` (the previews show only the program's), the
  board is emptied after each lock (`Game::clear_board`), a top out (never expected) restarts the board. The run
  ends at the program's last drill, as a goal. Hold and initial hold off, the randomizer fixed (7.4), and no ghost
  in any style, whatever setting 30 says (`Session::view`; the owner's words of 2026-12-21, section 16). Gravity
  None or Slow (setting 83). No records; no replay (the program is not in the replay's header). The counts are the
  coach run's own, outside the game a replay's digest hashes. A suspended run keeps the drill in play's counts (a
  layout marked by the top bit of its first byte); one suspended by an earlier build comes back with that drill's
  presses before the suspend forgotten, but for a held turn's.
- **The save** keeps `CoachBooks` (section 7, 7.11). Empty books keep nothing on the heap (a player who never opens
  the coach, and has had no piece judged in play (7.14), pays for it nowhere: the pace test compares two runs' fuel
  call for call, `tools/host-sim/tests/pace.rs`).
- **The app** (8.3, 8.4): the place's outline in the well, the keys in the Notice zone under a KEYS caption, as the
  player bound them (Settings > Controls' names; the controller's when the last game key came from one), with arrows
  for the arrow keys and the D-pad, a bar for a hold to the wall (`|Left`, `Right|`), brackets for a turn held as the
  piece enters (`[Up]`); the Arcade style's drop reads "[↑] Space ↓"; then the last drill's result ("Fewest keys",
  "4 keys, fewest 2:", "Wrong spot:") and, when it was not right, its place's keys, as many as the line says: in the
  Arcade style without the drop key where the fewest is soft drop's alone (`Keys::as_many`). Results: the drills with
  the fewest keys over those done, time, keys a piece, and the three places missed most with their keys.

### 7.14 Finesse in every mode (0.3.11)

The owner's ask (16, 2026-12-21): a finesse counter in every mode, on by default, as a percentage and a number, or an
option. Every lock of every mode but the coach's is judged by the coach's own judge against the fewest moves that
bring the piece to rest where it did, counted and solved as the coach counts and solves them (7.13, `finesse.rs`);
the play screen and the results show how many were clean. Escuela keeps its own count and display (7.13): there
nothing more is judged. Every run of engine 7 on counts (a run started, resumed or played back by 0.3.11 or later),
but for the Arcade style of engine 7, which is judged no more (7.9); a versus seat's too: each seat judges its own
locks, and nothing of it goes on the wire (17.5) or into a round's proof (17.6: the replays, keys only, which play back
to the same count).

- **The place of a lock.** The session keeps the board each piece entered on (a copy at its `Spawned`, 400 bytes)
  while nothing but the piece moves on it, and at its `Locked` finds the piece's cells as the board now less that
  copy. The game has already run the rest of the lock's call by then, so where the lock's full rows have gone
  (no line clear delay) they are put back first, from `LockReport::cleared` (`locked_cells`).
- **Judged**: a place a straight drop reaches on the board as it is: the piece's shape dropped straight down its own
  columns from above the stack rests there (`rests_from_above`). **Not judged**, neither clean nor a fault: a tuck (a
  place under an overhang, which a straight drop does not reach), a twist or a mini twist (the lock's spin, 5.2), a
  lock whose decision passes its work's cap (`DECIDE_MAX`, below), a piece moved by rubble arriving under it (rows
  that came while it was in play, which carry it up with the stack, 5.2; a restarted board likewise), and a piece
  that enters with no time for its fewest moves (**Room**, below), as at instant gravity (Catrina from 100 lines, the
  Instant gravity of Carrera and Taller: it is on the stack as it enters). Rows that come at the very moment a piece
  enters (the dig race's top-up after the clear that let it in) make the game enter it again over them
  (`Game::add_garbage`), and it stays judged, on that board.
- **Room** (engine 9, 0.3.13). The search has no clock, as the coach's has none, so where a piece falls fast onto a
  high stack it finds moves nobody can make before the piece is down beside its place, and a count that calls those
  the fewest is not certain. So a piece is judged only if it enters with at least **3 frames of room**, in either
  control style: the rows from two under the field's top (where the lowest cells of a piece turned upright are as it
  enters) down to the stack's highest cell, as it enters, times the time a row takes to fall (`Judge::in_time`, asked
  as a piece enters, as rows come in at that very moment, and after practice's undo). A piece with less is left out
  clean or not, so the percent leans neither way; one with no gravity is judged over any stack, one at instant gravity
  over none. Runs of engines 2 to 7 keep the verdicts they had, which leave out instant gravity alone. The highest
  stack a piece is judged over at ARR 0 and DCD 0, the defaults, on the field of 22 rows (on the one of 24, two rows
  more; "-": not judged):

  | level | 1 to 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 to 20 |
  |---|---|---|---|---|---|---|---|---|---|
  | rows | 19 | 18 | 18 | 17 | 15 | 12 | 8 | 0 | - |

  | Catrina, lines | 0 to 39 | 40 to 59 | 60 to 79 | 80 to 99 | from 100 |
  |---|---|---|---|---|---|
  | rows | 19 | 19 | 16 | 7 | - |

  **With ARR or DCD** a direction held to the wall, one move of the search's, takes time of its own: the piece moves a
  column once DCD is over and then one each ARR, and the farther wall is four columns away at most as it enters. So a
  piece needs DCD's frames more, and three times ARR's: 3 + DCD + 3 ARR frames of room in all, the player's own settings
  (6.2 counts the frames). DAS adds nothing: a direction can be charged before the piece enters. With ARR 33 ms (2
  frames, so 9 of room) a piece is judged over up to 17 rows at level 10, 14 at 12, 11 at 13, 6 at 14, and none from 15
  on.
  **Measured** by a search with the clock in it: every place a straight drop reaches and the judge decides (five moves
  or fewer), and whether some play, its keys at least a frame apart, brings the piece there in the judge's fewest.
  Standard (2026-12-21), with the default handling, three in ten of the boards with other rules (initial rotation, no
  half turns, no kicks): the most room at which a place could not be played was 2.4 frames (at level 17), so the limit
  stands 0.6 over it. Then, the number fixed, on boards of new seeds (stacks of a good player, of a careless one, over
  rubble, and at random with holes, on both fields, seven in ten within four rows of the highest judged), every speed
  from level 8 to the last one judged and Catrina's from 20 lines on, at least 350,000 places each: 7,000,000 places,
  and none that could not be played; again with a DAS of 150, 200 and 500 ms, 100,000 places each at levels 11, 13, 14,
  15 and 16: none. Arcade (2026-12-22), at levels 8 to 19 and in Catrina's sections, on both fields, one board in
  seven with initial rotation: 1.8 frames at the most with a DAS of 3 frames and of 8 (1,170,000 places each), 1.7 with
  one of 30 (118,000).
  With ARR and DCD (2026-12-22, `finesse/reach.rs`: every play of a piece, frame by frame, through the handler and the
  engine's own moves; 9,259 of its plays, played again in real runs, all landed where it says, and of the 6,236 judged
  none was a fault): on boards of either style with a DAS of 50 to 200 ms and ARR and DCD at random up to their longest,
  a third of them at 0,
  each at a random level with room for 100 to 130% of what it needs, 1,848,597 places and none out of reach; with 90 to
  100% of it, 96 of 1,851,880. `a_judged_pieces_fewest_moves_can_be_played` does the first again on 500 boards in the
  gate, and `cargo test --release -p game-play --lib -- --ignored fewest_moves` at length.
  **What it leaves out**, in a climb by a simulated player (the least where the stack is kept low, the most where a
  column is kept open for quads): of the first 150 lines, levels 1 to 15, up to 8% of the pieces; of 200 lines, levels
  1 to 20, 20 to 30%.
- **Keys**, counted exactly as the coach counts them (`KeyCount`, the coach's own, the one place a run counts a
  piece's presses): the presses since the last lock, as handling counts presses (a hold to the wall one key, every tap
  and turn one, the drop's one, two in Arcade, a soft drop in either style), and a turn held from the last piece into
  this one's entry (initial rotation) once more, as moves and the drop apart (`LockPresses`). The drops and hold are no moves: the search's alphabet is the coach's seven. Hold is no
  key of a piece's, whenever it is pressed (an initial hold's press, made before the last lock, is not that piece's
  either), and it ends a count as a lock does: the keys pressed on a piece that is then kept do not carry to the piece
  that comes out. A hold made as the piece enters does the same to the keys pressed in the wait before it, wasted ones
  too: they were the kept piece's. **Clean**, by the coach's judge (`clean`, 7.13): no more moves than the fewest for
  the lock's own way of dropping, and a drop of the style's own; a **fault**: more, or another drop. Fewer is clean,
  as in the coach (a direction held from the last piece moves this one with no press; the lock delay locks a piece
  never dropped).
- **The fewest moves, exact.** The coach's moves, made one piece's on a board: from where the piece enters (after its
  entry drop), one key at a time, each key the engine's own move; each state's place is where it rests dropped
  straight down. With initial rotation a turn held while the piece enters is one more first key (on the empty field
  it is the turn it replaces, 7.13; on a stack it may not be). Where the piece has no room as it comes, that turn is
  the only first key: it enters turned or not at all (the runs of engine 7 and older are still judged from the place it
  never stood in, as they were). **The short cut.** A search on a board takes the same
  steps as the empty field's unless a place the empty field's search found free is taken on the board: the places it
  tried and found taken are walls, floor and ceiling, taken on every board. Each piece's free places lie at or above
  its **band**, the lowest row any of them touches (`Solution::low`, found by the coach's solve as it goes). Where
  the stack is lower than the band (`Board::height() <= low`) the board's search is the empty field's, step for step,
  so the piece's fewest moves with no drop key to the place of its shape and columns are the coach's solved table's
  (`Solution::fewest_moves`): a lookup. Otherwise the board decides.
  **After the Arcade style's drop key** a piece can still move and turn, and the search does not follow it there: what
  it could do depends on how long a row takes against the player's own DAS and ARR (a slide over a gap holds it or
  not), so no fewest counted that way would be certain. A turn down on the stack may kick a piece a column and save a
  key, and such a play is clean, as fewer always is. So the count leans the player's way there (at one or two places in
  a hundred on a high stack a key more would pass too), and no play of the fewest keys is ever called a fault.
- **The decision** (`fewer_than`): not the fewest, but whether fewer moves than the lock's own reach its place, as a
  clean lock needs no more. Every place of the piece at once, as bits: a row of the field (the board's 10 columns and
  3 a side) a 16-bit mask, by rotation, and by rotation a mask of the rows that hold any. One level a move from the
  entry: each key's move from every place of the last level (`Field::every_move`: the four shifts in a few operations
  on the mask, the turns kick by kick in the engine's order, each place to the first that fits; a hold moves while
  the next place fits, a fall while the next row fits, as the engine does, so places the piece does not fit, as where
  it enters, move as they do). Only to the level of the lock's moves less one, stopping at the first level whose
  places reach the lock's (a place at or over it in its column, where nothing stands over the cells); if none does,
  the lock is clean. No move is tried that cannot reach the place with the moves left (a turn to a rotation the place
  has; a kick lifts a piece two rows at most). The Arcade style's turns go through the same step, with their states and
  their three tries (6.3), and the turns it refuses for what stands in the middle column of the box taken out of the
  mask first (`Field::refused`: the four cells looked at as a page is read, a row of places at once). Where the piece
  fits is worked out a row at a time, as the levels need it, from the board's rows as masks (`Board::rows`), the rows
  above the stack and under the ceiling at once. Nothing is allocated. `a_decisions_moves_are_the_engines` holds every
  move to the engine's (`Move::apply`) at every place of every piece, where it fits or not, on random boards under
  every set of rules a move depends on (half turns, kicks, the field's height, the entry rule; the Arcade style at
  both heights). `every_verdict_is_the_full_searchs` holds the short cut and the decision to the full search of the
  one piece on the board (the tests' own, `full_search`), over random boards under every set of rules the table
  depends on (half turns, kicks, initial rotation, the field's height and the entry rule, 32; and the Arcade style at
  both heights, with initial rotation and without): below the band the table's fewest moves are the board's; every
  lock's verdict, by the table or decided, is the one the full search's fewest give, of 0 to 5 moves and 8, but a few
  in a thousand at most that pass the cap (not judged). Past the band the fewest differ now and then, which is why the
  board decides there.
- **Its work has a cap**, counted as it is done in steps of about a hundred fuel each (`Work`: a row of places moved
  by every key, 3; each kick tried, 1; a row of where the piece fits worked out, 4; a row of the stack, 3; a row of
  new places sorted, 2, counted before it is; a level, 16). Past `DECIDE_MAX` (1,100 steps) the lock is not judged,
  neither clean nor a fault: a decision stops there, over it by one row's moves at most.
- **The table** is the coach's `solve` of the run's rules, once at the run's start (a start, Again, a restart, a resume
  and a replay's playback): 3.9M fuel (13% of a call) in the Standard style and 3.7M in the Arcade style, in the call
  that starts the run, as the coach's. (0.3.11's took 13.4M in the Arcade style, searching with the drop key too.)
- **The cost of a lock** (measured again for 0.3.13, 2026-12-22, wasmi's fuel as the simulator counts it, against the
  30M of a call; the slow devices of 9, 40,000 and 25,000 fuel a ms): the whole of a lock's judging (the place, the
  lookup or the decision), over 400 random boards 19 to 24 rows high, at each place a straight drop reaches, with the
  presses of its fewest moves and of one more:

  | style | locks | mean | worst | by the table: mean, worst | on the board: share, mean, worst | not judged |
  |---|---|---|---|---|---|---|
  | Standard | 710,946 | 14,900 | 79,700 | 10,100, 19,000 | 35%, 23,700, 79,700 | none |
  | Arcade, either way of dropping | 643,476 | 13,500 | 51,600 | 10,100, 12,500 | 28%, 22,200, 51,600 | none |

  So none takes more than 80,000 (3.2 ms on the slower device, under 0.3% of a call). With nine and ten moves at every
  place (60 boards) Standard takes at most 78,800 and Arcade 53,300, all judged. `locked_cells` looks only at the rows
  a piece at rest can reach (four over the board it entered on), by their masks, and the board's height is taken once a
  lock. A session's calls cost the same in either style (twenty climbs of sixty pieces each, a pass every 16 ms): 1,400
  a pass on average, 3,900 to 4,200 a key, 47,000 to 50,000 a lock, the next piece's entry in it, and 118,000 at most.
- **Two numbers** (`Stats::finesse`, `Finesse`): the **clean percent**, pieces judged clean of pieces judged, a whole
  number rounded down, so 100 only with no fault, and a dash before the first judged piece; and the **faults**,
  pieces judged at fault (pieces, not extra keys).
  A climb's last levels are not judged (**Room**), so there both stand still and say what the pieces before them were;
  the results say of how many pieces they speak.
- **The setting**, Looks > Finesse (id 48, 7.10): Percent and faults (the default), Percent, Faults, Off. It changes
  what is shown, never what is judged: every run counts. A Look: no rule, no record's board, no replay. A replay's
  header and a suspended run leave it out, so a replay's playback shows its counts as the one watching has chosen.
  Escuela lists it among the settings the mode sets, as it does the ghost.
- **Shown** (8.4): one statistic in the column, after those shown by default (after pieces per second), FINESSE over
  "97% 3" (Percent and faults), "97%" (Percent), FAULTS ("FALLOS") over "3" (Faults), "-" for the percent before
  the first judged piece. It is part of the Stats zone: its numbers change in the call that runs the lock and go out
  when the pacer next sends the Stats zone (8.5), never in a zone or a pass of its own. The results show "finesse 97%
  of 180" and "faults 3" among their statistics, or "faults 3 of 180" alone, as the setting says: 180 the pieces judged
  (a dash, and "faults 0 of 0", where none was). A replay's playback is a session of the replay's keys,
  so it judges every lock again and shows the same numbers.
- **A suspended run** of engine 7 (0.3.11, never published) carries the count after its versus flag: the
  pieces judged and at fault, the count of the piece in play, and whether its board is still the one it entered on
  (7.11). A run of engine 7 suspended before 0.3.11 counted (its layout ends at the flag) resumes without a count,
  and so do one of an older engine and one of engine 7's Arcade style, which is written back without the count it came
  with: no finesse is shown for it. Practice's undo goes back to a piece's entry with
  the counts as they were then, and counts its keys afresh.
- **The coach learns from play** (0.3.11). Each lock judged with the stack lower than the band whose verdict is the
  one the empty field gives the same presses (the table's: `Judged::lesson`) goes into the coach's book of the run's
  rules as a drill of it would, clean as right and a fault as a miss (`Book::record`): a fault in play puts the
  place on the weak list, and clean pieces there take it off. The run keeps them in a fixed size (`Lessons`: each
  place's faults, and its clean pieces since the last, which leave a book as recording them one by one would; a lock
  allocates nothing, so the heap of a run is the same whatever came before it: the pace test compares two runs' fuel
  call for call) until it ends or is quit (`SaveFile::finish_run`, as the coach's drills) or is suspended (the app
  takes them then, `Session::take_learned`: a suspended run carries none, and the suspended layout is as above).
  Locks decided on a crowded board are not the coach's lesson and are left out. A replay's playback teaches nothing
  (it is no run of the player's); practice's undo takes nothing back (the tries were made). A book's layout is as it
  was (section 7: misses and streaks a place).
- **Not in this**: no rule, engine or wire change; a versus seat counts its own (above), and its proof is as it was;
  records and replays on disk are as they were.

### 7.15 The proof of the fewest keys

The owner asked (2026-12-21) that the fewest keys the coach shows be certain, in each control style.
`tests/finesse_audit.rs` and its tools (`tests/audit/`) prove them against the engine, in `cargo test` and so in
`make check` (under 20 s in a debug build); one test more runs with `cargo test --release -p game-play --test
finesse_audit -- --ignored` (98 s). The coach judges moves and the drop apart (7.13), and so does the proof. The Arcade
style is engine 9's (6.3); the one of engines 4 to 7 shows no fewest and claims none.

- **The claim.** A place's shown moves are the fewest that put its piece there with keys alone and a drop of the
  style's own: each key does its whole work (a tap one column, a hold to the wall, the drop), and nothing waits for
  the lock delay or gravity to do a key's work; and its shown keys, played, land it in as many presses. So in every
  setting that can change where a piece goes. In the Standard style: the field's height (22 and 24 rows, 20 for an
  engine 6 run resumed); kicks (standard, none); half turns; initial rotation; DAS, ARR, DCD and soft drop's factor;
  the coach's gravity (None, Slow); the entry delay; the lock delay and move resets. In the Arcade style the same but
  kicks and half turns, which it does not read; and there by either way of dropping, soft drop alone or the drop key,
  which moves may follow, then soft drop. Left out, as they cannot move a piece in the coach: hold and initial
  hold (off); the randomizer (the program deals); twists (score only); the clear delay (one piece on the empty field
  clears no line); Instant gravity (not offered); engines before 6 (no coach).
- **Not claimed**: that no play with less than that takes fewer. A hold let go between two repeats moves a piece some
  columns for one press, and with ARR over 0 saves a move at 50 places in the Standard style and at 57 in the Arcade
  style; a wait for the lock after a turn on the floor saves one at 20 places in the Standard
  style (below). The coach shows none of these, and judges each clean when it is played (fewer moves are, 7.13).
- **The search** (`audit::fewest`), the audit's own, from the engine's calls (`Board::fits`, `Rules::fits`,
  `Rules::turned`, `Rules::turned_in_place`, `Rules::entry_place`, `Rules::entry_rot`, `Rules::entry_drop`), never
  `solve` or its moves: a search over the piece, which of left, right and soft drop are held, and which drop keys were
  pressed, for the fewest moves and then the fewest drop presses. A press of left, right or a turn is a move (a turn
  held into the entry turns the piece where it enters, without kicks); the drop keys are pressed only as the style's
  own drop allows (`audit::drop_allowed`, the judge's rule written again); what a held key does is free, at any moment
  (a direction to the wall, soft drop a row down; in the Arcade style soft drop locks a piece that rests). Standard,
  over the 24 combinations of the rules, every place (3,888): each place's fewest moves are the coach's, with a drop
  of one key. Arcade, at both heights, with initial rotation and without: each place's fewest moves are the coach's by
  each way of dropping, one key and two (`moves_alone_never_beat_the_coachs_fewest`). There its turns, which try a
  column to a side but never up or down, kick nothing on the empty field but at a wall, so the drop key first saves no
  move.
- **The model's word** (`arcades_fewest_are_the_models`): `vectors/arcade/fewest.txt` holds each place's fewest moves
  as the style's model finds them by a search of its own (6.3), with no drop key, with it, and with holds let go
  early. At all 162 places, both heights, with initial rotation and without, the first two are the coach's number, and
  the audit's search finds all three.
- **Waits and short holds**, the same search given more. Standard: the lock delay's wait after a turn on the floor,
  where standard kicks move the piece a column, a tap's work, saves a move at 20 places (35 without half turns, none
  without kicks); Slow gravity, the same places, and no drop key at any place (gravity brings the piece down and the
  lock delay locks it); a hold let go between two repeats (ARR over 0) saves a move at 50 places. Arcade: no wait saves
  a move; a hold let go early (ARR over 0) does at 57 places. The waits are pinned place by place, the short holds by
  their count (and by the model's third number, place by place), none by more than one move
  (`waits_and_short_holds_beat_the_coachs_fewest_at_known_places`).
- **The shown keys played**: each place's key list through real coach runs, pressed as a player does (a tap let go in
  20 ms, a hold until the piece stands at the wall, a turn marked as held pressed before the piece enters, the drop
  key tapped, the Arcade style's soft drop let go 80 ms after the piece locks). Standard, 166 runs of 162 drills: every
  combination of half turns, initial rotation, kicks and height, at DAS 50, 100 and 500 with ARR 0 and DAS 50 and 500
  with ARR 200, with gravity None and Slow; then DCD 200, soft drop factors 1 and instant, an entry delay, the
  shortest lock delay with no move resets. Arcade, 85 runs: the same, with half turns and kicks, which change nothing
  there, each at both of its choices. Each piece lands on its place in exactly as many presses as shown, its moves the
  coach's fewest and before the drop, and its drop the style's, judged clean.
- **Timed plays** (`audit::timed_search`): every play of up to two presses (three with `--ignored`), each a turn, the
  drop key, or a direction or soft drop tapped, held to a later moment or to the end, at these moments: DAS and more
  before the piece enters, just before, as it enters, halfway through DAS, just after each repeat of a hold pressed
  as it enters (to five columns), one row over the floor and on it (by soft drop from the entry, and by Slow gravity
  alone); two at one moment in either order. Each is played through a practice run of the same settings and the
  piece's cells read off the board, its presses off the session, by kind. None with a drop of the style's own takes
  fewer moves than the search with the setting's freedoms, either way of dropping or its own (the drop key pressed,
  or not); every place the search puts within those presses is reached in that many moves, and so is each way's bound
  but with no drop key where soft drop is instant (it leaves no moment to turn while it brings the piece down, so
  there the search's bound is a bound only); each play under the coach's fewest moves is played again in a coach run,
  which counts it alike and judges it clean. 1,625,857 plays in 14 setups in the gate, the same seven in each style;
  152,964,144 in 21 with `--ignored`. Plays that begin alike share their beginning, and each copies one practice start
  a piece (a run's start solves its rules for finesse, 7.14).
- **Counting**, as the session has it, pinned in coach runs on the I against the left wall (one move). Standard,
  clean: the hard drop; soft drop held and the lock delay. At fault: soft drop then the hard drop; soft drop twice; a
  wasted move with either clean drop. Arcade, clean: the drop key then soft drop; soft drop held alone; the drop key
  and the wait for the lock. At fault: soft drop twice; the drop key twice; a wasted move with the drop key then soft
  drop, or with soft drop alone. In both: a press in the countdown or an entry delay counts for the drill to come; a tap
  let go before the piece enters counts and moves nothing; the hold key counts as a move and does nothing. A key held
  from the last lock into the next piece counts for it when it acts on it: left held through a lock takes the next I
  to the wall, one move, so a needless tap there is two moves, at fault, and the drop alone is clean; soft drop held
  through a lock that drops and locks the next piece is its one soft drop; in the Arcade style a turn held through a
  lock (initial rotation), on either of the two keys that turn left, is one move of the piece it turns. Ties: the
  coach judges the counts and the place, never the list, so either of two lists as short is right, in the drill, the
  run's count and the book.
- **Argued, not searched.** Past three presses and the moments above, the search stands alone, and it is sound for
  any timing: whatever a held key does between presses is free in it, at any moment. Handling times only when a
  held direction moves; soft drop's factor and gravity only when a piece falls; the entry delay, the lock delay
  and move resets only when a piece enters or locks. The field is empty, so only the floor and the walls stop a
  piece, and no line clears.

---

## 8. `game-app`: the Grimoire app

Package `game-app`, lib `game_app`, `crate-type = ["cdylib", "rlib"]`, `crates/app`. Depends on `game-core`,
`game-handling`, `game-play`. No other dependency.

### 8.1 Shape of the crate

- `abi.rs`: the imports of 2.2 behind `#[cfg(target_arch = "wasm32")]` with
  `#[link(wasm_import_module = "grimoire")]` and `"grimoire_kit"`, and a `trait Host` with every call the app
  makes. `WasmHost` calls the imports; `RecHost` (tests, native) records commands, answers metrics as KIT.md's
  table does, measures text as `bytes * px * 55 / 100`, and charges fuel by APPS.md's table, so screens,
  budgets and the pacer are tested natively.
- `lib.rs`: the exports (2.1) and the one global `App` (a `static` behind a single-threaded cell).
- `brand.rs`: `NAME = "Muertris"`, `ID = "muertris"`, `VERSION` (from Cargo), `AUTHOR = "ganten1998"`,
  `REPOSITORY = "https://github.com/ganten1998/muertris"`. Nothing else names the game.
- `keys.rs`: code names for display (keyboard and pad), fixed menu keys, routing.
- `screens/`: one module per screen (8.3). `render/`: layout, board, skins, ornaments (the marigold, the menus'
  frame and wallpapers), the cell banner (the Title's wordmark), digits, the pacer.
- `text.rs`: the app's own strings, English and Spanish (`play` has its own).
- `persist.rs`: `state_get` at start, `SaveFile`, when to write (8.7).

### 8.2 Keys and routing

`kit_event(KEY, code, mods, down, 0)`: the app reads `clock_ms()`, then routes by screen.

- **Play.** `Bindings::lookup(code)`: a game action goes to `session.press/release(t, action)` once per key's
  press and release, through the codes the screen saw go down (2.3: a lost release is mended); Pause, Restart
  and Undo act on their press (Restart held 0.4 s unless "Restart by holding" is off; Undo only in Taller). The
  call returns **0** (the picture follows on the asked-for passes, 8.5) except for Pause and a restart, which
  return 1. Modifier bits are ignored.
- **Menus** use fixed keys, not the bindings: Up / Down move the focus, Left / Right change the focused value
  (Page Up / Page Down by the big step, or turn a page in a list), Enter, keypad Enter and Space act, Backspace
  goes back; on a pad the D-pad, South acts, East goes back, Start acts. A key in a menu returns 1. On a typed
  setting's field (7.10) Left and Right do nothing, Enter (or South) opens the number pad, and a digit typed opens
  it with that digit (`key_char`, with the key's modifiers: a digit with Shift is no digit).
- **The number pad** (`screens/keypad.rs`): the digits typed (`key_char`: the row of digits and the keypad),
  Backspace and Delete delete, Enter and keypad Enter set the value, Esc cancels; the arrows or the D-pad move over
  the keys, Space or South presses the focused key, West deletes, Start sets the value, East cancels.
- **Esc** is Back where Grimoire passes it to the app (`spec.back_key: app`, 2.3); on an older Grimoire it
  leaves the app.
- Releases of actions that are not held (a key pressed in a menu and let go in play) are ignored by handling.
- Touch: `TAP` on a hit region acts like Enter on it; in play the only region is the pause mark (top corner).
  No `app_pointer`, no on-screen pad in this phase.

### 8.3 Screens

| screen | shows | keys and touch | goes to |
|---|---|---|---|
| Title | the wordmark (`brand::LOGO` drawn by the cell banner, 8.8), a double rule as wide as the rows, the rows: one block in the ornate frame, centred on the body, the wallpaper around; rows as short as the menus' buttons and drawn as they are (8.8), centred, each label centred: Continue (when a run is suspended), Play, Records, Settings, Help, Leave | menu keys; tap a row | Mode select, Records, Settings, Help; Leave calls `close()` |
| Mode select | nine rows: name and the short description, the board's best under each; paged with `list_page` and `pager` | menu keys; tap | Mode intro |
| Mode intro | name, the full description, variant chips, the mode's options (rows from `setting_defs` of `Page::Mode`), "Standard rules", "Arcade rules: records go to the Arcade board" or "Custom rules: records go to the custom board" (7.4), the best on this board, Start (Ofrenda and Taller keep no records, so neither line; the results' line on the board goes by the same). The coach's (7.13): what the next program drills ("Every spot in order, from drill 1/162.", "Your most missed spots first: 7.", a review) and how keys read and count, in place of the board's lines | menu keys; Enter on Start | Play (countdown) |
| Play | 8.4 | bindings; tap the pause mark | Pause, Results |
| Pause | a card over the board, centred, in the ornate frame (no wallpaper: the board is behind): Resume, Restart, Quit to menu, the controls in one line | menu keys, Pause again resumes | Play, Mode intro |
| Results | the end in words, the big number (time, score, grade), "New best" or its place, the same line when the run's rules were Arcade or custom, statistics (finesse among them, 7.14), rows: Again (also R and Enter), Watch replay, Records, Menu; one centred block, on the result's page first where it pages, each page centred in the frame (8.8). The coach's: the drills with the fewest keys over those done ("157/162", "with the fewest keys"), "Most missed:" and up to three places with their keys ("T: [Up] Space (2)"), time, drills, keys a piece | menu keys | Play, Replay, Records, Mode select |
| Records | mode chips, variant chips, Standard / Arcade / Custom, five records with date; a row opens its replay | menu keys | Replay |
| Replay | the play screen driven by `ReplayPlayer`, "Replay" in the header, pause and quit | Pause, Backspace | Records or Results |
| Settings | rows: Handling, Rules, Looks, Screen, Controls, General, About | menu keys | each page |
| Settings page | rows from `setting_defs()` for the page (with the Arcade style chosen, what it decides itself is words, 7.10): a toggle is a `row` with a switch; a choice is a `select` (Enter or tap steps to the next value; Left and Right step either way); a number in milliseconds is its label and a kit `field` with the value and "ms" ("0 ms (Instant)" for ARR's 0; DAS, ARR and DCD add the frames they count, "100 ms (6 frames)"): Enter, South or a tap opens the number pad, a digit typed opens it with that digit; another number is a `select` with "-" and "+" buttons beside it (Left / Right a step, Page Up / Page Down the big step); on Handling, a Tap meter row under DAS's help; "Reset this page" at the foot | menu keys, digits | back, Number pad, Tap meter |
| Number pad | a centred panel: the setting's name, a field with the digits typed and "ms", and the frames for DAS, ARR and DCD (empty: the value as it was, muted), the range under it ("From 50 to 500 ms"; "Out of range: 50 to 500 ms" after a refused OK), the keys 1 to 9, Delete, 0, OK in a grid of three, Cancel across the foot, a line on the keys | digits, Backspace, Enter, Esc; arrows or the D-pad, Space or South presses, West deletes, Start sets, East cancels; tap a key, tap the field to empty it | back where it was opened, the value set on OK (refused out of its range: the pad stays) |
| Tap meter | a centred panel: "Tap meter", what it does, then the taps in play, read from the kept replays when it opens (7.9, "Taps in play"): "In play, the longest of 31 taps: 67 ms", the slips when there are any ("Slides let go at once and taken back: 6, the longest 67 ms"), DAS beside them ("DAS 100 ms (6 frames) is longer than every tap", or "Taps as long as DAS 50 ms (3 frames): 9 / 31"), "Set DAS to 83 ms (5 frames)" (the shortest DAS, counted in frames, longer than every tap and slip in play, held to 50..500; shown when it differs from DAS, the focus on it), or with no run kept "No runs saved yet: play one, then come back."; when runs are left out because their keys came in steps (7.9), under DAS's line or alone, small, "Saved runs left out: 2. Their keys reached the game late and in groups, so how long each tap lasted is not known." (alone, "Play another run, then come back. If it says so again, this keyboard's keys always come that way here." after it; the panel then up to 1,400 wide, not 1,000, on a body wider than tall); on a body too short for all of it the panel goes without what it does, then the slips, the taps made here and DAS's line, so its buttons always stand in it; then the taps made here, small (eight shown, twenty kept; they offer nothing), Clear the taps when there are any, Back. A tap made here is a press and its release of a key bound to Left or Right, timed by the host's time of each key when it gives one (8.2), else when it is read; a key down again before its release is one tap, and a press over 2 s is none | keys bound to Left and Right measure; Esc, Backspace and the other menu keys work the panel; tap a button | back to Handling, DAS set on Set DAS to |
| Controls | one row per PlayAction with four chips: key 1, key 2, pad 1, pad 2 (key names; empty shows "-"); Reset to defaults | Enter or tap a chip: capture | Capture |
| Capture | a centred panel: "Press a key or button for Rotate right", the slot's key now, what the capture does, Clear and Cancel (neither focused: every key binds); the next key pressed is bound (any key, Backspace too); pressing the key already in the slot clears it; 6 s of nothing cancels | any key; tap | Controls, with a toast when a key moved from another action |
| Help | how to leave (two-finger swipe up, or Esc), the default keys, "On a Kindle, turn on Settings > Shortcuts so Grimoire reads your keyboard or controller", "Some Bluetooth keyboards and controllers pair only with Grimoire 2.4 or later", "Shift and Ctrl alone do not reach apps yet: use C and Z", the modes in a sentence each, "No sound: the devices have no speaker for apps" | menu keys | back |
| About | name, version, license, the repository, the Grimoire version (`kit.version`), the kit level | | back |

Every menu screen and panel is one block centred on the body both ways at every size and orientation (8.8); a
long list stays paged, its block as tall as its tallest page so the frame stands still as the pages turn, and the
results centre each of their pages in it.

### 8.4 The play screen

**Layout** (from the body size each pass; recomputed when it changes, which also redraws everything):

```text
+---------------------------------------------------------------+
| (marigold) VIGILIA     double rule                  (II pause) |  header, static
| HOLD          +--------------------------+  NEXT              |
| [ piece ]     |                          |  [ piece ]         |
|               |     the board, 10 x 22   |  [ piece ]         |
| TIME   1:23   |                          |  [ piece ] ...     |
| LINES  37/40  |                          |                    |
| LEVEL  4      |                          |  clear words       |
| PPS    1.92   |                          |                    |
|               +--------------------------+                    |
| . . . pulse marks                                              |
+---------------------------------------------------------------+
```

- Cell size `c = min((H - header - 2 * MARGIN) / visible_rows, (H - header - GAP / 2 - MARGIN) / (visible_rows +
  2), (W - 2 * side_min) / 10) * board_size%`, integer pixels; `side_min` is 4.5 preview cells plus MARGIN. The
  middle term (0.3.2) keeps room for **the rows over the well**: two rows of cells standing on the well's top
  edge, over the frame's top rules, where a piece entering above the field is drawn (5.2, Entry), at least half a
  GAP under the header. The well sits centred under the header as before, and lower where that leaves too little
  room over it. Preview cells are Next size's shares of `c` (below); hold's is Hold size's share of `c`. On the
  Scribe in portrait (1860 x 2480) that is a cell of 93 px; in landscape (2480 x 1860) 68 px; on the Manta (1920 x
  2560) 97 px (100 before 0.3.2); on the Nomad (1404 x 1872) 68 px; and 28 px in a 1200 x 900 desktop body
  (`cells_are_the_sizes_design_expects`).
- **The rows over the well** (0.3.2, `Layout.above`, part of the Board zone). A piece in play reaches at most two
  rows over the field, so what of it is above the well is drawn there, a cell over each column, and its ghost
  still shows in the well under it (or over it, should the piece stand on a stack that tall). Each cell there is
  drawn on a square of paper, so the frame's top rules, which cross the first of these rows, stop under it and the
  piece reads whole across the well's edge. Nothing else is drawn there: the rows are empty paper while no piece
  is over the well. The end screen is as before ("Fin" over the well).
- **Frame**: a thick-and-thin double rule (3 px and 1 px, 4 px apart) with small lozenge corners, all
  axis-aligned rectangles.
- **Blocks**: a block is the cell less a 1-pixel gap per 12 pixels of cell (at least 1). Skins, each at most 6
  rectangles a block: **Tones** (the default: each piece its own 1-bit pattern, from an outline with four dots
  to solid ink, none an outline alone, which is the ghost's look; `board::TONE_RGB` keeps a colour per piece for
  a colour screen, our own palette whose lightness runs in the patterns' order, never the genre's usual scheme),
  **Solid** (one fill), **Hollow** (an outline `c / 8` thick), **Dotted** (an outline and a
  2 x 2 grid of dots), **Symbols** (0.3.0, in the fourth place: an outline and inside it a mark of the piece's
  own, so every piece is told apart in one color and in any light: I three stripes, O a ring, T a plus, S a
  diamond, Z a triangle, J two checked quarters, L four dots; each in units of a ninth of the block, at most 6
  rectangles, checked at cells 8, 30, 76 and 101 by `symbols_tell_every_piece_apart`). Garbage is drawn as
  the skin with a diagonal of three small squares, so rubble reads as rubble in every skin.
- **Hold** (0.3.0, Looks 43 and 44). Its size is a share of the board's cell: Small 1/2, Standard 3/5 (as
  before), Large 4/5, As the board 1/1, held to a quarter of the narrower side column (so a wide piece fits) and
  at least 2 px (`Layout.hold_cell`). Its place: **Left, top** (as before: hold, then the statistics), **Left,
  bottom** (the statistics at the top, hold over the pulse marks at the foot), **Right, above Next** and
  **Right, below Next** (the statistics take the whole left column; the clear words go under whichever of hold
  and Next is lower). The layout test lays every size and place out at every body size of this section, 22 and
  24 rows, board sizes 60 and 100, apart and inside (`every_body_size_lays_out_apart_and_inside`).
- **Next** (0.3.2, Looks 47, Next size). The next pieces have no colour, so for peripheral vision they may be
  drawn larger: **Standard** (the first 3/5 of a cell, the others 1/2: the look before 0.3.2 and the default),
  **Large** (4/5, 3/5), **Larger** (a whole cell, 4/5), **As the board** (every one a whole cell). Each preview
  cell is held to a quarter of the right column, so a wide piece fits. The zone is its label, then each piece's
  two cells and half a cell after every piece but the last. **The fit rule** (`layout::next_cells`): the room for
  Next is the right column under hold (when hold is above Next), less hold and a gap (when hold is below Next),
  less a gap and the clear notice's five lines. While the previews asked for (Rules, Previews 0 to 6) do not fit
  that room, the later pieces step down a share (1/1, 4/5, 3/5, 1/2), then the first (to 3/5); should even 3/5
  and 1/2 not fit, the last pieces are left out (no body size of this section comes to that: at Standard the
  zone keeps its room for six as it always has). So the first piece is never smaller than the others and never
  stepped down while they still can be: in landscape with hold as large as a cell under Next, six previews As
  the board show the first a whole cell and the others smaller. The layout test lays every Next size and every
  count from 0 to 6 out with every hold size and place at every body size of this section, both field heights
  and both board sizes, and finds every preview whole inside Next and Next apart from the rest
  (`every_body_size_lays_out_apart_and_inside`, `next_sizes_grow_and_step_down_to_fit`).
- **Next and Hold show a piece as it enters** (0.3.12, `Rules::entry_rot`): in the Arcade style (6.3) the T, J and L
  lie with their flat side up, two rows high like the others, so no zone's room changes
  (`next_and_hold_show_a_piece_as_it_enters`).
- **Ghost**: **Outline** (a 2 px outline inset 3 px), **Dots** (four dots a cell), **Corners** (four short
  corner marks). Never a faint copy of the piece.
- **Grid**: None, **Dots** (a 2 x 2 dot at each empty cell's centre), **Lines** (1 px rules between columns
  and rows).
- **Clearing rows** (with a line clear delay above 0) are drawn as a papel picado pattern for the delay.
- **Numbers** that change during play (time, lines, level, score, pps, keys per piece, attack, finesse)
  use the app's own 1-bit pixel digits (5 x 7 design pixels plus `:` `.` `/` `-` `x` `%`, merged into runs of
  rectangles), so their pixels are pure black or white under a fast refresh. Labels that never change in play
  use kit text.
- **The statistics column** (left, or the whole left column with hold on the right): each statistic its caption
  (the kit's CAPTION line) over its digits, then half a gap; in the order of `shots::target`, the mode's own first,
  as many as the column holds (`Layout::stat_lines`). Where half a gap leaves room for fewer than seven (the most a
  mode shows with the default looks: Vela's time left, time, lines, level, score, pieces per second and finesse)
  and less leaves room for seven, the space is as much as does, down to none (the caption line's own leading stays
  between a number and the next caption): 0.3.11, for the 1200 x 900 body, which held six until then. `every_body_size_lays_out_apart_and_inside` finds seven at every body size of this section with
  the default hold, both field heights and both board sizes.
- **Finesse** (0.3.11, 7.14): the last statistic shown by default, FINESSE over the clean percent and the faults
  ("97% 3"), FINESSE over the percent or FAULTS over the faults as Looks > Finesse says, nothing with Off and in
  Escuela. The percent is "-" before the first judged piece. The column holds nine glyphs at every body size of
  this section (`every_body_size_lays_out_apart_and_inside`), "99% 99999" at most, so both numbers fit at every one;
  past that (a hundred thousand faults) the percent shows alone (`shots::finesse_stat`).
- **Clear words** ("Twist double", "Quad", "Streak x3", "Combo 4", "Clean board"; Spanish "Giro doble",
  "Cuádruple", "Racha x3", "Combo 4", "Tablero limpio") in the notice zone, in the same pixel font's capitals
  (A to Z, with the acute, tilde and diaeresis drawn above in three design rows kept over each line), since
  they change during play under fast refreshes; at the digits' size, smaller for a line too wide for the
  column and broken between words below 3 screen pixels a design pixel; cleared 1.5 s after they appear.
- **Light on dark** swaps ink and paper everywhere on the play screen (the app fills the body black first).
- **The well has no background** (the owner's ruling, 0.3.0): nothing is drawn behind or over the grid but the
  Grid setting's lines or dots, the cells (the stack, rubble, the piece), the ghost, the clearing rows and, once
  the run has ended, the end banner (`board::well`). The countdown draws nothing there: until this ruling the
  marigold stood in the middle of the well for its second, drawn at full depth and taken away by a fast refresh,
  which left its trace on the panel until the next rest. Now the second before the first piece is the bare, empty
  well, with the Next pieces already shown and the clock at 0:00 (TIME counts from the first piece; there is no
  other countdown cue). `the_well_is_its_grid_and_cells_alone` (native, through the countdown, play, a pause and
  its resume, with each grid) and `tools/host-sim/tests/well.rs` (on `app.wasm`, a poll at a time, with a model of
  the panel the refreshes leave) read the well back cell by cell at every pass: each cell is the grid's, a block
  or the ghost, every cell is empty while the run counts down, and the first pass with the piece changes its cells
  and the ghost's alone, so nothing in the middle of the well ever needs sending.
- **The first pass** (0.3.10). A pass that draws everything while the run plays (a resume from the pause screen,
  Continue from the Title, a start or Again with the countdown off, a held replay let go, a new layout) is refreshed
  at full depth; until 0.3.10 it drew the piece and its ghost, and the next fast pass moved them, which could leave
  a trace as the countdown's mark did. Now that pass draws the well without them (`Run::unseen`), and the game clock
  stands from it until the pass that sends the board with them: the pulse's pass after the settle, then the board,
  fast, about 400 ms after the resume. No gravity or lock delay runs on a piece the player could not see. A key in
  between is played at the clock's standing time, and its pass shows the piece where it went. On an instant screen
  (8.5 rule 4) nothing waits. `the_piece_waits_for_the_pass_after_the_one_at_full_depth` (native: a start and a
  resume, with the pulse on and off) and `tools/host-sim/tests/well.rs` (on `app.wasm`, its panel model: each of
  `well.txt`'s three resumes and its start with the countdown off is refreshed at full depth with no ghost in the
  well, and the first pass that changes the well after it is fast and only adds the piece and its ghost, on empty
  cells) hold it.
- **The coach** (Escuela, 7.13) adds one thing to the well: the drill's place as a dashed outline of its cells'
  outer edges (`board::target`: rules a twelfth of a cell thick, at least 2 px, two dashes an edge), drawn under the
  piece, pure black on white; the coach has no ghost (7.13). The keys and the last drill's result are in the Notice zone, in the
  pixel capitals, under a KEYS caption in the kit's CAPTION role as NEXT is: the keys at their own size, the result
  lines at one size between them (`notice_place`). The stats column shows DRILL (in play, of the program's) and
  FEWEST (drills right so far) first. Nothing else changes: the well's changed box is the piece's and, between drills,
  the outline's.
- **Game over**: the end banner (`board::curtain`, `Curtain`), centred on the well both ways and inside it, so
  never over the header or the side columns: a band of paper as wide as the well and an even number of rows high
  (centred, its edges fall between rows: no sliver of a block shows along them), a double rule near its top and
  its foot, each with the marigold on a square of paper over its middle as the menus' frame wears it, and between
  them the word ("¡Meta!", "¡Tiempo!", "Fin"), centred in the kit's TITLE role and fitted to a narrow well
  (`curtain_word`). Each marigold stands in from the band's edge (`Curtain::edge`: half the gap at least, plus a
  quarter of what the whole rows add, the word keeping a quarter on each side), so there is paper between its
  petals and the blocks beyond the band. It shows for 2.5 s (`ENDED_MS`) before the results; never the board filling row by row.
  `the_end_banner_is_centred_on_the_well` checks it at every body size of this section, 22 and 24 rows, both board
  sizes and every hold place (and that the ink nearest the band's edges is half a gap and the medallion's paper in,
  alike at the top and the foot); `tools/host-sim/tests/well.rs` measures the word's ink on the screen at each size
  (within 4 px across of the well's middle) and finds paper between each marigold and the band's edge.
- The marigold mark (`ornaments::MARIGOLD`, a cempasúchil seen from above: petals opening out from a ring around
  its heart) is pixel art drawn with rectangles, on a 12 x 12 design grid (under 32 rectangles), pure black and
  white. It marks the header and the end banner, crowns the menus' frame and is the icon.
- **No wallpaper in play** (0.3.0). The play screen keeps the plain paper around the board: its margins are 50 px
  and every column beside the board is a pacer zone (hold, statistics, Next, the notice), each sent on its own
  small fast refresh, where a gray shows as black or white; a pattern there would flicker into the zones and cost
  every zone's pass its rectangles. The Día de Muertos touch in play is the marigold mark and the double rules.
- **The header's name** (the mode's, "REPLAY CARRERA" in a replay) is in the same pixel capitals, five sixths
  of the marigold's height and centred on it, smaller when it would reach the pause mark. Not the kit's TITLE
  role: that is a blackletter in Grimoire's gothic theme, which reads badly in capitals at a glance. The end
  banner's words and the menus' titles keep the kit's roles.
- **Menus**: a focused row with a switch is ringed, never drawn in the selected style (which fills the row
  black over its switch).

**Budget.** Worst case (a full board in Symbols skin with a dotted grid, six previews, every statistic): under
2,500 commands and under 6,000,000 instructions. `RecHost` tests hold the play screen to that.

### 8.5 The refresh plan

The host's rules (2.5) decide how play feels. Three app-side rules follow from them.

0. **A key draws the piece at once** on a Grimoire whose metric `KEYS_FAST` (50) answers 1 (Grimoire PR #520:
   a key's pass is refreshed fast while the app animates, held while the panel's last fast refresh shows, and
   never counted toward the thirtieth-refresh flash). A game key's press returns 1, and the pass it owes plans
   `Plan::Piece`: the board from its target, the piece and its ghost together (0.3.3: until then the ghost was
   left as shown and followed on a later pass, up to a Screen pace behind the piece, which showed as a ghost that
   trailed it). Their change is two bands far apart, the piece's rows and the ghost's: on the Manta the host
   refreshes them apart (Grimoire #542, each under an eighth of the panel: the pen's fast path, not the
   whole-frame path the port holds 180 ms), and the Kindle and a computer take a fast refresh in the same time
   whatever its box. The board counts as sent; the other zones follow on the asked-for passes below. On an older
   Grimoire keys return 0, as before. In both control styles the pass shows what the key did
   (`an_arcade_keys_own_pass_shows_what_it_did`), and the same keys at the same times give the same run whether the host
   draws between them or not (2.3; `drawing_changes_nothing_of_a_run`).
1. **Play draws on asked-for passes only.** While a run is live (countdown or playing) the app calls
   `request_redraw` in every pass for a **frame** on: 100 ms, or the run's pace when that is shorter
   (`pacer::frame_ms`). The run's **pace** is Screen pace held to the host's floor for asked-for passes (2.5), read
   in every play pass as kit metric 52 `REDRAW_MIN`: an answer from 4 to 100 is the floor, anything else (an older
   Grimoire's -1) is 100 (`pacer::host_floor`, `effective_pace`); under 50 the screen is a computer's (rule 4). So Screen pace 50 is a frame of 50 only on a host
   whose floor is 50 (the Supernote port after Grimoire #542), and plays exactly as 100 on any other: the same
   requests, plans and drawing, pass for pass. Every other pace is a frame of 100, as before. Keys return 0 (rule 0
   aside), and each pass is refreshed `Fast`, never `Ui`, so no thirtieth-refresh flash during play. The margin is
   set by the host: it counts a pass as chained only when its tick starts within 150 ms of the start of the tick of
   the pass before, the request's frame runs from the moment the call is made, and with no input the loop wakes
   30 ms after an iteration ends. So the pass **asks first**: once it has run the session and checked the rest, the
   end and the layout, and before it builds a target or paints anything (`next_pass`), so the request falls due a
   frame plus the host's own work before `app_draw` (its copy of the screen and white fill) after the tick, and the
   pass that answers it comes at the first wake after that.

   **The cadence.** With `s` the time from the tick's start to the request (the host's work and the pass's own
   before it asks) and `d` the whole iteration, the next pass comes at the first of the wakes `d + 30`, `d + 60`,
   ... at or after `s + frame`: from `s + frame` to under `s + frame + 30` ms after the last. On a fast host that is
   **120 ms at a frame of 100 and 60 ms at a frame of 50** (the fourth and the second wake); on host-sim's slow
   devices (9) at a frame of 50, 80 ms with 5 ms of host work and 16 ms passes (the first wake falls 5 ms short of
   the request, so it comes at the second) and 63 ms with 8 ms and 25 ms (the first wake). A key read moves the
   wakes, so a pass can also come as soon as a frame after the last. Passes stay chained while that gap stays under
   150 ms: at a frame of 100 while the work before the request stays under about 20 ms, at a frame of 50 under about
   70 ms, and at either while a whole pass stays under about 120 ms (past that the wake after the iteration is late
   by itself). (Asked at the end of the pass, the whole pass came out of the 50 ms of slack at 100: a pass of about
   25 ms or more lost the chain, every refresh went `Ui` and every thirtieth a whole-screen `Full`.) The play status
   line shows `gap=` (ms between the last two passes; above 150 means the chain is lost), `host-sim` models a
   device's speed and a host's floor (9; `a_pass_comes_at_the_first_wake_at_or_after_its_request` checks this rule),
   and `make sim` plays `device.txt` and `pause.txt` on two slow devices, and `pace.txt` (Screen pace 50) on a host
   whose floor is 50, one whose floor is 100 and an older one, and with a floor of 50 on the two slow devices. A
   pass the host brings sooner than a frame after the last that drew (12.10) changes nothing, and after a whole pass
   the app asks for what is left of the settle.
2. **Zones, one per pass, paced.** The play screen is cut into zones: **Board** (the field, the piece, the
   ghost, clear rows, the end banner, and the rows over the well, 8.4), **Notice**, **Next**, **Hold**, **Stats**, and the **pulse** marks. The
   renderer keeps, for each zone, the content last drawn (`shown`) and when it last changed (`sent_at`). In each
   pass it builds the target content from `session.view()` and draws:
   - at most **one** zone from its target, of those that differ from `shown` and whose `sent_at` is at least
     **pace** ago (Screen pace held to the host's floor, rule 1; default 200 ms): the Board when it is one of them,
     else the one sent longest ago (ties in the order Notice, Next, Hold, Stats), so a zone that changes with every
     piece (Next, at five pieces a second or more) never keeps the Stats from showing;
   - every other zone from `shown`, so it does not change;
   - if no zone was sent and the run is live, one **pulse** mark toggles, unless the host holds the clean itself
     (rule 5) (a 4 x 4 px square under the stats column;
     `max(2, pace / 100 + 1)` marks taken in turn, so each mark too waits a pace before it changes again: passes
     come at least a frame apart, and that many frames is at least the pace. At 50 that is two marks, each changing
     every 100 ms at the soonest, 120 at the cadence of a fast host.)
   So every pass changes something (it stays chained and nothing is cleaned in play), one pass's changed box lies
   inside one zone (no union of far-apart changes), and no part of the screen is changed again before its last fast
   refresh has had `pace` to finish (nothing queues in the driver while the panel's fast refresh of a zone takes no
   longer than the pace; host-sim's panel is the Scribe's, 188 ms, and queues there, 9). At 50, a host's floor of 50
   vouches for that only for its small fast refreshes: on the Supernote port (Grimoire #542) one under an eighth of
   the panel goes at the pen's speed, but a Board change of an eighth or more is a large frame that keeps the panel
   busy 180 ms, and asked-for passes do not wait for it (2.5). On the Manta (cells about 100 px, 8.4) that is a
   change about the board's width and six rows or more high: a clear under a tall stack, or a rubble row rising
   under one (Tierra, Cripta's top-up). The next one or two Board sends at 50 overlap such a frame, against one at
   100. DEVICE-TEST.md asks whether the next move lags there; if it does, the pacer could hold the Board about
   200 ms after a send whose changed box is that large (or the host could pace asked-for passes, 12.3). The board
   shows at most every `pace`; the other zones fill the passes between (at a pace of a frame or less, the board, when
   it changes in every pass, takes every pass, and the others wait until it holds still). A key's `Plan::Piece`
   (rule 0) is the same at both frames: the piece and its ghost at once, the board counted sent. The first pass of the play screen (entering, resuming,
   after a size change) draws every zone from its target, the well without the piece and its ghost while the run
   plays (8.4, "The first pass"). After it the next pass only pulses (it is refreshed `Ui`, as a chain starts) and
   the zones go from the one after. With "Keep the board fast" off there is no pulse to end that settle: once
   `SETTLE_MS` has passed the zones go as at any pass, the first of them refreshed `Ui` (until 0.3.10 the pacer
   waited for a pulse that never came, and play stood still on the screen after every start and resume:
   `the_piece_waits_for_the_pass_after_the_one_at_full_depth` plays both).
3. **Cleaning happens at rests.** Pause, the end of a run and leaving the play screen stop the pulse and the
   requests; the host then cleans everything the fast refreshes touched (one flash of that part). **The end**: the
   pass that finds the run over draws every zone, the end banner with them, and is refreshed `Fast`, chained to
   play's; the run then asks only for the results' pass, 2.5 s on, so the host's `Clean` of what the fast refreshes
   wore (the banner within it) follows about 150 ms after, at that rest, and the banner stands clean until the
   results (`tools/host-sim/tests/well.rs` sees Fast, then Clean, after each of five ends at every body size). With "Screen
   clean" every N lines, the app takes a **cleaning rest** after the clear that passes a multiple of N: the game
   clock pauses for 500 ms (not counted), the held actions are released, no zone changes and no pulse, so the
   host's clean runs; then play resumes. The rest starts with the first event after that clear, a key or a pass,
   whichever comes first (a key is looked at before it is played, and is then not played), not a pass later. "Keep the board fast" off turns the pulse off (the host will then clean
   the board whenever it rests 150 ms).
4. **A computer's screen draws every frame** (0.3.8; the owner, 2026-12-17: "we need desktop to be unfettered").
   Rules 0 to 3 are a panel's. A host whose floor is under 50 ms (`pacer::instant`: Grimoire's desktop answers
   its display's frame, 8 ms at 120 Hz) shows each frame as soon as it is sent and wears nothing, so there: a live
   run asks for its next pass at the floor, Screen pace aside (`run.pace` is the floor); every pass sends every
   zone that changed (`Plan::Every`; the first sends them all), nothing settles after it and no mark pulses; Screen
   clean rests nothing; and a menu never counts a pass as fast, so it draws its grays at once and asks for no pass
   to add them. The game is the same: it runs by the keys' own moments (2.3), so only the picture comes sooner.
   (`a_computer_screen_plays_at_its_refresh_and_sends_every_change`; host-sim's
   `a_computer_screen_draws_every_change_at_its_floor` plays `device.txt` at a floor of 8, with a loop that wakes
   every millisecond and a screen that shows a refresh at once: nothing queues, a pass every 8 ms, every change sent
   in the pass after it, and the game an older host plays. With no pulse, a pass after 150 ms with nothing to
   change is refreshed Ui, which on a computer's screen is the same frame.)

5. **A host that holds the clean gets no pulse** (0.3.14; the metric `HOLDS_CLEAN` answers 1, 2.5). A mark is a fast
   refresh of its own, and a key's pass waits while the last fast refresh still shows (rule 0), so where nothing
   changed for a moment a key waited behind a mark no player looks at. There a pass that sends nothing changes
   nothing. Only the start needs marks: after a whole-screen pass or a rest the host refreshes the first asked-for
   pass `Ui`, and only the second to change something within its pause goes `Fast` and is owed a clean to hold. So
   marks go until that has happened (`Pacer::follow`), one or two after each start and rest, then none.
   The hold ends after 10 s without a change (2.5), and the clean that comes then flashes the whole board in the middle
   of play. So a mark goes once 9 s have passed without one (`Pacer::hold_ends`, `HOLD_STILL_MS`). A pass that came
   late (over 400 ms after the last) starts the marks anew.
   (`a_long_run_with_still_moments_is_not_cleaned_in_play`: a run of six minutes on the simulator's model of that host.)
   With "Keep the board fast" off, the clean is to go out where nothing changes, and such a host would hold it as
   long as play's passes come: there, after a pass that changed nothing, the run asks once for its next pass 180 ms on
   (`Pacer::lets_clean`, `LET_CLEAN_MS`: the host's pause and a wake). A key's pass comes at once all the same, and the
   run asks again once the board is still. It does not ask when the game has something due sooner (a fall, a lock, a
   piece's entry), which would show late (`Run::lets_clean`,
   `with_keep_the_board_fast_off_nothing_waits_for_the_clean`).
   On any other host nothing differs (`a_host_that_does_not_hold_the_clean_gets_the_passes_it_always_got`).
6. **A slide is shown at once at a pace above a frame** (0.3.14, on a host as in rule 5). A direction held past DAS
   moves the piece with no key to bring a pass (rule 0), and at Screen pace 200 the board, sent as the direction was
   pressed, waited 200 ms for its next turn. There a pass that finds the piece moved to another column under a charged
   direction since the board was last sent sends the board as a
   key's pass does (`Run::slides`, `Run::slid`): each pass of a slide at an ARR over 0, not the first alone, or the
   piece would stand short of the wall for a pace and reach it later than by its turns
   (`a_slide_with_an_arr_is_not_shown_at_the_wall_later`). And a pass that finds a direction held asks for the next when it
   charges, if that is sooner than a frame and the host's floor allows it (`Run::charge_in`), never into a
   whole-screen refresh that still settles. Only what is shown changes: DAS, ARR and the moment each shift is played
   are the session's. At a pace of 100 or less nothing differs, for there the board goes in the next pass anyway
   (`a_slide_is_shown_at_once_at_a_pace_above_a_frame_on_a_host_that_holds_the_clean`).

The pacer is a pure function of `(shown, target, sent_at, now, pace, live)` and is unit-tested natively: one
zone a pass, the order, the pace per zone, the pulse rotation, the first full pass, rests. `tools/host-sim`
checks the same against its model of the host (9).

### 8.6 Lifecycle

- `app_status_bar` returns 0: the game is full screen, and a status bar's minute would be a `Ui` pass in the
  middle of play.
- First `app_draw`: `state_get` into a 256 KiB buffer, `SaveFile::decode`, the language, the Title.
- `app_stop`: a live or paused run is suspended (`Session::encode` into `suspended`), then the save is written.
- A body size change (Grimoire rotated) re-lays the screen out and draws everything.
- Seeds: splitmix64 of `now()` (epoch seconds), `clock_ms()` and a counter.

### 8.7 When the save is written

Never while a run is live (the host writes the file after every call that sets it). Written at: the results of
a run (records, replay, lifetime), pause (the run suspended, so a battery that dies keeps it), leaving a settings
page or the Controls page, and `app_stop`. A run resumed from `suspended` starts on the pause screen with a fresh
`GameClock`.

### 8.8 Menus with the kit

Kit elements in the theme in use (Gothic or Classic): titles in the DISPLAY role, rows with a switch (`row`,
118 px), `select`, `chip`, `button`, `card`, `divider`, `pager` under paged lists (`list_page`), the theme's
MARGIN, GAP and PAD.

**One centred block** (0.3.0). Every menu screen and panel (the Title, every list and settings page, the mode
intro, results, records, help, About, Controls, the pause card, the capture panel, the number pad) is one block:
its content in the ornate frame, centred on the body horizontally and vertically at every size and in both
orientations (`ui::block`, `ui::draw_menu`, `ui::draw_panel`; `every_menu_and_panel_is_one_centred_block` checks
each screen to 2 px at every body size of 8.4). A menu's block holds its header (the title centred on the block,
in the DISPLAY role fitted, Back at the right, the divider under them), then its items. A long list stays paged:
the block is as tall as its tallest page, the pager at its foot, so the frame stands still as the pages turn. A
page shorter than the block stands at the top of the items' room, as a list is read from its top, but on the
results, a card of centred lines, each page is centred between the divider and the pager (`ui::PageAlign`,
`ui::draw_menu_aligned`), so the result's page and the page of buttons, shorter than Again's, sit in the middle of
the frame as it does (`a_shorter_page_is_centred_where_the_menu_asks`; every results page at every body size in
`the_results_are_centred_in_every_state_and_read_by_keys`). The content's width is the column below less the
frame's padding.

**Every page by keys** (0.3.0's finish). Up and Down move among the items that can be focused and stop, on the
way, at a page of words alone, or at one before the first such item or after the last, shown as the pager shows
it (`ui::key`, `page_of_words`): help's pages, and on a small window the results, whose result (the end in words,
the big number, the new best or place) can fill a page above Again's. A new result opens with
`Pos::WORDS_FIRST`: where the results page, on the result's page, Enter there acting on Again (as R does), Down
going on to Again's page and Up from Again coming back (`the_results_are_centred_in_every_state_and_read_by_keys`,
at every body size of 8.4, in each state: a new best, a place, none, custom rules in Spanish, and no result). A
results page with no result (Menu alone, which no run leaves: every way to the results comes after a run ended)
is titled with the mode's name. The results' statistics are one note of parts joined by `ui::SEP` (a middle dot
with two spaces each side): it is laid out in lines of whole statistics that fit the column by the kit's measure
(`ui::packed`), so no statistic is broken between two lines ("pieces" at the end of one, "57" at the start of the
next) and no line starts or ends with the dot (`a_note_of_parts_never_breaks_a_part`).

**The frame** (`ornaments::frame`), pure black and white, drawn with rectangles in a design pixel `u` of a
four-hundredth of the body's short side (2 to 6 px): an outer rule `2u` and an inner rule `u`, `2u` apart; along
the top and the foot a row of papel picado scallops (teeth 5 units wide and a step 3 wide, 8 apart, a gap at the
middle) hung from the inner rule; a Talavera tile (9 x 9, a lozenge in a square) on paper at each corner; a
marigold on a paper square over the middle of the top and of the foot, standing out `5u` (`frame_outer`). The
content sits `7u` plus GAP inside (`frame_inner`). A few hundred rectangles at the largest panel there is
(`the_frame_is_pure_inside_and_bounded`).

**Wallpapers** (Looks 45, `ornaments::wallpaper`): None, **Marigolds** (the default: a cross of petals with a
paper heart), **Papel picado** (strings of cut-paper flags), **Candles** (a stout candle, a flame above its wick),
**Talavera tiles** (a square with its dot) and **Petals** (a slanted leaf of three squares, leaning one way and the
other). Each is a grid of small motifs in the kit's disabled gray (170, the lightest it names), centred on the
body (a motif at its middle, so the pattern is the same on both sides of the block and above and below it), the
flowers, candles and petals in half-drop columns (their rows half a step below and above the middle, then a step
apart), the tiles and the strings in straight rows. A motif is drawn only inside the body and a quarter of a step
clear of the block and its marigolds (and of a screen border's band), and only where its mirror images across the
body's middles are as well, so there are as many rows over the block as under it: a block an odd number of px tall
stands half a px off the middle, and with that rule missing the bordered Title at 1404 x 1872 drew one row of
marigolds over its block and two under it (`wallpapers_are_centred_on_the_body`,
`the_title_s_wallpaper_is_the_same_above_and_below_the_block`). The step is an eleventh of the short side, or more
when the body would hold more than about 200 motifs; at most 300 motifs of at most 3 rectangles, so a wallpaper
stays under 900 of a pass's 2,500 commands at any body size
(`every_wallpaper_stays_within_the_budget_at_the_largest_size`, to 2560 x 2560). The menus have it; the pause card
has none (the board is behind it), and neither has play (8.4).

**The screen border** (Looks 46, `render::border`, 0.3.0: the owner liked Gotico and asked for "more bells and
whistles on the screen borders"). None, **Verja** (the default: a wrought-iron gate, spear and fleur-de-lis pickets
on two rails, a scrolled crest at the middle of the top, twisted posts down the sides), **Catedral** (lancet windows
glazed in the shades over a rail, ringed columns down the sides, rose windows in the corners) and **Tracería** (a
black stone parapet pierced with quatrefoils, a rose at each edge's middle, pinnacles at the corners): the judge's
first, second and third of eight takes. Each is a take in the block-character format of the logo
(`crates/app/src/takes/border-*.txt`; `render::take` reads it and names its problems), baked by the build script
(`crates/app/build.rs`) into runs of cells, so a pass parses nothing (parsing the takes in the first pass cost more
than half a call's instructions on the simulator). The band runs along the body's edges on every menu screen and
panel (the Title, the lists, the intros, every settings page, the results, the records, help, About, Controls, the
capture, the number pad), over the wallpaper and under the block. Play has none, and neither has the pause card,
which keeps 0.3.0's frame whole: play's margins are the pacer's zones (8.5).

- **Layout.** The cell is the largest whole number of px that keeps the corner within 6% of the body's short side
  each way (2 px at least). The corners stand in the body's corners (the other three are the first's mirrors), the
  units of each edge in a row centred between them, and what the units leave is filled with the fill's columns (rows
  down the sides), split between both ends, the last one cut where its end's share ends. A medallion stands in the
  middle of its edge over its box cleared to paper. The drawing is the take's cells exactly at every size, odd ones
  too (`the_band_is_the_takes_cells_exactly`); the edges tile with no gap and no overlap but under the medallions
  (`edges_tile_with_no_gap_and_no_overlap`); every block character mirrors as its shape does
  (`every_block_character_mirrors`). Tracería's rose at the middle of an edge is squeezed between the quatrefoils
  where the edge holds an even count of them, and its bottom pinnacles hang down, mirrored from the top; Verja's
  twisted posts read as zigzags, and Catedral's roses as gray buttons: the judge's notes, kept as drawn.
- **Rectangles.** The runs of one gray along each half-row are merged across the units, and a run the same in the
  half-rows under it is one rectangle as tall as all of them, so a rail or a post running a whole edge is one
  rectangle: about 600 to 900 on the screens of 8.4. A band is never more than `BAND_MAX` (1,200) rectangles on any
  body: a window more than twice as long one way as the other takes a larger cell, the least that keeps to it
  (`a_border_keeps_to_its_share_of_a_pass_on_any_body`). That bounds what a pass draws, not the work of laying the
  band out (below, "Grays and passes"). The busiest menu pass with a border (every screen and page,
  the number pad, five records a board, the wallpaper that draws the most, each border, both languages, at the sizes
  of 8.4, 2560 x 2560 and 2560 x 1440) is 1,588 commands, the Title at 2560 x 1440 with Catedral: under the
  simulator's 2,500 and the kit's 4,096 (`the_busiest_menu_pass_with_a_border_keeps_a_margin_under_the_kits_limit`).
- **Room.** The band stands where the margin was: a block's column and its frame's ornaments keep a gap (GAP) from
  the border's reach, its medallions' included, or the margin from the body's edge where that is more
  (`Sizes::edge`). Every block stays centred on the body, and a list pages sooner where it must (Looks at 1200 x 900
  has 13 pages, 11 without a border). A setting and the help line under it stand on one page: where both do not
  fit, the page breaks before the setting (`ui::paginate`: a note right under a control goes with it;
  `a_control_and_the_note_under_it_stand_on_one_page`). Before, a page could end on a setting and the next open
  on its help alone, the Screen border row's on Looks at 2480 x 1860 and 1200 x 900; a page more is the price where
  the pairs fill the pages (Looks at 1920 x 2560 with Catedral or Tracería has three, the last "Reset this page"
  alone). A menu whose tallest page cannot stand inside the band (help on a 1200 x 900 window, whose longest page
  is taller than that window even without a border, as in 0.3.0) is laid out as without one, and the band is drawn
  only where the block leaves it room (`ui::menu_inset`, `Deco::for_block`). The number pad's keys may go down to
  48 px high (64 before), so the pad stands inside the band on a 1200 x 900 window.
- **The block's corners.** With a border, its `[block-corner]` ornament (Verja's iron boss, Catedral's glazed boss,
  Tracería's square ring) takes the place of the Talavera tiles at the frame's four corners, mirrored to each, a
  third of it outside the frame, at the band's cell held so it reaches no further than the frame's marigolds
  (`frame_outer`); the double rules stay and show through the paper around it
  (`block_corners_stand_a_third_outside_the_frame`). The paper an ornament closes in (Tracería's ring's hollow,
  `take::Art::enclosed`, baked with it) is cleared before its ink, so the ring caps the rules' joint rather than
  showing their corner cut into specks inside it (`a_ring_s_hollow_is_cleared_over_the_frame`). With None the
  frame is 0.3.0's.
- **Grays and passes.** Catedral's glass, columns and roses and its corner boss are shades: drawn at full depth
  only, as the wallpaper is. A pass that may be refreshed fast draws the border's ink alone and asks for the pass
  that adds the shades (below; `a_pass_the_host_may_refresh_fast_adds_no_gray` steps to Catedral on fast passes). A
  border is laid out once for a body (`border::layout` keeps the last four) and drawn the same in every pass on it,
  so moving the focus changes none of its pixels and the host's refresh leaves it out
  (`moving_the_focus_never_redraws_the_border`). On the bodies of 8.4 the first pass on a body, which lays the
  border out, takes 5 to 7 million instructions on the simulator (less than a quarter of a call); a menu pass after
  it about 1.5 million (1.1 million without a border). The work of laying a band out grows with the long edge over
  the cell, and a window far longer one way than the other lays it out at the cell by the corner's share and then
  at larger ones until one keeps to `BAND_MAX`: there the first pass with a border can take more than half a call
  (Catedral's, measured: 19 million at 2560 x 640, 14 million at 2480 x 860 and 640 x 2560). No host gives an app
  such a body: the devices' are about 4:3, and Grimoire's desktop and iPad builds give an app a fixed 1860 x 2480
  panel. A host that did would need the layout bounded (the cell picked from a count of each piece's rectangles,
  one layout a body).
- **Pictures.** `borders.txt` (written by `make scripts`) pictures each border in turn, None first: the Looks page
  at its row, the Title, a level climb's results after a top out, the climb's records and the number pad. `make sim`
  runs it at host-sim's own size; the other sizes of 8.4 come from running it with `--size`.

**Grays at full depth.** A fast refresh shows a gray as black or white, so a pass that may be refreshed fast
adds no gray: no motif of the wallpaper and no shade of the logo that the last pass did not draw. Grimoire
refreshes a pass fast while the app animates, within its pause (1.5 s with the pen near) of the app's last fast
refresh or of the last pass the app asked for that refreshed anything, whatever that pass's own depth (KIT.md,
"How a pass follows input"). So a pass may be fast when it is drawn in the same call as a play pass (a run's end,
a pause, a restart: `screens::draw_chained`), or, on a host whose `KEYS_FAST` answers 1, within 2 s
(`GRAYS_WAIT_MS`) of the last play pass, of the last such menu pass, or of the last pass that answered one a menu
asked for (a menu key there is refreshed as a key in play is). Such a pass draws the block and its frame, keeps
the last pass's grays where it still has room for them (the motifs clear of both the last pass's block and its
own, the logo's shades where the last pass drew the banner), and asks for a pass in 2 s when it held any back; that
pass, at full depth, adds them (`grays_wait_for_a_pass_at_full_depth`).
`a_pass_the_host_may_refresh_fast_adds_no_gray` plays the host's rules over a run's end, menus, the passes asked
for, a wallpaper changed and a capture that times out, and checks every pass the host would refresh fast; the case
it was written for is a mode opened 100 ms after the pass that drew the wallpaper, its block smaller than Mode
select's.

**The logo** (the Title). `brand::LOGO` holds the wordmark as rows of block characters; the cell banner
(`render::banner`) draws them as pixel cells, each character a cell `c` wide and `2c` high cut in quarters: a full
block or X fills it, the half blocks and quarter blocks fill their parts, the three shades (light, medium, dark) are
grays 0xC0, 0x80 and 0x40 and are drawn only at full depth, anything else is paper. Runs merge into rectangles row
by row and down the two halves (a few hundred at most: `the_logo_is_a_few_hundred_rectangles_at_most`), and the
drawing is the cells exactly (`the_drawing_is_the_cells_exactly`). `banner::fit` takes the largest cell to 24 px
that fits the Title's room; the Title shortens its rows' height first (to 90, then 80 px with half the gaps) before
it lets the cell go under 10 px. A new wordmark is data: rows in `brand::LOGO`, any width, any number of rows. The
wordmark is the owner's pick of ten takes, Gotico (`crates/app/src/takes/logo-gotico.txt`, 15 rows of 70 cells: a
textura of pixel blocks, its M an arcade of two lancets glazed in the shades, over a swash strung with jewels;
`the_logo_is_the_gotico_take_exactly`). The word and the swash's centre jewel are centred 34.5 cells from the rows'
left edge, half a cell left of their middle (the swash runs a column further at its right end), so the Title centres
the jewel on the body (`brand::LOGO_AXIS`, 69 half cells from the rows' left edge) rather than the rows, as the take
would stand centred with one blank column at its left: its look is as drawn. Where the wordmark is as wide as the
block's room (the Manta's and the Scribe's bodies, either way up), the swash's last column stands up to half a cell
into the block's padding for it, so the jewel is on the body's middle to half a px at every size
(`the_logo_s_jewel_is_on_the_body_s_middle`).

Every menu stands in one centred column (`ui::column`: the body less its margins, at most eleven rows' height,
about 1300 px), its title and Back at the column's ends. Buttons and rows without a switch are short and
centred (`ui::button_w`: six and a half rows' height, about 770 px, wider only for a label that needs it), one
width for a whole screen: the Title's rows, the mode list, the settings' pages, a record, Start, Again, Resume
and "Reset this page" alike. A row without a switch is drawn as the kit's `button` with its label alone, 118 px
high: both themes centre a button's lone label, where the kit's `row` sets its label at the left beside an icon,
so every label in the stack is centred and no menu row has an icon (a record without a replay is drawn disabled).
The lines under them (a mode's description, the results, the pause card's hint, About) are centred; a line of
chips without a label is centred; selects, rows with a switch, the controls grid and help's paragraphs use the
whole column. The focused row is drawn with style 1 (selected), and **only the focus is ever filled** (0.3.0): a
primary button without the focus (Resume, Start, Again) is drawn plain, since both themes draw the primary style
as they draw the selected one, and two filled buttons read as two focuses (the owner saw Resume stay black on the
pause card with the focus on Quit to menu). The kit fills a selected chip the same way, so a line of chips fills
its chosen chip only while the focus is on that line; with the focus elsewhere the chosen chip is drawn plain with
a bar in ink under its label (an intro's variant, the records' mode, board and rules), and a line with no chip
chosen shows its focus by the ring (`only_the_focus_fills_a_chip`). A screen that opens on its primary button
asks for it by `Pos::PRIMARY`: a pause always opens on Resume, and the results on Again whatever the last results
were left on, as their Again moves with the lines above it (`the_focus_alone_is_filled_on_pause_intro_and_results`,
`the_results_open_on_again_after_every_run`).
A typed setting's row is its label at the left and the kit's `field` at the right (two fifths of the row, 300 to
520 px), ringed when focused. Menus are refreshed as Grimoire's own screens are (`Ui`, with its flash every
thirtieth).

### 8.9 Packaging (`tools/pack`)

`pack` (after `cargo build -p game-app --release --target wasm32-unknown-unknown`) writes `dist/<ID>/`:
`app.wasm`, `icon.ico` (the marigold as 32 x 32 and 64 x 64 32-bit BMP entries, drawn from the same pixel art)
and `package.yaml`:

```yaml
name: Muertris
id: muertris
version: 0.1.0
type: app
author: ganten1998
description: A falling-block puzzle game for e-ink, with a Día de Muertos look.
license: GPL-3.0-or-later
min_grimoire_version: 2.3.0
platforms: [all]
repository: https://github.com/ganten1998/muertris
artifact:
  path: app.wasm
  sha256: <computed>
  size: <computed>
capabilities: [storage:app-local]
spec:
  runtime: wasm
  entry: _start
  icon: icon.ico
  icon_sha256: <computed>
  icon_size: <computed>
  status_bar: false
```

The block above is `crates/app/package.yaml`, committed as written; `pack` fills in each `<computed>` and refuses a
manifest whose name, id, version, author or repository is not `brand.rs`'s, so the two cannot drift.
`tools/build-package.sh` builds `app.wasm` with the rustup toolchain and runs `pack`. `pack` refuses an `app.wasm`
over 512 KiB or one that imports anything outside 2.2's list (`game_app::abi::IMPORTS`). Installing is the owner's: copy `dist/muertris/` into the device's
`grimoire/packages/import/` with Developer mode on (2.8). No session installs anything.

`docs/DEVICE-TEST.md` (L4) is the owner's checklist: install by the import folder; keys and a pad with Shortcuts on
and off; Esc and the swipe suspend and resume; pace 150 / 200 / 250 on the Scribe and the Manta (moves arriving in
bursts mean the pace is too low), and 50 on the Manta with a Grimoire whose floor is 50, the move after a clear under
a tall stack and as Tierra's rubble rises too (on the Scribe 50 plays as 100); no flash in play; the clean at pause;
ghosting after 40 lines with cleaning off; every skin legible; landscape.

---

## 9. `tools/host-sim`: the app run outside Grimoire

A native binary (and its tests) that loads `app.wasm` with **wasmi =2.0.3** (`default-features = false`,
features `std`, `validate`, `auto-dispatch`, as Grimoire's `rust/Cargo.toml`; 2.0.3 is what Grimoire's `Cargo.lock`
builds, and 2.0.2 is yanked. `wasmi_core`, `wasmi_ir` and `wasmi_collections` are pinned `=2.0.3` beside it: wasmi
asks for them by `^2.0.3`, and their 2.0.6 does not build with wasmi 2.0.3) and `Config::default()` with
`consume_fuel(true)`, links fake `grimoire` and `grimoire_kit` imports, and runs scripts.

- **Imports**: every call of 2.2 (and the rest of level 1, so any module Grimoire would open opens here) with their
  exact signatures. Drawing goes into an 8-bit gray canvas (fills and outlines exact; text as a built-in 8 x 8
  bitmap font scaled to the height, a kit text vertically centred in its rectangle and a wrapped one centred as a
  block, as KIT.md says (until 0.3.0 the simulator drew them from the rectangle's top); kit elements as their
  frames and labels). Metrics as KIT.md's table (Gothic
  values). `clock_ms` is the script's clock. `state_get`/`state_set` use a file. `request_redraw` follows the host's
  rule (one standing, the soonest, at least the host's floor). The floor is 100 ms, and kit metric 52 `REDRAW_MIN`
  answers -1, as Grimoire at `cd1f52b0`; `--redraw-min N` (`Options::redraw_min`) makes a host that answers N, whose
  floor is N when N is from 50 to 100 (the Supernote port after Grimoire #542: 50). Metrics 50 `KEYS_FAST` and 53
  `HOLDS_CLEAN` answer -1 too, unless an option names a later Grimoire (below).
- **Budget**: fuel 30,000,000 per call, with the charges of APPS.md and KIT.md taken per import (text charges
  from the bitmap font's widths); the command, hit and text limits enforced. Every call reports fuel used and
  commands; a script fails when a call passes **50%** of the budget or 2,500 commands.
- **The host's refresh model**: 2.5 implemented as Grimoire's `apphost_tick` does it (input-owed passes `Ui`,
  asked-for passes `Fast` or `Ui` by the chained rule, the clean of worn parts after 150 ms, every 30th
  `Ui` a `Full`), with a panel model: a refresh rectangle is busy for 188 ms (`Fast`), 271 ms (`Ui`), 341 ms
  (`Clean`, `Full`); a refresh overlapping a busy one queues behind it. The log lists every refresh with its
  mode, rectangle, start and how long it waited. `--keys-fast` (`Options::grimoire`) is Grimoire 2.5.0's loop: a
  key's pass is `Fast` while the app animates, and a requested pass, as a key's, waits while the last fast refresh
  shows; `--holds-clean` one that also holds the clean while the app's next pass is due within the pause, until 10 s
  have passed without a change (2.5). `make sim` plays `device.txt` and `pause.txt` on both.
- **Scripts**: lines of `clock +N`, `key CODE down|up`, `tap ID`, `draw`, `run MS` (asked-for passes as the host
  would draw them), `png PATH`, `expect ...` (no `Ui`/`Clean`/`Full` refresh while live, no queued refresh, fuel
  under a share, a status line, passes less than N ms apart (`gaps <N`), no part of the play screen sent again
  within N ms by the status line's `sent=` (`paced N`)). Scripts live in `tools/host-sim/scripts/`.
- **Time in a pass**: by default a call takes no time, as on a very fast host. `--host-ms N` gives the host's own
  work in a drawing pass before `app_draw` (Grimoire's `kit_keep` copy and the white fill of `apphost_draw`) and
  `--fuel-per-ms N` the device's speed: a call takes its fuel / N ms, the app's clock (`clock_ms`, `now_ms`) moves
  through the call with the fuel used so far, `request_redraw` is stamped when it is called, and the loop's next
  wake is a poll after the iteration ended. The tick keeps its own start as `now` for the chain rule and for a
  request's due time, as `apphost_tick` does. `make sim` runs the hand-played scripts `device.txt` and `pause.txt`
  at `--host-ms 5 --fuel-per-ms 40000` and `--host-ms 8 --fuel-per-ms 25000` (a play pass of about 0.8M fuel in 25
  and 40 ms), and `pace.txt` (Screen pace 50) at `--redraw-min 50` and `--redraw-min 100` (and with no option, as
  every script), and at `--redraw-min 50` on both slow devices; then `tests/pace.rs` (`--ignored`: it needs the app
  built from the tree) holds pace 50 to pace 100 event for event on the hosts whose floor is 100, and to passes 50
  to 79 ms apart where it is 50, and plays `device.txt` on a computer's screen (a floor of 8, a loop that wakes
  every millisecond, a panel whose refreshes take no time, `Panel::instant`: 8.5 rule 4).
- **Time on a device**: with `HOST_SIM_WALL` set, each call prints the time it took on the machine running the
  simulator (`wall EXPORT FUEL COMMANDS MICROSECONDS`, and `wall render 0 0 MICROSECONDS` for the drawing of a
  pass's commands). The simulator built for `armv7-unknown-linux-musleabihf` runs on the Kindle Scribe itself, the
  engine Grimoire runs apps with: on 2026-12-18, `device.txt` with 0.3.8 took 2.05 ms a play pass on average (25 ms
  at most, about 0.73M fuel: some 350,000 fuel a ms, far faster than the slow devices above) and its commands 2.1 ms
  to draw. Grimoire's whole pass there was about 37 ms, most of it its own copy, white fill and compare of the
  4.6-megapixel screen, not the app.
- **Copied from Grimoire**: a few host functions are mirrored line for line so the numbers match: `line_in_reach`,
  `read_mem` and `write_mem` (`rust/src/wasmhost.rs`), `line_charge` and the kit's metric ids and text roles
  (`rust/src/kithost.rs`), and the engine setup and import tables (`rust/src/apphost.rs`, `kithost.rs`
  `KIT_CALLS`), all from Grimoire at `cd1f52b0` (GPL-3.0-or-later, as this repository). Each copy says so where
  it stands, so a later Grimoire can be compared with it by hand.
- **The word check** (section 15) is this crate's test `words.rs`.

Usage: `host-sim run target/wasm32-unknown-unknown/release/game_app.wasm tools/host-sim/scripts/race.txt
--out build/sim/`.

---

## 10. Gates

`make check` (L4 writes the Makefile; it runs with the rustup toolchain of section 3):

1. `make fmt-check` and `make clippy` (`cargo clippy --workspace --all-targets -- -D warnings`, native), with the
   pinned toolchain: the Makefile puts it first on the PATH, so a newer cargo found first on the PATH (a
   Homebrew one) does not decide the gate. The tree is also kept clean under the newer clippy that was at hand
   (1.99): its lints are taken when they are seen, not waited for until the pin moves.
2. `cargo test --workspace` (native: core, handling, play, app with `RecHost`, host-sim, the word check).
3. `cargo build -p game-app --release --target wasm32-unknown-unknown`; size under 512 KiB.
4. `host-sim` over every script in `tools/host-sim/scripts/`: a 40-line race, a level climb to level 5, a dig race,
   a Catrina run past line 100, the menus end to end, a suspend and resume, settings changes, both field heights,
   every skin, light on dark, each body size of 8.4, the slow devices, and Screen pace 50 on hosts whose floor is 50
   and 100 (9). `ui.txt` (0.3.0, written by `make scripts` with the play scripts) types on the number pad (a
   value refused, one set), shows the Title in every wallpaper, plays in Symbols at four hold sizes and places,
   and checks the focus on the pause card and an intro; it runs at each body size of 8.4 with the menus, looks,
   race and gallery scripts. `finish.txt` (written the same way) plays the finish: a race's countdown and first
   frame, its goal (the ended board and its banner, then results with a new best), a slower race (a place on the
   board), a top out (no place), and a race with a rule changed in Spanish (the custom rules' note and the longest
   statistics), then reads the results' pages with keys, and tops out a race with hold as large as a board cell at
   the right under Next; `well.txt` plays a race's countdown, first pieces, a pause
   and its resume with the grid's lines, its dots and none, then a race with the countdown off. Both run at each
   body size, and `tools/host-sim/tests/well.rs` steps them on `app.wasm`: the bare well and the first passes
   (8.4) at 1920 x 2560 and 1404 x 1872, the end banner at every size. The coach (0.3.10, 7.13): `escuela.txt`
   plays its intro, the first drills with the fewest keys, with a stray tap, in the wrong place and on a
   controller, a relaunch that resumes the run, a quit and a new run from the drill after the last, each step
   checked on the status line (`drills=`, `fewest=`); it runs at host-sim's size and at 2480 x 1860, 1920 x 2560
   and 1404 x 1872 (`COACH_SIZES`; at 1200 x 900 the intro pages, and the script reads the program's line there).
   `escuela-program.txt` plays the whole default program with five mistakes to its results, then Again: the
   places missed come first. `arcade.txt` chooses the Arcade style, reads the rows it decides on the Rules page,
   climbs to level 5 in it (6.3), finds the run on the Arcade board and plays six of the coach's drills by its keys, a
   relaunch among them. `meter.txt` (0.3.14, by hand) plays a run with a key every 100 ms to its top out and opens the
   tap meter, which leaves it out and says so, in both languages, at the coach's sizes; `tools/host-sim/tests/meter.rs`
   holds the meter at its longest to its frame.
5. `pack` builds `dist/muertris/` and its manifest matches the files.

---

## 11. Room to grow

- **A mode** is one `ModeId`, one `ModeInfo` row, one `ModeRun` variant with `on_start`, `on_lock`,
  `on_deadline`, `next_deadline`, `hud` and `outcome`, its strings, and its options as settings rows. Records,
  replays, the intro page and the mode list follow from the table.
- **A setting** is one id and one `SettingDef`; the page, storage and clamping follow.
- **A skin** is one const table of rectangles on a 12 x 12 design grid; ghost styles and grids likewise.
- **Storage** is versioned TLV with checked sections and kept unknown sections, so a newer version and an older
  one can share a save.
- **Replays** carry the engine version; a rules change bumps it and old replays say so instead of misplaying.
- **Front-ends**: `core`, `handling` and `play` know nothing of Grimoire. The native Kindle front-end (13), a
  desktop build, or a later two-player link are new crates over the same three.
- **The host**: section 12's changes each slot in without changing the game: event times feed the same
  `press(t, ..)`, lone modifiers become bindable codes that already sit in the defaults, a host pacing or A2
  hint makes `pace` lower.

---

## 12. Notes for Grimoire's host (proposals for the owner)

None of these is needed to ship; each would make play better on every device. They are Grimoire changes, for its
own issue and branch.

1. **Lone modifiers for apps.** While an app is open, pass Shift, Ctrl, Alt and Meta presses and releases to it
   as KEY events (codes 42, 54, 29, 97, 56, 100, 125, 126), leaving Grimoire's shortcut decoder as it is
   (`hidkeys_event` returns nothing for them today). Then Shift for hold and Ctrl for rotate left work, as in
   every competitive layout.
2. **The event's time.** Put the input's own time (CLOCK_MONOTONIC ms, low 32 bits, the base `clock_ms` uses) in
   KEY's `c`, now always 0 (a kit level 2 meaning). The game would place each input at its real moment
   whatever the host was doing.
3. **Pace asked-for fast passes by the panel**, as input passes are (`display_fast_busy`): draw a due request when
   the last fast refresh has ended, so passes never queue behind each other. The app's pace setting could then go to
   its least on any panel (50 ms where the host's floor allows it, 8.5).
4. **A2 for binary apps.** A manifest hint (`spec.panel: binary`) or a kit call asking for A2 on fast passes of
   an app whose play screen is pure black and white: about 94 ms a refresh instead of DU's 188. Proposed as
   Grimoire issue #599 (PR #601) with the key `spec.quick_refresh`, which the manifest now sets (2026-12-18).
5. **Hold the clean.** A kit call `clean_hold(on)` that keeps the clean of fast refreshes back while on (the
   pulse does this now by changing a few pixels every pass).
6. **Releases on detach.** When a keyboard or controller goes away, send the app a release for every key or
   button still held on it (and a kit event saying a device left, so a game can pause).
7. **Esc for apps that ask.** A manifest flag letting an app receive Esc, the two-finger swipe still leaving.
8. **Audio.** A host call for short sounds, for devices that have a speaker (none of the e-ink ones do).
9. **The chain counted from the request.** `apphost_tick` counts a requested pass as chained when its tick starts
   within the pause (150 ms) of the tick of the last requested pass, but the request's time runs from the moment the
   app calls `request_redraw`, after the host's copy, its white fill and the app's own work in that pass. An app
   that asks every pass for 100 ms keeps its fast refreshes only while all of that stays under about 20 ms (8.5 rule
   1; for 50 ms, about 70 ms). Counting from the moment the request fell due (or giving an app that asks every pass
   a pause of its asked time plus the poll and a margin) would make the rule independent of the device's speed.
10. **A request made in an input pass is due at once.** `Redraw::due` compares `now.wrapping_sub(asked)` with
   `after`, and the tick passes its own start as `now`; a request made during the pass input owed in that same
   tick is stamped later than `now`, the subtraction wraps, and the request is taken as due in the same tick:
   a second pass at once, whatever the app asked for (a 300 ms settle after a whole-screen pass becomes 0).
   Comparing as a signed difference (`(now.wrapping_sub(asked) as i32) >= after as i32`), or taking the request
   with `now_ms()` instead of the tick's start, fixes it. The game guards against it (8.5 rule 1); host-sim
   reproduces it (`a_request_made_in_an_input_pass_is_due_in_the_same_tick`).

---

## 13. Later: the native Kindle front-end

BRIEF.md's plan (its own A2 scheduler with waveform feedback, evdev with kernel event times, controllers through
the Bluetooth helper) becomes a new crate, `crates/kindle`, over the same `core`, `handling` and `play`, with
Grimoire's display and input modules vendored as BRIEF.md describes. Nothing in the three pure crates assumes the
app host: time is passed in, input arrives as `press(t, action)`, the screen reads a `View`. The renderer's zones
map onto that scheduler's zones. Not built in this phase.

---

## 14. Lane contracts

Four lanes work in parallel, each in its own git worktree, each on its own branch from `origin/dev`:

```sh
cd ~/Library/Caches/muertris
git fetch origin
git worktree add ~/Library/Caches/muertris-<lane> -b <branch> origin/dev
```

**The skeleton on `dev`.** `dev` holds every crate of section 3 with every public type and signature of this
document, compiling, with bodies that are placeholders where they are not yet the real thing: each placeholder
says `Placeholder (lane Ln)` in a comment, and tests that wait for a lane are `#[ignore = "pending: ..."]`. A lane
replaces the bodies in the files it owns; the stubs of the other lanes' crates are already there, so nobody stubs
locally, and merging another lane's branch replaces its stubs. `cargo test --workspace`, `cargo clippy --workspace
--all-targets -- -D warnings`, the wasm build, `host-sim run ... tools/host-sim/scripts/title.txt` and
`tools/build-package.sh` all pass on the skeleton; keep them passing.

Rules for every lane:

- Read this document whole, and LEGAL.md's "Terms to avoid".
- Own only the files listed for the lane. Create the two shared root files of section 4 with the `awk`
  commands, byte for byte; touch no other lane's files. A crate the lane needs and does not own (another lane's
  crate) is either **merged in** from that lane's pushed branch (`git merge origin/<branch>`: the lanes own
  disjoint files, so this is clean) or, until it exists, **stubbed locally** from the signatures in this
  document and never added to git.
- Never commit `Cargo.lock`, `target/`, `dist/` or `build/`. Add files by name; never `git add -A` or
  `git add .`.
- Commit with the repository's configured author (never `-c user.*`). Messages say what and why, and end with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Small commits.
- Push the branch to `origin` as work lands. Do not merge into `dev`; the integrator merges L1, L2, L3, L4 in that
  order and commits `Cargo.lock`.
- Build with the rustup toolchain on `PATH` (section 3). At most one cargo build at a time. Never touch a
  Grimoire worktree except reading `~/Library/Caches/grimoire-grimacs-ro`. Never run a GUI binary,
  never install anything on a device.
- Section 15's words, in code, comments, docs, strings, commit messages and branch names.
- A change to a public signature in this document needs the integrator's word; write it in the lane's report
  instead of making it.
- Finish with: tests green (`cargo test` of the lane's crates), `cargo clippy -D warnings` clean on them, the
  lane's report (what was built, what deviates from this document and why, what is left).

### L1: core rules

- **Branch** `lane/l1-core`, worktree `muertris-l1`.
- **Owns** `crates/core/**`.
- **Builds** `game-core` exactly as section 5: shapes, kicks, PCG32, the three randomizers, the queue, the board,
  the game state machine, events, snapshots, digests.
- **Tests** section 5.3, including the determinism property and the PCG32 vectors. `#![no_std]` holds (a test
  build for `wasm32-unknown-unknown` of the crate: `cargo build -p game-core --target wasm32-unknown-unknown`).
- **Depends on** nothing. Nobody waits on L1 to start, but L3 merges `origin/lane/l1-core` as soon as it has
  `Game` working, so push early (types first, then behaviour).

### L2: handling and the host simulator

- **Branch** `lane/l2-handling`, worktree `muertris-l2`.
- **Owns** `crates/handling/**` and `tools/host-sim/**`.
- **Builds** `game-handling` exactly as section 6, then `tools/host-sim` as section 9: wasmi `=2.0.3` with
  Grimoire's features and config; every import of section 2.2 and the rest of kit level 1 with their exact
  signatures; the budget model; the host refresh model and panel model; the script runner; PNG output (`png`
  0.17); the word check test (section 15). Its own tests use small modules written in the WebAssembly text
  format (`wat` as a dev-dependency) or byte by byte; it must not depend on `game-app`.
- **Tests** section 6.2's timelines and the determinism property; for host-sim: each charge against a hand sum,
  the redraw rule, chained and rested passes, the clean after 150 ms, the 30th `Ui`, a queued overlap, a
  call stopped at the budget, the word check over the repository.
- **Depends on** nothing.

### L3: play (modes, scoring, records, replays, settings, the save file)

- **Branch** `lane/l3-play`, worktree `muertris-l3`.
- **Owns** `crates/play/**`.
- **Builds** `game-play` exactly as section 7: `GameClock`, the session loop of 7.2, the eight modes of 7.4 with
  the curves of 7.5, points, attack and grades (7.6), stats, records, replays, the settings model and its table
  (7.10) with the default bindings, the save file (7.11), and the crate's strings in English and Spanish.
- **Tests** section 7.12.
- **Depends on** L1 and L2: merge `origin/lane/l1-core` and `origin/lane/l2-handling` when they have what you need;
  before that, write the data parts (settings, bindings, save file, records, replay codec, strings, curves,
  points, grades) against local stubs.

### L4: the app

- **Branch** `lane/l4-app`, worktree `muertris-l4`.
- **Owns** `crates/app/**`, `tools/pack/**`, `Makefile`, `docs/DEVICE-TEST.md`, and `README.md` (a short
  update: what the game is, how to build, how to install by the import folder).
- **Builds** section 8: the ABI and `Host` trait with `WasmHost` and `RecHost`; the exports; routing; every
  screen of 8.3; the play screen of 8.4 with layout, frame, skins, ghost styles, grids, pixel digits, the
  marigold (the calavera until 0.3.0) and papel picado; the pacer and pulse of 8.5; lifecycle and saving (8.6,
  8.7); menus with the kit (8.8); the app's strings in English and Spanish; `pack` (8.9); the Makefile targets of
  section 10.
- **Tests** natively with `RecHost`: navigation through every screen by keys and taps; key routing (bindings,
  menu keys, ignored releases, restart hold); the pacer's rules; command and fuel budgets of the worst play pass
  and of each menu; layout at each body size of 8.4; persistence moments (no `state_set` while live); `pack`
  output (sizes, digests, manifest fields). Once L2 is merged: `host-sim` scripts of section 10.
- **Depends on** L3 (and through it L1 and L2): merge `origin/lane/l3-play` when it has `Session` and `Settings`;
  before that, build the ABI, the menus, the renderer and the pacer against local stubs of `View`, `Settings`
  and `setting_defs`.

### Integration (after the lanes)

Merge `lane/l1-core`, `lane/l2-handling`, `lane/l3-play`, `lane/l4-app` into `dev` in that order, commit `Cargo.lock`, run `make
check`, then an adversarial review of the whole against this document, then fixes. The owner installs.

---

## 15. Words

From LEGAL.md, for everything in this repository except LEGAL.md itself (which names them on purpose):

- Never the original game's name or any word built on it; never its trademark word for the pieces, nor the
  generic maths word that shares its prefix; never the name or
  the abbreviation of the standard rotation system (say **standard kicks**, **rotate right**, **rotate left**);
  never the spin term named after the T piece (say **twist**, **mini twist**; `spin` is fine in code); never the
  folk tune; never another game's name.
- Use **piece** for the falling shapes (the letters I O T S Z J L are fine), **quad** for four lines,
  **streak** for consecutive difficult clears, **clean board** for an empty board after a clear.
- Mode names are the nine of 7.4. Describe modes in plain words ("line race", "level climb", "score attack",
  "calm", "dig race", "expert trial", "survival", "practice", "finesse coach").
- No em dashes anywhere.

- Avoid the other genre words LEGAL.md lists (the mode names other games use, the rule book's name, the words
  for a streak bonus and an emptied board); the words of the bullet above are ours.

The word check (`tools/host-sim/tests/words.rs`) walks the files git tracks, skips `docs/LEGAL.md`, and fails on
any listed word, case-insensitively (the three-letter abbreviation as a whole word only). The list is LEGAL.md's
"Terms to avoid", stored ROT13-encoded so the words never appear in the repository in plain text; add to it the
same way. Other games' names are kept out of the repository altogether: the check also reads a private list, one
word per line, from the file `MUERTRIS_EXTRA_WORDS` names or else `~/.config/muertris/words`, and checks those
words in every tracked file, LEGAL.md included; with neither file it says so and checks the rest. The check also
fails on an em dash in any tracked text file but LEGAL.md, and on one bracket it refuses.

---

## 16. Designer feedback

The owner's design decisions for Muertris, in their own words, newest first, dated in the owner's time (US
Central). A change that touches one of these follows it, or asks the owner first.

Quotes are the owner's words, shortened and edited in places. Each entry says what the decision set.

**2026-12-22, Arcade changes how pieces behave, not how fast you play.**

> i don't think the arcade features should lock you to that kind of handling timing - it's a feature meant to change
> BEHAVIOUR of pieces changing, not just limit your speed.

> it should be only those changes because the settings you have it locked to are ludicrously slow.

Set (0.3.13, engine 9, 6.3): those changes are its turns and kicks and its hard and soft drop. DAS, ARR and every other
timing and rule are the player's own in Arcade as in Standard; only 180 rotation and Kicks are the style's (7.10).

**2026-12-21, the Arcade style.** The owner's ask: Arcade is to be a whole way of playing, its turns, its delays and
the order things happen in, not two keys' meaning.

Set: turns, kicks and entry of the style's own (6.3), its runs on boards of their own (7.8), the coach's book for it
(7.13); runs of the style as it was play back as they were recorded, with no finesse (7.9). 0.3.12 gave it delays of its
own too, in whole frames; the words of the day after, above, took them out before it was published.

**2026-12-21, finesse in every mode.**

> OH -- one more thing on by default in muertris - finesse counter for all modes (Percentage and number or option)

Set (0.3.11, 7.14): every lock in every mode but Escuela judged against the fewest keys on the board as it is, as
the coach counts them; the clean percent and the faults shown as one statistic in play and on the results, on by
default; Looks > Finesse chooses both, the percent, the faults, or none. The coach's book learns from the places
judged by the table.

**2026-12-21, the field's height again, and multiplayer.**

> Next, if the size of the Muertris grid isn't already different enough, we need to ensure that change (i haven't
> counted the height) then make sure the modes are ready for multiplayer.

> oh keep in mind - i want invite systems setup early - for use initially with Muertris which must have a fully
> fleshed out multiplayer mode by the release of 3.0

Set (0.3.11, engine 7): 22 rows by default again, as before 0.3.9, and 24 (20 is no longer offered; engine 6's
replays keep their 20 rows, 7.9); a save's height carried over once (7.10). The first step of multiplayer, the
rules and their proof with no screen and no network, is section 17.

**2026-12-21, no ghost in the coach.**

> I want Muertris' Escuela mode to have a change - it must have the ghost piece OFF - this is good for two reasons -
> 1. The ghost piece obscures the readability of a piece that is close but not fully aligned with the expected
> placement, and 2. Finess is about speeding up/optimizing your play, and a robot wouldn't need a ghost piece anyway
> would it?

Set (0.3.10, 7.13): Escuela shows no ghost in any ghost style, whatever the Ghost setting says, and its intro lists
Ghost among the settings the mode sets. The well shows the piece and the place's dashed outline alone.

**2026-12-18, the coach, the lock and the display.**

> build Muertris' fixes - don't immediately lock a piece spawned above line, finesse mode, and whatever display
> quirks you were working on

Set (0.3.10): the lock rule of 0.3.9 pinned by tests (a piece that enters resting on the stack keeps its whole
lock delay, moves and falls, and only a lock wholly above the field ends the game: 5.2); the finesse coach built as
scoped below (Escuela, mode 8, 7.13); and the display question 8.4 had left open: a pass at full depth during play
now leaves the piece and its ghost out, and the clock stands until a fast pass shows them (8.4, "The first pass").
On the way, play no longer stands still on screen after a start or a resume with Keep the board fast off (8.5).

**2026-12-18, the finesse coach.**

> Also scope out the following: A Finesse Coach mode - based on the control style (Standard or Arcade),
> Displays the optimal key combo for placing pieces in a row. It should have a varied "program" of drills which
> changes based on your most frequent finesse mistakes e.g. 1st time playing, You get all minos in all positions in
> order. So maybe starting with the long mino, and you place every position in a row for that piece until the next
> piece. The program must default cover every mino, every position, in order, while displaying the proper keybind
> to land it

Set (0.3.10, 7.13): Escuela, "Finesse coach: learn the fewest keys for every spot." The fewest keys to each of the
162 places, found with the game's own moves and kicks, shown with the player's own bindings, ending with the
control style's drop (Arcade: the drop, then soft drop to lock). The default program is every piece in every place
in order, the long piece first; after it has been played through, the places missed most come first, each until it
is right three times in a row; the results show the three missed most with their keys.

**2026-12-18, the field's height and the lock out.**

> Also needed - make sure the grid is the standard height if not already, and make it such that pieces which spawn
> over the line do not end the game until they are "Locked."

> Yes, you can do all of that.

The field was 22 rows by default, and a lock that left any cell over the field ended the game: seven of the
owner's last eight runs ended so, on one or two cells. Set (0.3.9, engine 6): 20 rows by default (22 and 24 stay
settings), and a game ends at a lock only when the whole piece lies above the field; cells a lock leaves over it
stay in the rows over the well (5.2, Top outs).

**2026-12-17, the desktop's frame rate.**

> also is framerate limited heavily on the desktop version? It feels like it is but if so we need desktop to be
> unfettered

It was: Screen pace (200 ms by default) and the host's floor for asked-for passes (100 ms on the Mac) held play to
a few frames a second, rules made for e-ink. Set (0.3.8, with Grimoire's desktop answering its display's frame): a
computer's screen draws every frame at its own refresh, every change in the pass after it, with no pace, pulse or
clean (8.5 rule 4).

**2026-12-17, slams after the tap meter.**

> It's still not great - accidental slams to wall when changing directions especially. Keep in mind, this time, it
> happened even after using the tap tool which showed my taps as being sub 30ms often, and recommended 50ms to me.

The saved runs showed why: every slam was the player's own hold charging, taps in play of 45 to 107 ms against a DAS
of 50 or 67, while taps made on the meter ran under 30 ms. Set (0.3.8): the meter offers DAS from the taps in play,
read from the kept replays, counting a slide let go at once and taken back as a tap that ran past DAS (7.9, "Taps
in play"); taps made on the meter show, and offer nothing.

**2026-12-17, frame-counted auto shift.** Offered, for the repeats at DAS 70: a tap meter (A), auto shift counted in
frames as a choice (B), and a higher DAS (C):

> Do the frame counted DAS - It's standard and it may just fix the feel. I will mess further with the DAS but set
> the default at 100.

> A, B, C, but the frame DAS is just how the app has to work now, no option.

Set (0.3.7, engine 5): DAS, ARR and DCD count whole frames of a 60th of a second, always, with no setting for it
(6.2): a tap shorter than DAS never slides, whatever part of a frame it began in. DAS is 100 ms (six frames) by
default (7.10), the fields show the frames a value counts, and the tap meter on the Handling page shows how long
the player's taps are and offers the shortest DAS longer than every one (8.3).

**2026-12-17, the guiding words.**

> open issues for all of them - let's get Grimacs to an incredible state for being an "app" of our "app." I want
> people to fall in love with having handwritten notes and text files side-by-side, then having the zettel-kasten
> visuals as the candy. A few more things - does the desktop app have a landscape mode? If not, it needs one with a
> keybind. Next, for Muertris - something is just off even on the last desktop build with latest version of
> Muertris, on 70 DAS (something I can definitely manage on other platforms), I still get accidental repeats to the
> other side, there has to be some way to get this to work. Think of it like a falling-block player - The
> game's visuals are already secondary. A good player sees a spot for a specific piece's shape in their stack, then
> presses a sequence of inputs to get that specific spot in a specific orientation in their stack. What happens between
> A (seeing the spot) and B (the spot being occupied as envisioned) doesn't really matter, as long as that sequence can
> be quickly and RELIABLY be reproduced by a skilled or even novice player. Add a designer feedback section that quotes
> this prompt and any other design decisions I have explicitly made on Grimoire (Muertris and Grimacs especially).

Set: Grimoire passes each key's own time to apps (Grimoire #586) and 0.3.6 plays a key at that time (section
2.3, "A key is played at its own time"), so a sequence of keys comes out the same however busy the device was.

**2026-12-17, the Kindle.**

> Ok -- I have been testing. The gameplay experience is different for sure on Kindle. I tried with 50ms and 100ms
> screen time (I'm not sure that 50ms is even possible for the kindle?) and even with a higher DAS of 100 ish, I
> would still get accidental holds of keys registered by Muertris when rapidly double or triple tapping a key - I'm
> fairly certain this is on the software end, and can be addressed, no? Additionally, when the ghost piece moves
> over a placed piece that has a "hump," for a frame or two, the ghost piece morphs into something else - a
> different shape. Noticeable mostly on the kindle. Let's make the best possible Muertris experience we can - It's
> a staple of the app store now.

Set: a key read late is played when it happened (0.3.5, 0.3.6, Grimoire #586); a drawing pass waits until the last fast
refresh has shown, so the ghost is never seen half drawn (Grimoire #567).

**2026-12-16, handling defaults and the Arcade style.**

> Next set the default DAS 70ms and the default ARR instant. Also take a look at if buffering a direction before
> piece spawn should affect placement (include an Arcade control style while you're at it.)

Set: DAS 70 ms and ARR 0 by default; a direction held before entry moves the piece at entry; the Arcade control
style (0.3.4).

**2026-12-16, into the Store.**

> let's put muertris on the app store

Asked how, the owner chose "Rewrite history, then go public" and "Now, on 2.3.0 and later". Set: the public
repository and the Store entry (0.3.3).

**2026-12-16, lower handling defaults.**

> change the default handling values to lower as well in muertris

**2026-12-15, the next pieces and the top.**

> in muertris, I need a setting for the size not just of the hold, but the next pieces - they aren't colored, so
> they must be bigger so peripheral vision can handle them. Also reaching the top seems dodgy - I had a square mino
> near the top with one line of space and it said fin - likely because the next piece couldn't "spawn" - in modern
> titles, they can spawn above, but have to end below the top boundary.

Set: Looks > Next size; a piece enters above the well and ends only when its entry place is taken (0.3.2).

**2026-12-15, menus, logo, borders, skins.**

> the millisecond values for handling must be text fields -- smashing the plus minus is a hassle. next - center every
> menu - horizontally and vertically -- then design a logo for muetris - inspired by the "Grimacs" Ascii - Give me 10
> takes of your best effort and let me choose via a slideshow on desktop. Also - the centered elements can and
> should have an ornate design for borders as well as textures for the wallpaper.

> Also when paused - Resume stays black-focused even when the selection is moved to quit to menu - they both become
> highlighted. and if not already, we need options for hold piece size and placement on the hud

> also the calavera theme is a big miss - just do other shapes and symbols/patterns for another skin

> the finish screen needs centering too!!

> oh and the calavera behind the grid doesn't go a way for a while - it interferes with draw - just make the grid not
> have a background

> Gotico is the best - I just wish there were more bells and whistles on the screen borders - maybe an ornate border?

> border 8

Set: typed millisecond fields; every menu centred both ways; the Gotico logo; the Verja screen border (default);
no skulls, skeletons or bones anywhere, in skins, ornaments or logos; the well has no background, ever (0.3.0 to
0.3.2).

**2026-12-15, pace.**

> Also is 100ms the lowest screen frequency we can set? Muertris was sluggish last time.

Set: Screen pace down to 50 ms where the host allows it (0.2.2).

**2026-12-14, the Supernote.**

> 2. Muertris is playable, but pieces seem to slide out of control even with different handling settings. Also the
> menu buttons can be less long - centered means everything - and the game mode names when playing look bad with the
> gothic font. Fix those please.

Set: one short centred column of menu buttons; mode names in the game's own pixel capitals (0.2.1).

**2026-12-12, speed and the UI.**

> I want Muertris to be faster - it's laggy on input i think

> while i test, redo the UI - the skulls under the line or whatever are weird, and any toggle is highlighted black
> over the switches drawn, making them obscured. Next, make the main menu centered on the page - it doesn't need to
> be top bound. Since we have back buttons already, ESC shouldn't escape all the way to the Main grim menu, it should
> activate the back key. Next the 100ms screen pace is better, but not good enough for semi-real falling-block
> play, esp if we planned multiplayer. Additionally there should be a default skin which differentiates the colors
> with approximate grayscale equivalents - or just make them colored in case of a color port down the line.

Set: Esc is Back in the app; a key is drawn at once; the Tones skin (its own palette, by tone) as the default
(0.2.0).

**2026-12-12, the game.**

> Continue and finish muertris

> so it should have modes, and minimal graphics + pleasing sound if any at all. It must also have standard competitive
> falling-block toggles in settings. DAS, ARR, ghost piece on or not, so forth, and it must be compatible with basic
> competitive falling-block commands on the keyboard the user is connected to, on both platforms.

> muertris is fine

Set: eight modes, the handling settings, a Grimoire app package for every device; the name stays.

**2026-10-27, the brief.**

> an app which more or less uses its [Grimoire's] aesthetic/design philosophy, and reuses grimoire's controller
> connectivity/bluetooth and anything else that would help it -- Muertris -- same package handling and update
> system, a falling-block game that is meant to play as good and as fluid as we can get it on an actual scribe
> screen (careful about refreshes and when to do them and knowledgeable about limitations. Needs counter and non
> counterclockwise rotation, hold, soft drop, hard drop, and adjustable visuals and das arr etc values within
> reason.

> ALL RUST all from the new get-go

---

## 17. Versus

The owner's ask (16, 2026-12-21): the modes ready for multiplayer, with invites early and a full two-player
Muertris by Grimoire 3.0. **M1**, this section, is everything that can be built and proven with no screen, no host
call and no network: pure code in `game-core` and `game-play`, and tests. The later steps (the lobby and play
screens, the host's calls that carry messages, the network, invites) build on it and are not described here.

Two seats, 0 and 1. Seat 0 is the **host** (it sends Go), seat 1 the **joiner**. Everything is integer and
deterministic on each seat's own session clock. A versus run is engine 7 (0.3.11) or later, and each seat plays its
own control style (17.3).

### 17.1 Public API (exact)

```rust
// game-core, lib.rs
/// Whether runs of an engine may carry rubble from outside (engine 7 on, 17.2).
pub const fn carries_outside(engine: u16) -> bool;

// game-play, lib.rs (beside 7.1's modules)
pub mod versus; // DuelRules, LostPeer, Format, VersusStart, Attack, SeatEnd, RoundResult, Match, round_seed,
                // hole_of, lost_peer_result, seat_end, verify_round, verify_match, RoundProof, Verdict, Reason
pub mod wire;   // Message, Hello, Refusal, Summary, EndNote, Why, Chunk, Gather, OutOfOrder, chunks, rules_hash,
                // MESSAGE_MAX, CHUNK_MAX, CHUNKS_MAX, WIRE_VERSION

// replay.rs: an engine 7 replay's outside events and its versus start
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutsideEvent { pub t: Micros, pub after: u32, pub number: u32, pub rows: u8, pub hole: u8 }
pub struct ReplayHeader { /* 7.1's fields, then */ pub versus: Option<VersusStart> }
pub struct Replay { pub header: ReplayHeader, pub events: Vec<InputEvent>, pub outside: Vec<OutsideEvent> }

// session.rs
impl Session {
    /// A seat's run of a versus round (engine ENGINE_VERSION): `start` from `Format::start`.
    pub fn versus(start: Start, vs: VersusStart) -> Session;
    pub fn versus_start(&self) -> Option<&VersusStart>;
    /// Rubble from outside that enters at once (17.2). False when refused: an engine before 7, a versus run, a
    /// finished run, no rows or a hole outside the field.
    pub fn add_rubble(&mut self, t: Micros, rows: u8, hole: u8) -> bool;
    /// An attack that arrived (17.3): it waits in this seat's queue. False when refused: not a versus run of a format
    /// that trades rubble, a finished run, no rows or more than the board.
    pub fn receive(&mut self, t: Micros, number: u32, rows: u8) -> bool;
    /// The attacks this seat has sent, in order (17.3).
    pub fn sent(&self) -> &[Attack];
    /// Rows waiting in this seat's queue.
    pub fn waiting(&self) -> u32;
}
```

```rust
// versus.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DuelRules {
    pub telegraph_ms: u32, // 500: an arrival this old may enter
    pub cap: u8,           // 8: rows that enter at one lock
    pub tie_ms: u32,       // 100: two ends this close void the round
    pub skew_ms: u32,      // 200: an arrival may read this much before its sending
    pub late_ms: u32,      // 3,000: an arrival later than this is Unverified
    pub rounds: u8,        // 2: rounds to win the match (1, 2 or 3)
    pub lost_peer: LostPeer,
}
impl Default for DuelRules;
impl DuelRules {
    pub const ROUNDS: [u8; 3]; // 1, 2, 3
    /// When a seat still playing stops after the other's run ended at `other_end` (17.4).
    pub fn stop_at(&self, other_end: Micros) -> Micros;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum LostPeer { #[default] VoidUnlessToppedOut = 0, Forfeit = 1 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Format { Race = 0, Clash = 1, DigRace = 2, LastStanding = 3, Duel = 4 }
impl Format {
    pub const ALL: [Format; 5];
    pub const fn from_index(i: u8) -> Option<Format>;
    pub const fn mode(self) -> ModeId;
    /// Whether the seats send each other rubble (Last standing, the Duel).
    pub const fn trades_rubble(self) -> bool;
    /// The variant a round plays: the one asked, held to the mode's; Tierra's default in the Duel.
    pub fn variant(self, variant: u8) -> u8;
    /// A seat's start: the format's mode, the variant, the round's seed, the standard board, the player's own
    /// handling, looks, screen, general settings and bindings, the countdown on.
    pub fn start(self, variant: u8, seed: u64, player: &Settings) -> Start;
    /// The round's result from the two seats' ends (17.4).
    pub fn decide(self, ends: [SeatEnd; 2], rules: &DuelRules) -> RoundResult;
    /// Whether a seat still playing stops (17.4) when the other's run ends with `end`.
    pub const fn stops_on(self, end: End) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersusStart { pub format: Format, pub seat: u8, pub match_seed: u64, pub round: u16, pub rules: DuelRules }
/// An attack as it crosses: the sender's number for it (0, 1, 2 ... each round), its rows, the sender's match time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attack { pub number: u32, pub rows: u8, pub t: Micros }
/// How a seat's run ended, read from its replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatEnd { pub end: End, pub at: Micros, pub time: Micros, pub score: u64, pub lines: u32, pub rubble_left: Option<u32> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundResult { Won(u8), Void }

pub fn round_seed(match_seed: u64, round: u16) -> u64;
/// The hole column of attack `number` as it enters seat `seat`'s field in the round of `seed`.
pub fn hole_of(seed: u64, seat: u8, number: u32) -> u8;
/// The round's result as the lost-peer policy gives it: `lost` dropped, the other seat's end if it had one.
pub fn lost_peer_result(rules: &DuelRules, lost: u8, other: Option<SeatEnd>) -> RoundResult;
pub fn seat_end(replay: &Replay) -> Option<SeatEnd>;

pub struct Match { /* private */ }
impl Match {
    pub fn new(format: Format, variant: u8, match_seed: u64, rules: DuelRules) -> Match;
    pub fn round(&self) -> u16;            // the next round's number
    pub fn seed(&self) -> u64;             // its seed
    /// Seat `seat`'s start and versus start for the next round, with the player's own settings.
    pub fn start(&self, seat: u8, player: &Settings) -> (Start, VersusStart);
    pub fn record(&mut self, r: RoundResult); // nothing once the match is won
    pub fn results(&self) -> &[RoundResult];
    pub fn wins(&self) -> [u8; 2];
    pub fn winner(&self) -> Option<u8>;
    pub fn rematch(&self) -> Match;        // the same format and rules, a new match seed
    // and format(), variant(), match_seed(), rules()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict { Verified, Unverified(Reason), Mismatch(Reason) }
/// Why (17.6); seats are the receivers' for the attacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Header(&'static str), Digest(u8), NotSent { seat: u8, number: u32 }, Rows { seat: u8, number: u32 },
    Hole { seat: u8, number: u32 }, Early { seat: u8, number: u32 }, Late { seat: u8, number: u32 },
    Missing { seat: u8, number: u32 }, Result { claimed: RoundResult, found: RoundResult }, LostPeer,
    Match(&'static str),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoundProof { pub replays: [Option<Replay>; 2], pub claimed: RoundResult }
pub fn verify_round(replays: [&Replay; 2], rules: &DuelRules, claimed: RoundResult) -> Verdict;
pub fn verify_match(rounds: &[RoundProof], rules: &DuelRules, claimed: Option<u8>) -> Verdict;
```

### 17.2 Rubble from outside (engine 7)

A session can be given rubble from outside: rows and their hole column, at a time. It goes through the core's own
`add_garbage` and its rules (5.2): a piece in play rides up, rows that come while a clear waits go in after the
collapse, rubble that lifts the stack past the rows over the field ends the run (`PushedOut`), and rows at the very
moment a piece entered go in under it.

Each is an **outside event** of the replay, beside the key events: its time (a whole millisecond, as inputs are),
`after` (how many key events were logged before it, so that the two lists play back in the order they happened,
whatever two calls at one millisecond did), its `number`, its `rows` and its `hole`. How it enters is the run's:

- **At once** (`Session::add_rubble`), in a run that is not versus: its number counts the run's outside events.
- **As an arrival** (`Session::receive`), in a versus run whose format trades rubble: it waits in the seat's queue
  and enters by the duel's rules (17.3). The session takes the hole from the hole stream (17.3) and logs it.

The replay alone plays it back: `ReplayPlayer` gives each outside event to the session at its time, before key
event `after`, and the session does with it what the header's versus start says. Only engine 7 replays carry
outside events and a versus start; an older replay's encoding does not change by a byte. Engine 7's encoding
adds, after the key events: the count of outside events, each as varints of `after` and of the milliseconds since
the one before (the first from 0), its number, then `rows` u8 and `hole` u8; then the versus start: 0, or 1 and
format u8, seat u8, match seed u64, round varint, then the rules (telegraph, tie, skew and late in ms as varints,
cap u8, rounds u8, lost peer u8). `decode` refuses a hole outside the field, rows outside 1..=40, an outside event
out of time order with the key events around it, a seat other than 0 or 1, an outside event in a versus run of a
format that trades no rubble, and a versus start in an engine before 7.

A versus run is never suspended: leaving it is a quit (a forfeit, 17.4). `Session::encode` of an engine 7 run
ends with its outside events (beside the key events it keeps) and a versus flag; `decode` refuses a run whose
flag is set. Rubble at once survives a suspend like any input.

### 17.3 The duel's rules

All of them are in `DuelRules` (data, so the owner can tune them on a device), and every format that trades rubble
plays by them.

- **The round's seed** is `round_seed(match seed, round)`: a PCG32 draw from the match seed on stream 0x100 + the
  round. Both seats get it, so the same pieces (and in Cripta and Tierra the same rubble of their own).
- **The board** is the standard board for every format (every Rule setting and mode option at its default, the
  variant aside). Handling, looks and bindings are each player's own (`Format::start`), and so is the control style, a
  Handling setting: a seat that has chosen Arcade plays its run by that style's turns and drop keys (6.3), the other
  by its own. Rubble, attack, offset and the clocks are the same for both.
- **Attack sent**: each lock's attack by the table of 7.6, exactly (`score::attack`).
- **Offset**: a lock that clears lines first cancels rubble waiting in its own queue, oldest first, as much as
  its attack, whether it has waited its telegraph or not; only the rest is sent, as one attack with the next
  number (0, 1, 2 ... in each round). A clear never takes rubble in.
- **Arrival and entry**: an attack that arrives waits in the receiver's queue with its arrival time. At a lock
  that clears no line, rubble whose arrival is at least `telegraph_ms` old enters, oldest first, at most `cap` rows
  at that lock; the rest waits, a split attack keeping its arrival and its hole. The rows of one lock go in at the
  lock's moment as one `add_garbage`, the oldest highest (as if each row had been pushed in from the bottom in
  turn), after the mode's own reaction to that lock.
- **Holes**: every row of one attack has the same hole. Attack n's hole in seat s's field is `hole_of(round seed, s,
  n)`: a PCG32 stream of the round's seed (stream 0x200 + s) draws the first attack's column from all ten and each
  next one from the nine others than the one before, numbered by the sender's numbers, cancelled attacks included.
  Both devices know it without sending it; the receiver logs it with the arrival (17.2), so a changed hole shows.
- **A round** ends when both seats' runs have ended (17.4), and is decided by the format. Two ends within `tie_ms`
  of each other on the match clock void a survival round: it is played again on the next round seed.
- **A match** is first to `rounds` rounds (1, 2 or 3; 2 by default). A void round is played again on the next round
  number, so on a new seed. `Match::rematch` starts a new match on `round_seed(match seed, u16::MAX)` as its seed.
- **A lost peer** (the transport says the other device is gone): the seat left stops its run (a quit) and the round
  takes `lost_peer_result`. `VoidUnlessToppedOut` (the default): the round is void, unless the seat left had already
  topped out, when the lost seat takes it. `Forfeit`: the lost seat loses the round. A lost peer ends the match
  (abandoned, no winner) whatever the round's result.

**The match clock** is each seat's own session clock, 0 at the round's Go (17.5). The host starts its clock as it
sends Go. The joiner starts its own at Go's arrival less half the round trip of its Ready: the time from sending
Ready to Go's arrival, less the time the host held the Ready before answering (Go carries it). With each message
taking 0 to 400 ms, the two clocks then agree within 200 ms, the skew 17.6 allows.

### 17.4 Formats on the modes that exist

| format | mode (variants) | what is the same | trades rubble | the round's result |
|---|---|---|---|---|
| Race | Carrera (20, 40, 100 lines) | the seed: the pieces | no | a goal beats no goal; two goals: the lower play time; neither: the first end loses |
| Clash | Vela (2, 3 minutes) | the seed: the pieces | no | the higher score (a top out keeps its score) |
| Dig race | Cripta (10, 18, 100 rows) | the seed: the pieces and the rubble | no | as Race |
| Last standing | Tierra (Calm, Standard, Fierce) | the seed: the pieces and the rising rubble | yes | the first end loses |
| Duel | Tierra, without its rising rubble | the seed: the pieces | yes | the first end loses |
| (none) | Vigilia, Catrina, Ofrenda, Taller, Escuela | | | no live format: a climb, a trial, calm, practice and the coach are played alone |

A seat's **end** is how its run ended (top out, goal, time up, quit) and when, on its match clock (`SeatEnd`, from
its replay). `Format::decide`, in order:

1. A quit more than `tie_ms` before the other's end is a **forfeit**: that seat loses, in every format.
2. The format's rule of the table. Where it says "the first end loses" and the two ends are within `tie_ms` of each
   other, the round is void (both topping out within 100 ms); equal play times or scores void it too, and so do two
   ends within `tie_ms` of each other in a Clash when either is a quit.

When the other seat's run ends, a seat still playing **stops** (a quit, but no forfeit: it comes after the other's
end) at the other's end time plus `tie_ms` plus 1 ms on its own clock, or at once if that is past, so that its replay
shows it alive past the tie window; a top out in that window voids a survival round. In a Clash each seat plays its
own candle to its end, and only a forfeit stops the other (`Format::stops_on`).

A versus run enters no record (its outcome is never ranked), and its lifetime counts grow as any run's do.

### 17.5 Messages

`wire.rs` encodes and decodes; nothing else. Each message is at most `MESSAGE_MAX` (1,024) bytes: a tag byte, then
its fields (integers as varints unless sized).

| tag | message | fields |
|---|---|---|
| 1 | Hello | wire version u8 (1), engine u16, mode u8, variant u8, format u8, rules hash u32 (a layout every version keeps, mode and format as raw bytes, so a newer device's Hello still reads and is refused) |
| 2 | Ready | none |
| 3 | Go | match seed u64, round, held (ms the host held the joiner's Ready) |
| 4 | Attack | number, rows u8, the sender's match time (ms) |
| 5 | Summary | stack height u8, rows waiting, lines, score: for the other's display only, never for a result |
| 6 | End | why u8 (topped out, goal, time up, quit, stopped), the digest u32, the match time (ms) |
| 7 | Chunk | index, total (at most 1,024), then the bytes to the message's end (at most 1,000): a replay in pieces |
| 8 | Rematch | none |

The rules hash is FNV-1a over the format, the mode, the variant, every Rule setting and mode option of the
format's start (id and value) and the DuelRules' encoding. The control style is not in it (17.3): nothing on the wire
says it, and a seat's replay, which carries its settings, does. `Hello::agree` refuses unequal Hellos with a reason:
`Refusal::Engine` (a different wire version or engine) or `Refusal::Rules` (a different mode, variant, format or
hash). `decode` refuses a wrong tag, a value out of range, a message cut short or with bytes left over, and never
panics on any bytes (a test feeds it random and damaged ones). A replay goes as `chunks(bytes)` and comes back
through `Gather`, which refuses a chunk out of order or of another total.

Each round: both seats send Hello once and compare (a Rematch keeps what they agreed); the joiner sends Ready; the host, ready itself, sends
Go and starts; attacks and summaries go as they happen (a Summary at each lock); a seat whose run ends sends End,
then its replay's chunks; with both replays in hand each seat verifies the round (17.6) and the match goes on, or
ends, or a Rematch from both starts the next match.

### 17.6 Proof of a match

`verify_round` plays both replays and answers **Verified**, **Unverified** (with a reason: the result may be true,
but the replays cannot show it) or **Mismatch** (with a reason: the replays contradict the claim or each other). A
Mismatch outranks an Unverified; the first of each kind is the reason given.

1. Headers: both engine 7 or later with a versus start; the same format, match seed, round and rules (the rules
   given), the seats 0 and 1, the seed `round_seed(match seed, round)`, the format's mode and the same variant, the
   standard board or, in the Arcade style, the Arcade board (7.4) and the countdown on. Else Mismatch.
2. Each replay ends on its digest. Else Mismatch.
3. For each receiver (formats that trade rubble): its outside events are the other's sent attacks, in order, from
   the first: the same number and the same rows (a gap in the numbers, an attack never sent or changed rows is a
   Mismatch) and the hole `hole_of` gives (else Mismatch). Each arrival is no earlier than its sending less
   `skew_ms` (else Mismatch) and no later than its sending plus `late_ms` (else Unverified: a bad network). A sent
   attack missing at the end of the list, whose sending plus `late_ms` came before the receiver's end, is
   Unverified (late or withheld, the replays cannot tell). A format that trades no rubble has no outside events.
4. The claimed result is the one `Format::decide` gives from the two ends. Else Mismatch.

`verify_match` verifies each round (the worst verdict stands) and the match: rounds numbered from 0 in order, one
match seed, format, variant; the round results add up to the claimed winner at the last round and at no round before
it. A round with a replay missing (a lost peer) must claim what `lost_peer_result` gives from the replay there; a
void one needs nothing more, any other is Unverified (its proof is missing), and it must be the last round: the match
is abandoned, its claimed winner None. A match neither won nor abandoned is a Mismatch (a proof is of a match over).

The cost is two replays played back, about as much as playing the round: `tests/versus.rs` times a long duel
(`a_long_duel_s_proof_is_timed`).

**Still open before anything arrives from outside**: a limit on a replay's `end_time`, checked before `Replay::verify`
or `verify_round` plays it. Wherever a run has gravity, playing it back costs by the time it spans, so bytes made on
purpose with a far end would hold a call for as long as they like. (The app calls neither yet; a suspended run is held
to its own time as it is read, `Session::decode`.)

### 17.7 Two players in one test bench

`crates/play/tests/bench/mod.rs`, test support of the play crate: it needs only the pure crates, runs in `cargo test`
on every gate, and is deterministic, which a tool beside host-sim (the app, the host, the wasm) would add nothing to.
It runs two sessions against each other:

- **Bots**: each seat's own, seeded. At each new piece, after a seeded think, the bot tries every turn and column
  on a copy of the game as it is (the session tests' own placement search, `tests/common`), scores the board each
  leaves (lines, rubble dug, height, holes, blocks over holes, bumps), takes the best or, by a seeded share of
  mistakes that grows with the round's time, a random turn and shift, and presses its keys: a key every 40 ms, each
  held 15 ms, the hard drop last. Its times are its session's clock, so two bots of one seed on one seed play the
  same run.
- **The channel**: ordered and reliable, each message delayed by a seeded schedule of 0 to 150 ms with bursts (3 to
  10 messages at 300 to 400 ms), a message never before the one sent before it; every message is encoded and decoded
  on its way. A seat can drop out: from a moment on, nothing more of it arrives, and the other is told so later. The
  joiner's messages can stall: from one moment to another, each waits a set time more.
- **The flow** of 17.5, with the clocks of 17.3, and each round verified by both seats on what they received.

Same seeds and schedule, same two digests every time (`the_bench_is_deterministic`). Tests: a full match in every
format; a duel of the two styles, Arcade in either seat, both seats winning rounds and trading rubble, proved by
`verify_match` (`a_full_duel_of_the_two_styles`); simultaneous top outs (two bots of one seed, the round void and the
next on a new seed); rubble arriving at the instant of a lock (before it and after it at one millisecond, played back
alike), during a clear and during the countdown; offset cancelling exactly; the cap; a lost peer under both policies; a
rematch; and each tampering caught: a dropped attack, changed rows, a changed hole, an arrival moved before its window
(Mismatch) and one past it (a stall: Unverified), a forged result, other rules and a changed digest.

### 17.8 Choices for the owner

Where the ask was silent or could be read two ways, M1 took the simplest deterministic reading:

1. **The Duel's run** is Tierra's (Slow gravity, a top out ends it) without its rising rubble: the other seat's
   rubble is the only rubble. Its variant is Tierra's default and does nothing.
2. **Every format plays the standard board.** Hello still compares the rules' hash, so custom boards agreed by both
   would need only a way to choose them.
3. **Holes** are keyed by the round's seed (from the match seed and the round), so each round has its own columns. A
   cancelled attack keeps its number and its column: the next attack's column differs from it.
4. **Offset** cancels any rubble waiting, telegraphed or not.
5. **Entry order**: the oldest rubble ends highest; a split attack's rest keeps its arrival and hole.
6. **Ends**: the first end decides (rules of 17.4); a quit before the other's end is a forfeit; draws (equal play
   time or score) void the round like a tie; the seat still playing stops itself past the tie window.
7. **Clash**: a top out ends a seat's candle with its score standing; it does not lose by itself.
8. **Every format is a match of rounds**, first to `rounds`, void rounds replayed on the next seed.
9. **The clocks**: Go carries the time the host held the joiner's Ready, so the joiner starts at half the round
   trip (one field more than the ask's "match seed, round").
10. **A lost peer** ends the match, its round by `lost_peer_result`; such a round is Unverified unless void.
11. **Late or missing**: a gap in an attack's numbers is a Mismatch; attacks missing at the end of the list past
    their window, or arrivals past `late_ms`, are Unverified.
12. **Versus runs** enter no record and are never suspended (leaving is a forfeit).
13. **A summary** goes at each lock.
14. **A proof is of a match over**: `verify_match` of a match neither won nor abandoned is a Mismatch.
15. **An attack's time on the wire** is whole milliseconds; the proof reads the exact time from the sender's replay.
16. **Each seat plays its own style** (0.3.12): Standard and Arcade (6.3) may meet, neither is told the other's, and
    nothing evens out what the two styles' turns and drop keys are worth. The other ways: both play the host's, or the
    lobby says each seat's.
