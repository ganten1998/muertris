//! The game's name and identity, in one place, so a rename is one file (DESIGN.md 8.1; LEGAL.md on the name).
//! Nothing else in the code names the game. `tools/pack` checks `crates/app/package.yaml` against these.

pub const NAME: &str = "Muertris";
/// The package id: lowercase letters, digits, dots and hyphens (APPS.md, "A manifest").
pub const ID: &str = "muertris";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTHOR: &str = "ganten1998";
pub const REPOSITORY: &str = "https://github.com/ganten1998/muertris";
