//! The app's own strings, in English and Spanish (`game-play` keeps the mode, setting and clear words).
//! No em dashes in any of them.

use game_play::i18n::Lang;

/// A string of the app's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Str {
    Continue,
    Play,
    Records,
    Settings,
    Help,
    Leave,
    About,
    Back,
    /// Placeholder (lane L4): what a screen that is not built yet says.
    NotYet,
}

pub fn text(lang: Lang, s: Str) -> &'static str {
    let (en, es) = match s {
        Str::Continue => ("Continue", "Continuar"),
        Str::Play => ("Play", "Jugar"),
        Str::Records => ("Records", "Récords"),
        Str::Settings => ("Settings", "Ajustes"),
        Str::Help => ("Help", "Ayuda"),
        Str::Leave => ("Leave", "Salir"),
        Str::About => ("About", "Acerca de"),
        Str::Back => ("Back", "Volver"),
        Str::NotYet => ("This screen is not built yet.", "Esta pantalla aún no está hecha."),
    };
    match lang {
        Lang::En => en,
        Lang::Es => es,
    }
}
