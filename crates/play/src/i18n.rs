//! This crate's strings, in English and Spanish: mode names and descriptions, setting labels and help, choices,
//! action names, clear words, statistic names, grade names. The app keeps its own (`game-app`'s `text.rs`).
//!
//! Each string is one line of the `strings!` table below, both languages side by side, so a string cannot have one
//! language without the other; a test also checks that none is empty and none holds an em dash.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use game_core::Spin;

use crate::session::{ClearNotice, Grade};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Lang {
    #[default]
    En = 0,
    Es = 1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextId(pub u16);

/// Declares the ids (as `TextId::NAME`) and the table together, numbered in the order written. The numbers are
/// not stored anywhere, so the table may be reordered freely.
macro_rules! strings {
    ($($name:ident: $en:expr, $es:expr;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(u16)]
        enum Index { $($name,)* Count }

        impl TextId {
            $(pub const $name: TextId = TextId(Index::$name as u16);)*
            /// How many strings there are: every id below this has both languages.
            pub const COUNT: u16 = Index::Count as u16;
        }

        static TABLE: [(&str, &str); Index::Count as usize] = [$(($en, $es),)*];
    };
}

strings! {
    // The modes: names are Spanish in both languages (DESIGN.md 7.4).
    VIGILIA: "Vigilia", "Vigilia";
    CARRERA: "Carrera", "Carrera";
    VELA: "Vela", "Vela";
    OFRENDA: "Ofrenda", "Ofrenda";
    CRIPTA: "Cripta", "Cripta";
    CATRINA: "Catrina", "Catrina";
    TIERRA: "Tierra", "Tierra";
    TALLER: "Taller", "Taller";

    VIGILIA_SHORT: "Level climb", "Escalada de niveles";
    CARRERA_SHORT: "Line race", "Carrera de líneas";
    VELA_SHORT: "Score attack", "Ataque de puntos";
    OFRENDA_SHORT: "Calm", "Calma";
    CRIPTA_SHORT: "Dig race", "Carrera de excavación";
    CATRINA_SHORT: "Expert trial", "Prueba experta";
    TIERRA_SHORT: "Survival", "Supervivencia";
    TALLER_SHORT: "Practice", "Práctica";

    VIGILIA_DESC: "Level climb: 15 levels of 10 lines; pieces fall faster each level.",
        "Escalada de niveles: 15 niveles de 10 líneas; las piezas caen más rápido en cada nivel.";
    CARRERA_DESC: "Line race: clear 40 lines (or 20, or 100) as fast as you can.",
        "Carrera de líneas: completa 40 líneas (o 20, o 100) lo más rápido que puedas.";
    VELA_DESC: "Score attack: score all you can before the candle burns down.",
        "Ataque de puntos: suma todo lo que puedas antes de que se consuma la vela.";
    OFRENDA_DESC: "Calm: endless play with no hurry. A full board is cleared and play goes on.",
        "Calma: juego sin fin y sin prisa. Un tablero lleno se vacía y el juego sigue.";
    CRIPTA_DESC: "Dig race: clear the rows of rubble as fast as you can.",
        "Carrera de excavación: limpia las filas de escombros lo más rápido que puedas.";
    CATRINA_DESC: "Expert trial: 200 lines; gravity climbs to instant by line 100, then the delays shrink. \
        Earn a grade from 1 to 18, and the Catrina title.",
        "Prueba experta: 200 líneas; la gravedad sube hasta ser instantánea en la línea 100 y luego los tiempos \
        se acortan. Gana un grado del 1 al 18, y el título de Catrina.";
    TIERRA_DESC: "Survival: rubble rises from below, faster and faster. Last as long as you can.",
        "Supervivencia: los escombros suben desde abajo, cada vez más rápido. Aguanta todo lo que puedas.";
    TALLER_DESC: "Practice: every setting applies. Choose the gravity and the rubble, undo a piece. No records.",
        "Práctica: se aplican todos los ajustes. Elige la gravedad y los escombros, deshaz una pieza. Sin récords.";

    // Variants.
    V_150_LINES: "150 lines", "150 líneas";
    V_ENDLESS: "Endless", "Sin fin";
    V_20_LINES: "20 lines", "20 líneas";
    V_40_LINES: "40 lines", "40 líneas";
    V_100_LINES: "100 lines", "100 líneas";
    V_2_MINUTES: "2 minutes", "2 minutos";
    V_3_MINUTES: "3 minutes", "3 minutos";
    V_CALM: "Calm", "Calma";
    V_10_ROWS: "10 rows", "10 filas";
    V_18_ROWS: "18 rows", "18 filas";
    V_100_ROWS: "100 rows", "100 filas";
    V_200_LINES: "200 lines", "200 líneas";
    V_GENTLE_PACE: "Calm", "Tranquilo";
    V_STANDARD_PACE: "Standard", "Estándar";
    V_FIERCE_PACE: "Fierce", "Feroz";
    V_FREE: "Free play", "Juego libre";

    // Settings pages.
    PAGE_HANDLING: "Handling", "Manejo";
    PAGE_RULES: "Rules", "Reglas";
    PAGE_LOOKS: "Looks", "Aspecto";
    PAGE_SCREEN: "Screen", "Pantalla";
    PAGE_GENERAL: "General", "General";

    // Setting labels and their help lines (DESIGN.md 7.10).
    S_DAS: "DAS", "DAS";
    H_DAS: "How long a direction is held before the piece slides on its own.",
        "Cuánto se mantiene una dirección antes de que la pieza se deslice sola.";
    S_ARR: "ARR", "ARR";
    H_ARR: "Time between slides while a direction is held. Instant sends the piece to the wall.",
        "Tiempo entre deslizamientos al mantener una dirección. Instantáneo lleva la pieza a la pared.";
    S_SDF: "Soft drop factor", "Factor de caída suave";
    H_SDF: "How many times faster than gravity a soft drop falls. Instant goes to the floor without locking.",
        "Cuántas veces más rápido que la gravedad baja la caída suave. Instantáneo llega al suelo sin fijar.";
    S_DCD: "DCD", "DCD";
    H_DCD: "After a rotation, a hold or a new piece, sliding waits this long.",
        "Tras una rotación, un guardado o una pieza nueva, el deslizamiento espera este tiempo.";
    S_LOCK_DELAY: "Lock delay", "Retardo de fijación";
    H_LOCK_DELAY: "How long a piece rests on the stack before it locks.",
        "Cuánto descansa una pieza sobre la pila antes de fijarse.";
    S_MOVE_RESETS: "Move resets", "Reinicios por movimiento";
    H_MOVE_RESETS: "How many moves on the stack start the lock delay again.",
        "Cuántos movimientos sobre la pila reinician el retardo de fijación.";
    S_ENTRY_DELAY: "Entry delay", "Retardo de entrada";
    H_ENTRY_DELAY: "The wait before the next piece enters.", "La espera antes de que entre la siguiente pieza.";
    S_CLEAR_DELAY: "Line clear delay", "Retardo al limpiar líneas";
    H_CLEAR_DELAY: "How long full rows stay before they go.", "Cuánto tiempo quedan las filas llenas antes de irse.";
    S_HOLD: "Hold", "Guardar";
    H_HOLD: "Keep a piece aside for later, once per piece.", "Aparta una pieza para después, una vez por pieza.";
    S_PREVIEWS: "Previews", "Piezas siguientes";
    H_PREVIEWS: "How many of the next pieces are shown.", "Cuántas de las siguientes piezas se muestran.";
    S_INITIAL_ROTATION: "Initial rotation", "Rotación inicial";
    H_INITIAL_ROTATION: "A rotation held as a piece enters turns it as it enters.",
        "Una rotación mantenida mientras entra una pieza la rota al entrar.";
    S_INITIAL_HOLD: "Initial hold", "Guardado inicial";
    H_INITIAL_HOLD: "Hold held as a piece enters swaps it at once.",
        "Guardar mantenido mientras entra una pieza la cambia al instante.";
    S_HALF_TURNS: "180 rotation", "Rotación de 180";
    H_HALF_TURNS: "Allow a half turn with its own key.", "Permite media vuelta con su propia tecla.";
    S_KICKS: "Kicks", "Rebotes";
    H_KICKS: "Standard kicks let a turning piece step around walls and blocks.",
        "Los rebotes estándar dejan que una pieza que rota se aparte de paredes y bloques.";
    S_RANDOMIZER: "Randomizer", "Sorteo de piezas";
    H_RANDOMIZER: "How the order of the pieces is drawn.", "Cómo se sortea el orden de las piezas.";
    S_TWISTS: "Twists", "Giros";
    H_TWISTS: "Which pieces can score a twist.", "Qué piezas pueden puntuar un giro.";
    S_FIELD_HEIGHT: "Field height", "Altura del campo";
    H_FIELD_HEIGHT: "Rows shown above the floor.", "Filas visibles sobre el suelo.";
    S_GHOST: "Ghost piece", "Pieza sombra";
    H_GHOST: "Show where the piece will land.", "Muestra dónde caerá la pieza.";
    S_GHOST_STYLE: "Ghost style", "Estilo de sombra";
    H_GHOST_STYLE: "How the landing place is drawn.", "Cómo se dibuja el lugar de caída.";
    S_SKIN: "Block skin", "Aspecto de los bloques";
    H_SKIN: "How blocks are drawn.", "Cómo se dibujan los bloques.";
    S_GRID: "Grid", "Cuadrícula";
    H_GRID: "Marks on the empty cells of the board.", "Marcas en las celdas vacías del tablero.";
    S_BOARD_SIZE: "Board size", "Tamaño del tablero";
    H_BOARD_SIZE: "Make the board smaller on the screen.", "Reduce el tablero en la pantalla.";
    S_INVERT: "Light on dark", "Claro sobre oscuro";
    H_INVERT: "White pieces on a black screen while playing.", "Piezas blancas sobre pantalla negra al jugar.";
    S_SHOW_TIME: "Show time", "Mostrar tiempo";
    H_SHOW_TIME: "The clock beside the board.", "El reloj junto al tablero.";
    S_SHOW_LINES: "Show lines", "Mostrar líneas";
    H_SHOW_LINES: "Lines cleared, and the goal.", "Líneas completadas y la meta.";
    S_SHOW_PPS: "Show pieces per second", "Mostrar piezas por segundo";
    H_SHOW_PPS: "Your speed in pieces per second.", "Tu velocidad en piezas por segundo.";
    S_SHOW_KPP: "Show keys per piece", "Mostrar teclas por pieza";
    H_SHOW_KPP: "Key presses for each piece placed.", "Pulsaciones por cada pieza colocada.";
    S_SHOW_ATTACK: "Show attack", "Mostrar ataque";
    H_SHOW_ATTACK: "The rubble your clears would send, per minute.",
        "Los escombros que enviarían tus líneas, por minuto.";
    S_SHOW_LEVEL_SCORE: "Show level and score", "Mostrar nivel y puntos";
    H_SHOW_LEVEL_SCORE: "Level and score, in the modes that have them.", "Nivel y puntos, en los modos que los tienen.";
    S_SHOW_NOTICE: "Show clear words", "Mostrar palabras de jugada";
    H_SHOW_NOTICE: "Words for quads, twists, streaks, combos and clean boards.",
        "Palabras para cuádruples, giros, rachas, combos y tableros limpios.";
    S_PACE: "Screen pace", "Ritmo de pantalla";
    H_PACE: "How often a part of the screen may change. Raise it if moves arrive in bursts.",
        "Cada cuánto puede cambiar una parte de la pantalla. Súbelo si los movimientos llegan a saltos.";
    S_CLEAN_EVERY: "Clean the board", "Limpiar el tablero";
    H_CLEAN_EVERY: "A short rest during play that clears the marks fast drawing leaves on e-ink.",
        "Un breve descanso al jugar que borra las marcas que deja el dibujo rápido en la tinta electrónica.";
    S_PULSE: "Keep the board fast", "Mantener el tablero rápido";
    H_PULSE: "Avoids a flash while a piece hangs still.", "Evita un destello mientras una pieza está quieta.";
    S_LANGUAGE: "Language", "Idioma";
    H_LANGUAGE: "The language of the game.", "El idioma del juego.";
    S_COUNTDOWN: "Countdown", "Cuenta atrás";
    H_COUNTDOWN: "One second to get ready before the first piece.",
        "Un segundo para prepararse antes de la primera pieza.";
    S_RESTART_HOLD: "Restart by holding", "Reiniciar manteniendo";
    H_RESTART_HOLD: "Hold the restart key for 0.4 s. Off: restart at once.",
        "Mantén la tecla de reinicio 0,4 s. Apagado: reinicia al instante.";
    S_VIGILIA_GOAL: "Goal", "Meta";
    H_VIGILIA_GOAL: "Stop at 150 lines, or play on without end.", "Termina en 150 líneas, o sigue sin fin.";
    S_START_LEVEL: "Start level", "Nivel inicial";
    H_START_LEVEL: "Begin higher. Above 1 the run counts on the custom board.",
        "Empieza más alto. Por encima de 1 la partida cuenta en la tabla personalizada.";
    S_CURVE: "Gravity curve", "Curva de gravedad";
    H_CURVE: "How quickly the speed climbs with the levels.", "Lo rápido que sube la velocidad con los niveles.";
    S_RACE_LINES: "Lines", "Líneas";
    H_RACE_LINES: "The goal of the race.", "La meta de la carrera.";
    S_GRAVITY: "Gravity", "Gravedad";
    H_RACE_GRAVITY: "How pieces fall during the race.", "Cómo caen las piezas durante la carrera.";
    S_MINUTES: "Minutes", "Minutos";
    H_MINUTES: "How long the candle burns.", "Cuánto dura la vela.";
    H_CALM_GRAVITY: "How pieces fall. Climb speeds up to level 10 and stays there.",
        "Cómo caen las piezas. Creciente acelera hasta el nivel 10 y se queda ahí.";
    S_ROWS: "Rows", "Filas";
    H_DIG_ROWS: "Rows of rubble to clear.", "Filas de escombros por limpiar.";
    S_RISE_PACE: "Pace", "Ritmo";
    H_RISE_PACE: "How quickly the rubble rises.", "Lo rápido que suben los escombros.";
    H_PRACTICE_GRAVITY: "None, one row a second, a level's speed, or instant.",
        "Ninguna, una fila por segundo, la velocidad de un nivel, o instantánea.";
    S_LEVEL: "Level", "Nivel";
    H_PRACTICE_LEVEL: "The speed when the gravity is Level.", "La velocidad cuando la gravedad es Nivel.";
    S_RUBBLE: "Rubble", "Escombros";
    H_PRACTICE_RUBBLE: "Rows of rubble at the start.", "Filas de escombros al empezar.";
    S_UNDO: "Undo", "Deshacer";
    H_PRACTICE_UNDO: "Take back the last piece with the undo key.", "Deshaz la última pieza con la tecla de deshacer.";

    // Choices.
    C_KICKS_STANDARD: "Standard kicks", "Rebotes estándar";
    C_KICKS_NONE: "No kicks", "Sin rebotes";
    C_BAG7: "7-bag", "Bolsa de 7";
    C_BAG14: "14-bag", "Bolsa de 14";
    C_CLASSIC: "Classic", "Clásico";
    C_T_PIECE: "T piece", "Pieza T";
    C_ALL_PIECES: "All pieces", "Todas las piezas";
    C_22_ROWS: "22 rows", "22 filas";
    C_24_ROWS: "24 rows", "24 filas";
    C_OUTLINE: "Outline", "Contorno";
    C_DOTS: "Dots", "Puntos";
    C_CORNERS: "Corners", "Esquinas";
    C_SOLID: "Solid", "Sólido";
    C_HOLLOW: "Hollow", "Hueco";
    C_DOTTED: "Dotted", "Punteado";
    C_CALAVERA: "Calavera", "Calavera";
    C_NONE: "None", "Ninguna";
    C_LINES: "Lines", "Líneas";
    C_PAUSES_ONLY: "At pauses only", "Solo en pausas";
    C_EVERY_10: "Every 10 lines", "Cada 10 líneas";
    C_EVERY_20: "Every 20 lines", "Cada 20 líneas";
    C_EVERY_40: "Every 40 lines", "Cada 40 líneas";
    C_ENGLISH: "English", "English";
    C_SPANISH: "Español", "Español";
    C_STANDARD: "Standard", "Estándar";
    C_GENTLE: "Gentle", "Suave";
    C_STEEP: "Steep", "Empinada";
    C_SLOW: "Slow", "Lenta";
    C_CLIMB: "Climb", "Creciente";
    C_INSTANT: "Instant", "Instantánea";
    C_LEVEL: "Level", "Nivel";
    ON: "On", "Sí";
    OFF: "Off", "No";
    INSTANT: "Instant", "Instantáneo";
    NO_LIMIT: "No limit", "Sin límite";

    // Units.
    U_MS: "ms", "ms";
    U_TIMES: "x", "x";
    U_ROWS: "rows", "filas";
    U_LINES: "lines", "líneas";
    U_PERCENT: "%", "%";

    // Actions (the Controls page).
    A_LEFT: "Move left", "Mover a la izquierda";
    A_RIGHT: "Move right", "Mover a la derecha";
    A_SOFT_DROP: "Soft drop", "Caída suave";
    A_HARD_DROP: "Hard drop", "Caída fuerte";
    A_ROTATE_RIGHT: "Rotate right", "Rotar a la derecha";
    A_ROTATE_LEFT: "Rotate left", "Rotar a la izquierda";
    A_ROTATE_180: "Rotate 180", "Rotar 180";
    A_HOLD: "Hold", "Guardar";
    A_PAUSE: "Pause", "Pausa";
    A_RESTART: "Restart", "Reiniciar";
    A_UNDO: "Undo (practice)", "Deshacer (práctica)";

    // Clear words (the notice beside the board).
    W_QUAD: "Quad", "Cuádruple";
    W_TWIST: "Twist", "Giro";
    W_TWIST_SINGLE: "Twist single", "Giro sencillo";
    W_TWIST_DOUBLE: "Twist double", "Giro doble";
    W_TWIST_TRIPLE: "Twist triple", "Giro triple";
    W_TWIST_QUAD: "Twist quad", "Giro cuádruple";
    W_MINI_TWIST: "Mini twist", "Mini giro";
    W_MINI_TWIST_SINGLE: "Mini twist single", "Mini giro sencillo";
    W_MINI_TWIST_DOUBLE: "Mini twist double", "Mini giro doble";
    W_MINI_TWIST_TRIPLE: "Mini twist triple", "Mini giro triple";
    W_MINI_TWIST_QUAD: "Mini twist quad", "Mini giro cuádruple";
    W_STREAK: "Streak", "Racha";
    W_COMBO: "Combo", "Combo";
    W_CLEAN_BOARD: "Clean board", "Tablero limpio";

    // Statistics.
    ST_TIME: "Time", "Tiempo";
    ST_TIME_LEFT: "Time left", "Tiempo restante";
    ST_LINES: "Lines", "Líneas";
    ST_LEVEL: "Level", "Nivel";
    ST_SCORE: "Score", "Puntos";
    ST_PIECES: "Pieces", "Piezas";
    ST_PPS: "Pieces per second", "Piezas por segundo";
    ST_KPP: "Keys per piece", "Teclas por pieza";
    ST_APM: "Attack per minute", "Ataque por minuto";
    ST_ATTACK: "Attack", "Ataque";
    ST_RUBBLE_LEFT: "Rubble left", "Escombros restantes";
    ST_FALLS: "Boards filled", "Tableros llenos";
    ST_SURVIVED: "Survived", "Sobrevivido";
    ST_SINGLES: "Singles", "Sencillos";
    ST_DOUBLES: "Doubles", "Dobles";
    ST_TRIPLES: "Triples", "Triples";
    ST_QUADS: "Quads", "Cuádruples";
    ST_TWISTS: "Twists", "Giros";
    ST_MINI_TWISTS: "Mini twists", "Mini giros";
    ST_BEST_COMBO: "Best combo", "Mejor combo";
    ST_BEST_STREAK: "Best streak", "Mejor racha";
    ST_CLEAN_BOARDS: "Clean boards", "Tableros limpios";

    // Grades of the expert trial.
    GRADE: "Grade", "Grado";
    TITLE_CATRINA: "Catrina", "Catrina";

    // How a run ended.
    END_GOAL: "Goal", "Meta";
    END_TIME_UP: "Time up", "Se acabó el tiempo";
    END_TOPPED_OUT: "Fin", "Fin";
    END_QUIT: "Left early", "Abandonada";

    // Records boards and the mode intro.
    BOARD_STANDARD: "Standard", "Estándar";
    BOARD_CUSTOM: "Custom", "Personalizada";
    RULES_STANDARD: "Standard rules", "Reglas estándar";
    RULES_CUSTOM: "Custom rules: records go to the custom board",
        "Reglas personalizadas: los récords van a la tabla personalizada";
    SET_BY_MODE: "Set by this mode", "Lo fija este modo";
    NO_RECORDS: "No records in this mode", "Este modo no guarda récords";
}

/// This crate's strings. Every TextId has both languages (a test checks it). An id from outside the table reads
/// as empty.
pub fn text(lang: Lang, id: TextId) -> &'static str {
    match TABLE.get(id.0 as usize) {
        Some((en, es)) => match lang {
            Lang::En => en,
            Lang::Es => es,
        },
        None => "",
    }
}

/// The words for a clear of `lines` with `spin`: "Quad", "Twist double", "Mini twist"; None for a clear that
/// earns no words of its own (one to three lines without a twist, or nothing at all).
pub fn clear_word(lines: u8, spin: Spin) -> Option<TextId> {
    const TWIST: [TextId; 5] =
        [TextId::W_TWIST, TextId::W_TWIST_SINGLE, TextId::W_TWIST_DOUBLE, TextId::W_TWIST_TRIPLE, TextId::W_TWIST_QUAD];
    const MINI: [TextId; 5] = [
        TextId::W_MINI_TWIST,
        TextId::W_MINI_TWIST_SINGLE,
        TextId::W_MINI_TWIST_DOUBLE,
        TextId::W_MINI_TWIST_TRIPLE,
        TextId::W_MINI_TWIST_QUAD,
    ];
    let i = lines.min(4) as usize;
    match spin {
        Spin::Full => Some(TWIST[i]),
        Spin::Mini => Some(MINI[i]),
        Spin::None if lines >= 4 => Some(TextId::W_QUAD),
        Spin::None => None,
    }
}

/// The lines a notice shows, in order: the clear ("Twist double"), the streak ("Streak x3"), the combo
/// ("Combo 4"), the clean board. Empty when the lock earned no words.
pub fn notice_words(lang: Lang, n: &ClearNotice) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(w) = clear_word(n.lines, n.spin) {
        out.push(String::from(text(lang, w)));
    }
    if n.streak >= 2 {
        out.push(format!("{} x{}", text(lang, TextId::W_STREAK), n.streak));
    }
    if n.combo >= 1 {
        out.push(format!("{} {}", text(lang, TextId::W_COMBO), n.combo));
    }
    if n.clean_board {
        out.push(String::from(text(lang, TextId::W_CLEAN_BOARD)));
    }
    out
}

/// A grade's name: "Grade 7" ("Grado 7"), and "Catrina" for the title.
pub fn grade_label(lang: Lang, g: Grade) -> String {
    if g >= crate::score::TITLE {
        String::from(text(lang, TextId::TITLE_CATRINA))
    } else {
        format!("{} {}", text(lang, TextId::GRADE), g.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn em_dash() -> char {
        // (built from its code, so this file never holds one)
        char::from_u32(0x2014).unwrap()
    }

    #[test]
    fn every_id_has_both_languages_and_no_em_dash() {
        for i in 0..TextId::COUNT {
            for lang in [Lang::En, Lang::Es] {
                let s = text(lang, TextId(i));
                assert!(!s.is_empty(), "string {i} is empty in {lang:?}");
                assert!(!s.contains(em_dash()), "string {i} holds an em dash");
                assert_eq!(s.trim(), s, "string {i} has stray spaces");
                assert!(!s.contains("  "), "string {i} has a double space: {s}");
            }
        }
        assert_eq!(text(Lang::En, TextId(TextId::COUNT)), "");
    }

    #[test]
    fn clear_words() {
        assert_eq!(clear_word(4, Spin::None), Some(TextId::W_QUAD));
        assert_eq!(clear_word(2, Spin::None), None);
        assert_eq!(clear_word(2, Spin::Full), Some(TextId::W_TWIST_DOUBLE));
        assert_eq!(clear_word(0, Spin::Mini), Some(TextId::W_MINI_TWIST));
        assert_eq!(text(Lang::Es, TextId::W_QUAD), "Cuádruple");
        assert_eq!(text(Lang::Es, TextId::W_TWIST_DOUBLE), "Giro doble");
        assert_eq!(text(Lang::Es, TextId::W_CLEAN_BOARD), "Tablero limpio");
    }

    #[test]
    fn notice_lines() {
        let n = ClearNotice {
            lines: 2,
            spin: Spin::Full,
            piece: game_core::Piece::T,
            combo: 4,
            streak: 3,
            clean_board: true,
            at: 0,
            serial: 1,
        };
        assert_eq!(notice_words(Lang::En, &n), ["Twist double", "Streak x3", "Combo 4", "Clean board"]);
        assert_eq!(notice_words(Lang::Es, &n), ["Giro doble", "Racha x3", "Combo 4", "Tablero limpio"]);
        let plain = ClearNotice { spin: Spin::None, combo: 0, streak: 0, clean_board: false, ..n };
        assert!(notice_words(Lang::En, &plain).is_empty());
    }

    #[test]
    fn grade_labels() {
        assert_eq!(grade_label(Lang::En, Grade(7)), "Grade 7");
        assert_eq!(grade_label(Lang::Es, Grade(18)), "Grado 18");
        assert_eq!(grade_label(Lang::Es, Grade(19)), "Catrina");
    }
}
