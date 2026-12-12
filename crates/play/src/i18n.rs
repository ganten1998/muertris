//! This crate's strings, in English and Spanish: mode names and descriptions, setting labels, clear words,
//! grade names. The app keeps its own (`game-app`'s `text.rs`).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Lang {
    #[default]
    En = 0,
    Es = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextId(pub u16);

/// This crate's strings. Every TextId has both languages (a test checks it).
pub fn text(lang: Lang, id: TextId) -> &'static str {
    // Placeholder (lane L3): the string table. Until then every id reads as empty.
    let _ = (lang, id);
    ""
}
