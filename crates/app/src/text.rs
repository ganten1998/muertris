//! The app's own strings, in English and Spanish (`game-play` keeps the mode, setting and grade words).
//! No em dashes in any of them (a test checks).

use game_play::i18n::{text as play_text, Lang, TextId};

/// A string of the app's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Str {
    // The Title.
    Continue,
    Play,
    Records,
    Settings,
    Help,
    Leave,
    About,
    Back,
    // Modes.
    Modes,
    Start,
    StandardRules,
    ArcadeRules,
    CustomRules,
    Best,
    NoRecord,
    // Play.
    Hold,
    Next,
    StatTime,
    StatLeft,
    StatLines,
    StatLevel,
    StatScore,
    StatPps,
    StatKpp,
    StatApm,
    StatRubble,
    StatGrade,
    StatPoints,
    StatFalls,
    StatDrill,
    StatFewest,
    StatFinesse,
    StatFaults,
    Of,
    Single,
    Double,
    Triple,
    Quad,
    Twist,
    MiniTwist,
    Streak,
    Combo,
    CleanBoard,
    EndGoal,
    EndTime,
    EndOver,
    ReplayHeader,
    // Pause.
    Paused,
    Resume,
    Restart,
    QuitToMenu,
    PauseKeys,
    // Results.
    Again,
    WatchReplay,
    Menu,
    NewBest,
    Rank,
    EndedGoal,
    EndedTime,
    EndedOver,
    EndedQuit,
    Pieces,
    Twists,
    Quads,
    MaxCombo,
    MaxStreak,
    CleanBoards,
    Attack,
    Grade,
    CatrinaTitle,
    // The coach.
    CoachKeys,
    CoachRight,
    CoachWrongSpot,
    CoachKeysWord,
    CoachFewestWord,
    CoachInOrder,
    CoachWeak,
    CoachReview,
    CoachHelp,
    CoachHelpArcade,
    CoachDrills,
    CoachWithFewest,
    CoachMostMissed,
    // Records.
    Standard,
    Arcade,
    Custom,
    EmptyBoard,
    // Settings.
    Handling,
    Rules,
    Looks,
    Screen,
    Controls,
    General,
    ResetPage,
    ResetDefaults,
    SetByMode,
    /// What the Arcade style does where it decides a setting.
    ArcadeLeftTurn,
    ArcadeKicks,
    On,
    Off,
    // The number pad.
    Delete,
    Ok,
    RangeFrom,
    RangeTo,
    OutOfRange,
    KeypadKeys,
    // Frames, and the tap meter.
    Frame,
    Frames,
    TapMeter,
    MeterHelp,
    MeterNone,
    MeterTaps,
    MeterNoPlay,
    MeterPlay,
    MeterTapsNoun,
    MeterSlips,
    MeterSlipLongest,
    MeterUnder,
    MeterReach,
    MeterStepped,
    MeterSteppedWhy,
    MeterPlayOn,
    MeterSet,
    MeterClear,
    // Controls and capture.
    Key1,
    Key2,
    Pad1,
    Pad2,
    PressFor,
    Clear,
    Cancel,
    MovedFrom,
    CaptureHelp,
    // Help.
    HelpLeave,
    HelpKeys,
    HelpPad,
    HelpKindle,
    HelpBluetooth,
    HelpModifiers,
    HelpSound,
    // About.
    Version,
    Author,
    License,
    Repository,
    Grimoire,
    KitLevel,
    AboutText,
    // Toasts.
    CannotResume,
    CannotReplay,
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
        Str::Modes => ("Choose a mode", "Elige un modo"),
        Str::Start => ("Start", "Empezar"),
        Str::StandardRules => ("Standard rules", "Reglas estándar"),
        Str::ArcadeRules => {
            ("Arcade rules: records go to the Arcade board", "Reglas Arcade: los récords van a la tabla Arcade")
        }
        Str::CustomRules => {
            ("Custom rules: records go to the custom board", "Reglas propias: los récords van a la tabla propia")
        }
        Str::Best => ("Best", "Mejor"),
        Str::NoRecord => ("No record yet", "Aún sin récord"),
        Str::Hold => ("HOLD", "RESERVA"),
        Str::Next => ("NEXT", "SIGUE"),
        Str::StatTime => ("TIME", "TIEMPO"),
        Str::StatLeft => ("LEFT", "QUEDA"),
        Str::StatLines => ("LINES", "LÍNEAS"),
        Str::StatLevel => ("LEVEL", "NIVEL"),
        Str::StatScore => ("SCORE", "PUNTOS"),
        Str::StatPps => ("PIECES/S", "PIEZAS/S"),
        Str::StatKpp => ("KEYS/PIECE", "TECLAS/PIEZA"),
        Str::StatApm => ("ATTACK/MIN", "ATAQUE/MIN"),
        Str::StatRubble => ("RUBBLE", "ESCOMBRO"),
        Str::StatGrade => ("GRADE", "GRADO"),
        Str::StatPoints => ("POINTS", "PUNTOS"),
        Str::StatFalls => ("FALLS", "CAÍDAS"),
        Str::StatDrill => ("DRILL", "EJERCICIO"),
        Str::StatFewest => ("FEWEST", "JUSTAS"),
        Str::StatFinesse => ("FINESSE", "FINESSE"),
        Str::StatFaults => ("FAULTS", "FALLOS"),
        // (finesse of the pieces judged: "97% of 180")
        Str::Of => ("of", "de"),
        Str::Single => ("Single", "Simple"),
        Str::Double => ("Double", "Doble"),
        Str::Triple => ("Triple", "Triple"),
        Str::Quad => ("Quad", "Cuádruple"),
        Str::Twist => ("Twist", "Giro"),
        Str::MiniTwist => ("Mini twist", "Minigiro"),
        Str::Streak => ("Streak x", "Racha x"),
        Str::Combo => ("Combo ", "Combo "),
        Str::CleanBoard => ("Clean board", "Tablero limpio"),
        Str::EndGoal => ("¡Meta!", "¡Meta!"),
        Str::EndTime => ("¡Tiempo!", "¡Tiempo!"),
        Str::EndOver => ("Fin", "Fin"),
        Str::ReplayHeader => ("Replay", "Repetición"),
        Str::Paused => ("Paused", "En pausa"),
        Str::Resume => ("Resume", "Seguir"),
        Str::Restart => ("Restart", "Reiniciar"),
        Str::QuitToMenu => ("Quit to menu", "Salir al menú"),
        Str::PauseKeys => {
            ("Pause again to resume. Arrows and Enter choose.", "Pausa otra vez para seguir. Flechas y Enter eligen.")
        }
        Str::Again => ("Again", "Otra vez"),
        Str::WatchReplay => ("Watch replay", "Ver repetición"),
        Str::Menu => ("Menu", "Menú"),
        Str::NewBest => ("New best!", "¡Nuevo récord!"),
        Str::Rank => ("Place on this board: ", "Puesto en esta tabla: "),
        Str::EndedGoal => ("Goal reached", "Meta alcanzada"),
        Str::EndedTime => ("Time is up", "Se acabó el tiempo"),
        Str::EndedOver => ("The stack reached the top", "La pila llegó arriba"),
        Str::EndedQuit => ("Left early", "Abandonada"),
        Str::Pieces => ("Pieces", "Piezas"),
        Str::Twists => ("Twists", "Giros"),
        Str::Quads => ("Quads", "Cuádruples"),
        Str::MaxCombo => ("Longest combo", "Combo más largo"),
        Str::MaxStreak => ("Longest streak", "Racha más larga"),
        Str::CleanBoards => ("Clean boards", "Tableros limpios"),
        Str::Attack => ("Attack", "Ataque"),
        Str::Grade => ("Grade", "Grado"),
        Str::CatrinaTitle => ("The Catrina title", "El título de Catrina"),
        Str::Standard => ("Standard", "Estándar"),
        Str::Arcade => ("Arcade", "Arcade"),
        Str::Custom => ("Custom", "Propia"),
        Str::EmptyBoard => ("No records on this board yet.", "Aún no hay récords en esta tabla."),
        Str::Handling => ("Handling", "Manejo"),
        Str::Rules => ("Rules", "Reglas"),
        Str::Looks => ("Looks", "Aspecto"),
        Str::Screen => ("Screen", "Pantalla"),
        Str::Controls => ("Controls", "Teclas y mandos"),
        Str::General => ("General", "General"),
        Str::ResetPage => ("Reset this page", "Restablecer esta página"),
        Str::ResetDefaults => ("Reset to defaults", "Restablecer todo"),
        Str::SetByMode => ("set by this mode", "lo fija este modo"),
        Str::ArcadeLeftTurn => ("a left turn", "una rotación a la izquierda"),
        Str::ArcadeKicks => ("a column right, or else left", "una columna a la derecha o, si no cabe, a la izquierda"),
        Str::CoachKeys => ("KEYS", "TECLAS"),
        Str::CoachRight => ("Fewest keys", "Teclas justas"),
        Str::CoachWrongSpot => ("Wrong spot", "Lugar equivocado"),
        Str::CoachKeysWord => ("keys", "teclas"),
        Str::CoachFewestWord => ("fewest", "justas"),
        Str::CoachInOrder => ("Every spot in order, from drill", "Cada lugar en orden, desde el ejercicio"),
        Str::CoachWeak => ("Your most missed spots first:", "Primero tus lugares más fallados:"),
        Str::CoachReview => (
            "Nothing missed lately: a review, four spots of every piece.",
            "Nada fallado últimamente: un repaso, cuatro lugares de cada pieza.",
        ),
        Str::CoachHelp => (
            "Each drill shows where the piece goes and the fewest keys that put it there, as you bound them. A bar \
             beside a key (|Left, Right|) means hold it to that wall; a turn in brackets may be held as the piece \
             enters. A held key counts once, every tap and turn once, the drop too. Two keys at once count as two: \
             faster, not fewer, and safe only in open air, since near a wall or the stack a turn may kick or a shift \
             stop by which comes first, and a Bluetooth keyboard may send both at one moment.",
            "Cada ejercicio muestra dónde va la pieza y las teclas justas que la ponen ahí, como las asignaste. Una \
             barra junto a una tecla (|Left, Right|) es mantenerla hasta esa pared; un giro entre corchetes puede \
             mantenerse mientras la pieza entra. Una tecla mantenida cuenta una vez, cada toque y giro una vez, la \
             caída también. Dos teclas a la vez cuentan como dos: más rápido, no menos, y seguro solo en el aire, \
             porque junto a una pared o la pila un giro puede rebotar o un desplazamiento pararse según cuál llegue \
             primero, y un teclado Bluetooth puede mandar las dos en el mismo instante.",
        ),
        Str::CoachHelpArcade => (
            "Each drill shows where the piece goes and the fewest keys that put it there, as you bound them. A bar \
             beside a key (|Left, Right|) means hold it to that wall; a turn in brackets may be held as the piece \
             enters. A held key counts once, every tap and turn once. Hard drop takes the piece down and soft drop \
             locks it; one of them alone is right too: soft drop held, or hard drop and the wait on the floor.",
            "Cada ejercicio muestra dónde va la pieza y las teclas justas que la ponen ahí, como las asignaste. Una \
             barra junto a una tecla (|Left, Right|) es mantenerla hasta esa pared; un giro entre corchetes puede \
             mantenerse mientras la pieza entra. Una tecla mantenida cuenta una vez, cada toque y giro una vez. La \
             caída fuerte baja la pieza y la caída suave la fija; una de las dos sola también vale: la caída suave \
             mantenida, o la caída fuerte y la espera en el suelo.",
        ),
        Str::CoachDrills => ("drills", "ejercicios"),
        Str::CoachWithFewest => ("with the fewest keys", "con las teclas justas"),
        Str::CoachMostMissed => ("Most missed:", "Los más fallados:"),
        Str::On => ("On", "Sí"),
        Str::Off => ("Off", "No"),
        Str::Delete => ("Delete", "Borrar"),
        Str::Ok => ("OK", "Aceptar"),
        Str::RangeFrom => ("From", "De"),
        Str::RangeTo => ("to", "a"),
        Str::OutOfRange => ("Out of range:", "Fuera de rango:"),
        Str::KeypadKeys => (
            "Type the digits or press them here. Backspace deletes, Enter sets the value, Esc cancels. With a \
             controller the D-pad moves, A presses, X deletes, B cancels and Start sets.",
            "Escribe las cifras o púlsalas aquí. Retroceso borra, Enter fija el valor, Esc cancela. Con un mando, \
             la cruceta mueve, A pulsa, X borra, B cancela y Start fija.",
        ),
        Str::Frame => ("frame", "fotograma"),
        Str::Frames => ("frames", "fotogramas"),
        Str::TapMeter => ("Tap meter", "Medidor de toques"),
        Str::MeterHelp => (
            "A tap shorter than DAS never slides. Your taps in play, from your newest saved runs (each mode's last run \
             and your records): a slide let go at once and taken back counts as a tap that ran past DAS. Taps made here \
             run shorter than in play, so the DAS offered comes from play.",
            "Un toque más corto que el DAS nunca desliza. Tus toques en juego, de tus partidas guardadas más recientes \
             (la última de cada modo y tus récords): un deslizamiento soltado enseguida y deshecho cuenta como un toque que pasó \
             del DAS. Los toques hechos aquí son más cortos que en juego, así que el DAS que se ofrece sale del juego.",
        ),
        Str::MeterNone => ("Tap Left or Right here to see a tap's length.", "Toca Izquierda o Derecha aquí para ver lo que dura un toque."),
        Str::MeterTaps => ("Taps here:", "Toques aquí:"),
        Str::MeterNoPlay => (
            "No runs saved yet: play one, then come back.",
            "Aún no hay partidas guardadas: juega una y vuelve.",
        ),
        Str::MeterPlay => ("In play, the longest of", "En juego, el más largo de"),
        Str::MeterTapsNoun => ("taps", "toques"),
        Str::MeterSlips => ("Slides let go at once and taken back:", "Deslizamientos soltados enseguida y deshechos:"),
        Str::MeterSlipLongest => ("the longest", "el más largo"),
        Str::MeterUnder => ("is longer than every tap.", "es más largo que cada toque."),
        Str::MeterReach => ("Taps as long as", "Toques tan largos como el"),
        Str::MeterStepped => ("Saved runs left out:", "Partidas guardadas que no cuentan:"),
        Str::MeterSteppedWhy => (
            "Their keys reached the game late and in groups, so how long each tap lasted is not known.",
            "Sus teclas llegaron al juego tarde y en grupos, así que no se sabe cuánto duró cada toque.",
        ),
        Str::MeterPlayOn => (
            "Play another run, then come back. If it says so again, this keyboard's keys always come that way here.",
            "Juega otra partida y vuelve. Si lo repite, las teclas de este teclado siempre llegan así aquí.",
        ),
        Str::MeterSet => ("Set DAS to", "Poner el DAS en"),
        Str::MeterClear => ("Clear the taps", "Borrar los toques"),
        Str::Key1 => ("Key 1", "Tecla 1"),
        Str::Key2 => ("Key 2", "Tecla 2"),
        Str::Pad1 => ("Pad 1", "Mando 1"),
        Str::Pad2 => ("Pad 2", "Mando 2"),
        Str::PressFor => ("Press a key or button for", "Pulsa una tecla o un botón para"),
        Str::Clear => ("Clear", "Quitar"),
        Str::Cancel => ("Cancel", "Cancelar"),
        Str::MovedFrom => ("moved here from", "se movió aquí desde"),
        Str::CaptureHelp => (
            "The key this slot has clears it. Six seconds without a key, or Cancel, change nothing.",
            "La tecla que ya tiene la quita. Seis segundos sin tecla, o Cancelar, no cambian nada.",
        ),
        Str::HelpLeave => (
            "Esc goes back, and pauses a run. The two-finger swipe leaves the game. A run you leave is kept and offered back next time.",
            "Esc vuelve atrás y pausa la partida. El gesto de dos dedos sale del juego. La partida que dejas se guarda y se ofrece la próxima vez.",
        ),
        Str::HelpKeys => (
            "Keys: Left and Right move, Down drops softly, Space drops hard, Up or X rotates right, Z left, A half \
             round (left in Arcade), C holds, F1 or P pauses, hold R to restart. In menus the arrows move, Enter or \
             Space chooses and Backspace goes back. Every key can be changed in Settings > Controls.",
            "Teclas: Izquierda y Derecha mueven, Abajo baja, Espacio de golpe, Arriba o X giran a la derecha, Z a la \
             izquierda, A media vuelta (izquierda en Arcade), C reserva, F1 o P pausan, R mantenida reinicia. En \
             menús, flechas y Enter o Espacio; Retroceso vuelve. Se cambian en Ajustes > Teclas y mandos.",
        ),
        Str::HelpPad => (
            "Controllers: the D-pad moves and drops, the face buttons rotate, the shoulder buttons hold, Start \
             pauses, hold Select to restart. Buttons are numbered by each controller, so learn yours in Settings > \
             Controls.",
            "Mandos: la cruceta mueve y baja, los botones frontales giran, los gatillos reservan, Start pausa, \
             mantén Select para reiniciar. Cada mando numera sus botones: enséñale los tuyos en Ajustes > Teclas \
             y mandos.",
        ),
        Str::HelpKindle => (
            "On a Kindle, turn on Settings > Shortcuts so Grimoire reads your keyboard or controller.",
            "En un Kindle, activa Ajustes > Atajos para que Grimoire lea tu teclado o tu mando.",
        ),
        Str::HelpBluetooth => (
            "Some Bluetooth keyboards and controllers pair only with Grimoire 2.4 or later.",
            "Algunos teclados y mandos Bluetooth solo se emparejan con Grimoire 2.4 o posterior.",
        ),
        Str::HelpModifiers => (
            "Shift and Ctrl alone do not reach apps yet, so use C and Z: C holds, Z rotates left.",
            "Mayúsculas y Ctrl solas aún no llegan a las apps, así que usa C y Z: C reserva, Z gira a la izquierda.",
        ),
        Str::HelpSound => (
            "No sound: the devices have no speaker for apps.",
            "Sin sonido: los aparatos no tienen altavoz para las apps.",
        ),
        Str::Version => ("Version", "Versión"),
        Str::Author => ("By", "Por"),
        Str::License => ("License", "Licencia"),
        Str::Repository => ("Source", "Código"),
        Str::Grimoire => ("Grimoire", "Grimoire"),
        Str::KitLevel => ("Kit level", "Nivel del kit"),
        Str::AboutText => (
            "A falling-block puzzle game for e-ink, with a Día de Muertos look.",
            "Un juego de piezas que caen, para tinta electrónica, con aire de Día de Muertos.",
        ),
        Str::CannotResume => ("That run could not be resumed.", "No se pudo seguir esa partida."),
        Str::CannotReplay => ("This replay cannot be played.", "Esta repetición no se puede ver."),
    };
    match lang {
        Lang::En => en,
        Lang::Es => es,
    }
}

/// A string of `game-play`'s, or `fallback` while its table has none for the id.
pub fn play_or(lang: Lang, id: TextId, fallback: &str) -> &str {
    let s = play_text(lang, id);
    if s.is_empty() {
        fallback
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every variant, so the test below sees each one.
    const ALL: &[Str] = &[
        Str::Continue,
        Str::Play,
        Str::Records,
        Str::Settings,
        Str::Help,
        Str::Leave,
        Str::About,
        Str::Back,
        Str::Modes,
        Str::Start,
        Str::StandardRules,
        Str::ArcadeRules,
        Str::CustomRules,
        Str::Best,
        Str::NoRecord,
        Str::Hold,
        Str::Next,
        Str::StatTime,
        Str::StatLeft,
        Str::StatLines,
        Str::StatLevel,
        Str::StatScore,
        Str::StatPps,
        Str::StatKpp,
        Str::StatApm,
        Str::StatRubble,
        Str::StatGrade,
        Str::StatPoints,
        Str::StatFalls,
        Str::StatDrill,
        Str::StatFewest,
        Str::StatFinesse,
        Str::StatFaults,
        Str::Of,
        Str::Single,
        Str::Double,
        Str::Triple,
        Str::Quad,
        Str::Twist,
        Str::MiniTwist,
        Str::Streak,
        Str::Combo,
        Str::CleanBoard,
        Str::EndGoal,
        Str::EndTime,
        Str::EndOver,
        Str::ReplayHeader,
        Str::Paused,
        Str::Resume,
        Str::Restart,
        Str::QuitToMenu,
        Str::PauseKeys,
        Str::Again,
        Str::WatchReplay,
        Str::Menu,
        Str::NewBest,
        Str::Rank,
        Str::EndedGoal,
        Str::EndedTime,
        Str::EndedOver,
        Str::EndedQuit,
        Str::Pieces,
        Str::Twists,
        Str::Quads,
        Str::MaxCombo,
        Str::MaxStreak,
        Str::CleanBoards,
        Str::Attack,
        Str::Grade,
        Str::CatrinaTitle,
        Str::CoachKeys,
        Str::CoachRight,
        Str::CoachWrongSpot,
        Str::CoachKeysWord,
        Str::CoachFewestWord,
        Str::CoachInOrder,
        Str::CoachWeak,
        Str::CoachReview,
        Str::CoachHelp,
        Str::CoachHelpArcade,
        Str::CoachDrills,
        Str::CoachWithFewest,
        Str::CoachMostMissed,
        Str::Standard,
        Str::Arcade,
        Str::Custom,
        Str::EmptyBoard,
        Str::Handling,
        Str::Rules,
        Str::Looks,
        Str::Screen,
        Str::Controls,
        Str::General,
        Str::ResetPage,
        Str::ResetDefaults,
        Str::SetByMode,
        Str::ArcadeLeftTurn,
        Str::ArcadeKicks,
        Str::On,
        Str::Off,
        Str::Delete,
        Str::Ok,
        Str::RangeFrom,
        Str::RangeTo,
        Str::OutOfRange,
        Str::KeypadKeys,
        Str::Frame,
        Str::Frames,
        Str::TapMeter,
        Str::MeterHelp,
        Str::MeterNone,
        Str::MeterTaps,
        Str::MeterNoPlay,
        Str::MeterPlay,
        Str::MeterTapsNoun,
        Str::MeterSlips,
        Str::MeterSlipLongest,
        Str::MeterUnder,
        Str::MeterReach,
        Str::MeterStepped,
        Str::MeterSteppedWhy,
        Str::MeterPlayOn,
        Str::MeterSet,
        Str::MeterClear,
        Str::Key1,
        Str::Key2,
        Str::Pad1,
        Str::Pad2,
        Str::PressFor,
        Str::Clear,
        Str::Cancel,
        Str::MovedFrom,
        Str::CaptureHelp,
        Str::HelpLeave,
        Str::HelpKeys,
        Str::HelpPad,
        Str::HelpKindle,
        Str::HelpBluetooth,
        Str::HelpModifiers,
        Str::HelpSound,
        Str::Version,
        Str::Author,
        Str::License,
        Str::Repository,
        Str::Grimoire,
        Str::KitLevel,
        Str::AboutText,
        Str::CannotResume,
        Str::CannotReplay,
    ];

    #[test]
    fn every_string_has_both_languages_and_no_em_dash() {
        for &s in ALL {
            for lang in [Lang::En, Lang::Es] {
                let t = text(lang, s);
                assert!(!t.trim().is_empty(), "{s:?} {lang:?}");
                assert!(!t.contains('\u{2014}'), "{s:?} {lang:?} has an em dash");
                assert!(t.len() <= 1_024, "{s:?} is longer than one text may be");
            }
        }
    }

    #[test]
    fn the_help_says_what_the_design_asks() {
        let all: String = ALL.iter().map(|&s| text(Lang::En, s)).collect::<Vec<_>>().join(" ");
        assert!(all.contains("Settings > Shortcuts"));
        assert!(all.contains("Shift and Ctrl alone do not reach apps yet"));
        assert!(all.contains("Esc"));
        assert!(all.contains("No sound"));
        assert!(all.contains("Grimoire 2.4"));
    }
}
