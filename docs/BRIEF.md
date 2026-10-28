# Muertris: brief for a cloud session (all Rust, from the first line)

Written 2026-10-27 by Claude for a Claude Code cloud session. Everything the session needs is here or in the files
it names. The working name is **Muertris**; Phase 0 settles the final name with the owner.

## The owner's ask

The owner wants an app that:
- uses Grimoire's aesthetic and design philosophy;
- reuses Grimoire's controller and Bluetooth support, its package handling and its update system, and anything else
  of Grimoire's that helps;
- is a falling-block puzzle game that plays as well and as fluidly as it possibly can on a real Kindle Scribe screen.
  It must be careful about refreshes and when to do them, and knowledgeable about the panel's limits;
- has clockwise and counterclockwise rotation, hold, soft drop and hard drop;
- has adjustable visuals, and DAS, ARR and similar values that can be tuned within reason.

It is **all Rust from the first line**. It must stay current with what Grimoire has learned about Kindle hardware,
software timing and conventions.

**It is an original game in its genre.** It has its own name, its own Día de Muertos look and its own menus.
- No other game's name, logo, music or distinctive look.
- Keep trademarks out of code, comments, docs, strings, commit messages and branch names. Describe mechanics
  plainly ("wall kicks", "the seven-piece bag").
- The legal brief in Phase 0 rules on borderline terms (piece letters, spin names).

## Design decisions already made (from an earlier draft; reuse the thinking)

- **Pure rules engine.**
  - The game runs on a clock the caller passes in.
  - Input is applied at the kernel's event time, so the outcome never depends on main-loop lateness.
  - A 10x40 board shows 20 visible rows. Pieces live in boxes with kick lists.
  - The queue is two 7-bags, with up to 6 previews.
  - Modes: Marathon, Sprint, Ultra, Zen.
  - The scoring notice covers spins, minis, back-to-back, combos and perfect clears.
- **Pure handling.**
  - DAS, ARR and DCD (the delay after a rotation, hold or spawn), plus SDF.
  - Presses of one action from two inputs count once.
  - Repeats land at their exact moments, event by event (the handler steps the game event by event).
  - A charged direction moves a new piece at once.
  - When both directions are held, the newest wins. Letting it go hands over to the other, whose delay restarts.
- **Pure e-ink scheduler.**
  - The game screen is pure black and white, so every change can go out as A2.
  - It never sends a rectangle over one still playing. The canvas always holds the newest picture, and a change
    that was blocked goes out the moment the old refresh ends, so it is at worst one waveform late and never builds
    a backlog.
  - Waveform lengths are learned from the driver's completion answers, quickly upward and slowly downward, which
    follows the panel's temperature.
  - Dirty cells are planned into rectangles that cover only dirty cells (row runs, stacked where rows match), so an
    untouched neighbour is never kept busy.
  - The rest of the screen is cut into zones (hold, next, each stat, the notice), each refreshed on its own.
- **Skins.**
  - Día de Muertos pixel art on a 12-design-pixel cell grid (11 px block plus a 1 px gap), in pure black and white.
  - Papel picado flags, a sugar-skull calavera, and four block skins:
    - papel: a texture of its own for each piece;
    - solido;
    - calavera: a tiny skull in every block;
    - hueso: hollow.
  - Ghost styles: outline, dots, corners. Grid styles: dots, lines.
  - A thick-and-thin frame with lozenge corners.
- **Settings.**
  - The tunables below, records per mode, and 2 binding slots per action for keys and for pad buttons.
  - Light and warmth, sleep, and the update channel.

## Kindle platform knowledge (learned building Grimoire; treat it as hard fact)

**Device.**
- Kindle Scribe 2 (2024): FW 5.20.1, kernel 4.9.77-lab126.
- MediaTek MT8512 with 2 Cortex-A7 cores.
- 1860x2480 at 300 dpi, grayscale panel.
- The panel is driven by Amazon's `hwtcon_v2` e-ink driver, an mxcfb-like ioctl API, used through FBInk.
- Also design for the Scribe 3 and the Colorsoft, whose colour panel is 32 bpp and needs MDP waits.

**E-ink timing** (measured with the panel at 24-27 °C; 85 Hz frames of 11.8 ms):

| Waveform | Frames | Length | Notes |
|---|---:|---:|---|
| A2 | 8 | 94 ms | pure black and white only |
| DU | 16 | 188 ms | |
| GL16 | 23 | 271 ms | |
| GC16 | 29 | 341 ms | the flashing one |

- Colder panels are slower: DU takes about 294 ms at 15-18 °C.
- A2 and DU both start a white pixel toward black on the first frame, so the first visible change is equally fast.
  A2's win is that it ends sooner, which frees those cells for the next change.
- From gray, DU first drives toward white for 4-5 frames.
- **Overlap queues.** A refresh whose rectangle overlaps one still playing waits in the driver until that one ends
  (measured up to about 300 ms behind). A game must never queue; it must coalesce (see the scheduler above).
- **MTK pen mode** (`fbink_mtk_toggle_pen_mode`). DU updates under about 6000 px at fb rotation 1 or 3 start within
  about 1 ms.
  - Pen-mode updates must never collide with standard ones. Leave pen mode before any grayscale or standard refresh,
    and only after the last pen update has ended.
  - **Measure on the device** whether pen-mode DU or standard A2 gives the better start latency and freeing time for
    piece-sized rectangles. Make it a setting until it is measured.
- **Ghosting.** A2 accumulates ghosting. Schedule clean-ups at natural pauses: a line clear, a pause, game over, or
  every N lines as a setting. Never mid-move.
- **The e-ink driver can panic the kernel.** `hwtcon_v2` frees a marker when its last waiter leaves. A submission
  waiter woken by the driver's first signal can free it before the second signal: a use-after-free and a watchdog
  reboot.
  - **Never** call `MXCFB_WAIT_FOR_UPDATE_SUBMISSION`.
  - **Never** put two waits on one marker. Each signal wakes only one waiter, so the other sits out a 5 s timeout.
  - Do completion waits on one dedicated thread, one waiter per marker. That thread does no allocation and no
    logging, because it runs beside fork.
  - Grimoire's Rust `display_fbink.rs` and its quiet thread do this correctly: copy that pattern.
- **Framebuffer.**
  - Handle logical vs panel rotation, and the 180° flip rule (Grimoire's `g_flip` / fb `rotate`).
  - Do the first-frame readback guard as Grimoire does.
  - Copying to the framebuffer costs roughly 20-40 ns a pixel on the device, so copy only dirty rectangles.

**Input.**
- evdev client buffers hold 128 events. **The main loop must never block for ~100 ms**, or the kernel drops events
  (SYN_DROPPED). Long work must pump input, or input must be read on its own thread.
- Switch every input fd to CLOCK_MONOTONIC (`EVIOCSCLOCKID`) right after open. Use event times as the game clock's
  input times.
- Ignore EV_KEY autorepeat (value 2). Handling makes its own repeats.
- **Never open or close input nodes during play.** Each evdev `close()` costs a `synchronize_rcu` of 22-96 ms; that
  is how Grimoire's ink skipped.
  - Gate any hotplug scan to idle moments (inotify on /dev/input is fine).
  - `stat()` a node first.
  - Never reopen a node already held.
- **Controllers** arrive through KHP: kindle-hid-passthrough v3.18.0, a bumble-based Bluetooth host, shipped
  unmodified. Only `bluetooth.sh` edits its config.ini. KHP creates UHID devices with vendor and product 0, which
  bind to hid-generic.
  - Buttons are numbered from BTN_A (304-313), plus KEY_MENU on some pads.
  - The D-pad is HAT0X/HAT0Y.
  - Xbox-layout triggers are analog axes (ABS_Z/ABS_RZ, or ABS_BRAKE/ABS_GAS). They become buttons with hysteresis:
    pressed past half their travel, released at a quarter or under. Grimoire names them LT/RT, codes 0x2fe/0x2ff.
  - On some pads 312/313 are real buttons, not the triggers.
  - Switch-mode and Xbox-mode button names differ; Grimoire's `hidkeys.rs` knows both.
  - Modifier keys (Shift, Ctrl) must count as game keys here, unlike in Grimoire's shortcut decoder.
  - The paired-device folder can be shared with Grimoire's: look in `/mnt/us/muertris/bluetooth`, then
    `/mnt/us/grimoire/bluetooth`, then `/mnt/us/kindle_hid_passthrough`, so a pad paired in Grimoire works at once.
- **Controller disconnects.** A switched-off 8BitDo goes unnoticed until Bluetooth supervision times out (the pad is
  the Central). Reconnects arrive as a new device node. Release every held action when a device goes away, and
  pause the game.
- **Touch.** About 75 Hz, with palm rejection and a palm window while the pen is near. For Muertris touch is an
  optional on-screen pad. It needs true multi-touch (each finger its own slot), so a held direction and a rotation
  can be pressed together.

**Host and system.**
- Hosted by KOReader through a plugin, like Grimoire's `grimoire.koplugin` and `kindle/app/grimoire.sh --hosted
  koreader`. A standalone scriptlet start is kept too.
- While running, keep the Kindle awake with lipc `preventScreenSaver`, as Grimoire's Keep alive fix does. Poke the
  power service's idle timer on input.
- Handle sleep and wake: pause the game, show a sleep screen, and hand input to the native passcode screen when a
  passcode is set. A 4 s hold of the power button leaves.
- Restore KOReader's rotation on hand-back: the KindleScribe native-rotation fix in Grimoire's plugin.
- Never touch Amazon, firmware or OTA settings, and never deregister.
- Light and warmth come from Grimoire's `light_kindle.rs`.

**Packaging and updates.** Use the same system as Grimoire:
- KPM `.kpkg` packages and manifest;
- the launcher scriptlet with its embedded archive;
- `tools/kpm-package.py`, `kpm-feed.py` and `archive.py`;
- the update flow (`update.rs` / `update.sh`, release channels);
- the GitHub release workflow.

The app id is the final name in lower case (working: `muertris`), with data under `/mnt/us/<id>`.

## Architecture (Rust)

- **Its own repo** (this one): one crate with a lib plus bins.
  - The Kindle app: static armv7, `cargo zigbuild --release --target armv7-unknown-linux-musleabihf`, cortex-a7,
    `panic = "abort"`.
  - A headless runner for tests and screenshots (PNG).
- **Vendored kit.** Copy Grimoire's Rust modules into `src/kit/` from repo `ganten1998/grimoire-scribe`, branch
  `claude/rust-port`, at the commit the launch prompt names. `KIT-ORIGIN.md` names that commit and every change made.
  - FBInk FFI, and `display_fbink`'s quiet thread and marker rules.
  - `input_evdev`'s device handling, with the pens and Grimoire's editor logic taken out.
  - `hidkeys`, `bluetooth`, `btapi` and `json_min`: KHP control and the pairing flow.
  - `power`, `light_kindle`, `update`, and `util`/`cfmt`.
  - `canvas` and `font` (stb_truetype FFI), the pieces of `ui` that give Grimoire's look, and `i18n`.
  - A crate shared by both apps is a later step, not this session's.
- **Pure core, tested on the host.**
  - `game` (the rules) and `handling` (DAS/ARR/DCD/SDF) use integer arithmetic only, so a recorded input log replays
    identically everywhere.
  - `eink` (the scheduler and planner) is tested against a driver model with waveform lengths, overlap queueing,
    pen mode and temperature drift.
- **Display thread model.**
  - The main loop renders into the canvas and submits planned rectangles.
  - One completion thread reports refresh ends, one waiter per marker. It wakes the main loop through a pipe or
    eventfd, so a deferred change goes out the moment its region frees.
  - Nothing in the main loop waits on the panel.
- **Feel targets.**
  - From kernel event time to the refresh ioctl: under 2 ms on the device.
  - No refresh is ever queued behind a playing one.
  - A dropped input event is a test failure.
  - Log the latency histograms Grimoire-style, behind a metrics file switch.

## Game spec

- **Rules** are modern standard play:
  - wall-kick rotation, clockwise and counterclockwise, plus an optional half turn (off by default);
  - hold (once per piece), soft drop, hard drop and a ghost piece;
  - a 7-bag randomizer;
  - lock delay with move and rotate resets (capped);
  - entry delay (ARE) and line-clear delay;
  - the modes Marathon, Sprint, Ultra and Zen;
  - scoring with spins, back-to-back, combos and perfect clears;
  - records per mode.
- **Tunables**, clamped, with defaults that suit e-ink:
  - handling: DAS 50-500 ms, ARR 0-200 ms, DCD 0-200 ms, SDF 1-40x or instant;
  - rules: lock delay 100-2000 ms, ARE 0-500 ms, clear delay 0-1000 ms, start level, goals;
  - looks: skin, ghost style, grid style, previews 0-6, board scale, invert, stats column;
  - panel: A2, DU or pen-mode DU; a clean-up every N lines;
  - controls: rebindable keys and pad buttons (2 slots each), learned by pressing, as Grimoire's Buttons sheet does.
- **Look.**
  - Grimoire's aesthetic: the Jacquard 24, Jersey 10 and Terminess fonts, pixel-art ornaments, frames, and the menu
    and sheet style.
  - A Día de Muertos theme.
  - The game field in pure black and white (A2-safe). Menus may use gray (GL16).
- **Strings:** English and Spanish, fitting both orientations. No em dashes anywhere.

## Phases (each ends with tests passing and a pushed branch)

0. **Legal brief and name.** Before any code, write `docs/LEGAL.md`. It is research, not legal advice, and it
   cites sources.
   - **Risk** for a free, open-source (GPL) falling-block game distributed for jailbroken Kindles:
     - trademark: names ending in "-tris" and their history of objections;
     - trade dress and copyright of a game's look: the US case law on copied look and feel versus unprotected
       mechanics;
     - which terms and piece names are safe.
   - **Money:** what changes with a tip jar, or with paid cosmetics, for a GPL app on jailbroken devices. Note
     platform and terms-of-service points.
   - **Name:** five to eight candidate names in the Día de Muertos spirit, each with a quick risk note and whether
     the GitHub, Codeberg and KPM ids are free.
   - **Then ask the owner to choose a name, and wait for the answer.** Keep the name and the app id in one place in
     the code, so a later rename is cheap.
1. **Repo and build.**
   - Crate skeleton, and the kit vendored at the pinned Grimoire commit.
   - The armv7 build, the headless runner, and KPM packaging that builds an installable `.kpkg` (not installed).
2. **Core.** Game rules, handling and records: pure, with exhaustive unit tests for the kick tables, spin detection,
   DAS/ARR edge cases and replay determinism.
3. **Panel.**
   - The e-ink scheduler and planner, with the driver-model tests.
   - The renderer: a per-cell diff, and independent zones for hold, next and stats.
   - The display layer on the kit's FBInk path, honouring every hard rule.
4. **Input and app.**
   - Keyboard and controllers through the kit, with the pairing sheet and button learning.
   - Title menu, pause, results, settings sheets, sleep and wake, keep-awake.
5. **Ship.**
   - The KOReader plugin and launcher, the update channel, release workflow wiring, and docs.
   - A **device test plan** for the owner: latency checks, A2 vs pen-mode DU, ghosting, controller and keyboard.
   - The session installs nothing.

## Rules for the session

- No device access, ever. Never run a GUI binary.
- Commit in small commits, with the attribution lines your session's instructions give.
- Push your working branch. Never push `main`. The owner's local session reviews, merges and installs; an install
  needs a backup and the owner's go-ahead.
- Comments say why, in Grimoire's style. Every UI string in English and Spanish.
- Use workflows (ultracode) for the phases: implementers in parallel where files do not overlap, an adversarial
  review per phase, then fixes.
- The cloud machine is Linux x86_64. Set it up as Grimoire's `docs/index-hook/CLOUD.md` describes (branch
  `claude/rust-index-base`):
  - rustup 1.97.1 from static.rust-lang.org;
  - `rustup target add armv7-unknown-linux-musleabihf`;
  - zig through `pip install ziglang`;
  - `cargo install cargo-zigbuild`.
  Host-specific float results are not bugs to "fix", but the core is integer-only, so it should have none.
