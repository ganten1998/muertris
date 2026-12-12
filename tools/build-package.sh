#!/bin/sh
# Builds the package Grimoire installs: app.wasm in release (the workspace's release profile: opt-level "s", LTO,
# one codegen unit, panic abort, stripped), then `pack` writes dist/muertris/ with app.wasm, icon.ico and
# package.yaml, the manifest carrying their sizes and SHA-256.
#
# To try it on a device: Developer mode on (Settings > System), copy dist/muertris/ into the device's
# grimoire/packages/import/ (on a Kindle /mnt/us/grimoire/packages/import/), open the Package Store.
#
# Uses the toolchain rust-toolchain.toml names (1.97.1 with wasm32-unknown-unknown), through rustup, whatever
# cargo is first on PATH.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

toolchain=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
if command -v rustup >/dev/null 2>&1; then
    cargo_bin=$(rustup which --toolchain "$toolchain" cargo 2>/dev/null) || {
        echo "build-package: rustup has no toolchain $toolchain: rustup toolchain install $toolchain --target wasm32-unknown-unknown" >&2
        exit 1
    }
    PATH="$(dirname "$cargo_bin"):$PATH"
    export PATH
    if ! rustup target list --toolchain "$toolchain" --installed | grep -qx wasm32-unknown-unknown; then
        echo "build-package: adding wasm32-unknown-unknown to $toolchain" >&2
        rustup target add wasm32-unknown-unknown --toolchain "$toolchain"
    fi
fi

cargo build -p game-app --release --target wasm32-unknown-unknown
cargo run -p pack --release -- --wasm target/wasm32-unknown-unknown/release/game_app.wasm --out dist

ls -l dist/muertris/
