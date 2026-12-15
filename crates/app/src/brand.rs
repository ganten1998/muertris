//! The game's name and identity, in one place, so a rename is one file (DESIGN.md 8.1; LEGAL.md on the name).
//! Nothing else in the code names the game. `tools/pack` checks `crates/app/package.yaml` against these.

pub const NAME: &str = "Muertris";
/// The package id: lowercase letters, digits, dots and hyphens (APPS.md, "A manifest").
pub const ID: &str = "muertris";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "ganten1998";
pub const REPOSITORY: &str = "https://github.com/ganten1998/muertris";

/// The Title's wordmark: rows of block characters the cell banner draws as pixel cells (`render::banner`, which
/// lists the characters it knows: halves, quarters and three shades). A new take drops in here as data, its rows
/// as written (a shorter row is padded with paper). Until the owner chooses one of the logo takes, a plain banner
/// of the name in two-cell strokes.
pub const LOGO: &[&str] = &[
    "██▄ ▄██ ██  ██ ██▀▀▀ ██▀▀█▄ ▀▀██▀▀ ██▀▀█▄ ▀██▀ ▄█▀▀▀▀",
    "██ ▀ ██ ██  ██ ██▀▀  ██▀██    ██   ██▀██   ██   ▀▀▀█▄",
    "██   ██ ▀█▄▄█▀ ██▄▄▄ ██  ██   ██   ██  ██ ▄██▄ ▄▄▄▄█▀",
];
