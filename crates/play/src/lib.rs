//! Sessions, modes, scoring, records, replays, the settings model and the save file (DESIGN.md 7).
//!
//! It joins the rules (`game-core`) and handling (`game-handling`), and knows nothing of Grimoire: time is passed
//! in, input arrives as `press(t, action)`, and a screen reads a `View`.
//!
//! Skeleton: every public type and signature of DESIGN.md 7.1 is here. Placeholders say so; lane L3 fills them.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use game_core;
pub use game_handling;

pub mod clock;
mod codec;
pub mod i18n;
pub mod modes;
pub mod records;
pub mod replay;
pub mod save;
pub mod score;
pub mod session;
pub mod settings;
pub mod stats;
