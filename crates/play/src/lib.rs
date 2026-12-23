//! Sessions, modes, scoring, records, replays, the settings model and the save file (DESIGN.md 7).
//!
//! It joins the rules (`game-core`) and handling (`game-handling`), and knows nothing of Grimoire: time is passed
//! in, input arrives as `press(t, action)`, and a screen reads a `View`.
//!
//! Beyond DESIGN.md 7.1's signatures the crate adds a few helpers the app may use (each documented where it is);
//! `docs/contract-notes-L3.md` lists them.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use game_core;
pub use game_handling;

pub mod clock;
mod codec;
pub mod finesse;
pub mod i18n;
pub mod modes;
pub mod records;
pub mod replay;
mod run;
pub mod save;
pub mod score;
pub mod session;
pub mod settings;
pub mod stats;
pub mod taps;
pub mod versus;
pub mod wire;
