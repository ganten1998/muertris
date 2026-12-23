# Muertris

A falling-block puzzle game for e-ink, with a Día de Muertos look: a Grimoire app package that runs on the
Kindle Scribe, the Supernote and Grimoire's desktop builds. Nine modes (a line race, a level climb, a score
attack, a calm mode, a dig race, an expert trial, survival, practice and Escuela, a coach for the fewest keys),
finesse counted in every mode, a second control style (Arcade), records and replays, the handling settings
competitive players expect (DAS, ARR, soft drop speed, lock delay, previews, hold, ghost on or off and its style),
keyboard and controller bindings, and pure black-and-white play paced for the panel. No sound.

The design is [docs/DESIGN.md](docs/DESIGN.md); the original plan is [docs/BRIEF.md](docs/BRIEF.md).

## Build

Rust 1.97.1 with the `wasm32-unknown-unknown` target, through rustup (`rust-toolchain.toml` names it):

```sh
rustup toolchain install 1.97.1 --target wasm32-unknown-unknown
make test     # native tests of every crate
make pack     # app.wasm in release, then dist/muertris/ (app.wasm, icon.ico, package.yaml)
make check    # every gate: fmt, clippy, tests, the wasm size, host-sim scripts, pack
```

`tools/host-sim` runs `app.wasm` outside Grimoire with the same interpreter and budgets, from scripts in
`tools/host-sim/scripts/` (`make sim` runs each one, and the menus, looks and race scripts again at each body
size). The play scripts (race, climb, dig, trial) are a plain player's inputs: `make scripts` writes them again
after a change to the rules.

## Install

With Grimoire's Developer mode on (Settings > System), copy `dist/muertris/` into the device's
`grimoire/packages/import/` folder (on a Kindle `/mnt/us/grimoire/packages/import/`), then open the Package
Store and install it from the import list. On a Kindle, turn on Settings > Shortcuts so Grimoire reads a
keyboard or a controller. [docs/DEVICE-TEST.md](docs/DEVICE-TEST.md) is the checklist for a build on a device.

License: GPL-3.0-or-later (see LICENSE).
