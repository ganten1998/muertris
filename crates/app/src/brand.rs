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
/// as written (a shorter row is padded with paper). The owner's choice, Gotico (`takes/logo-gotico.txt`, its rows
/// exactly): a heavy textura built from pixel blocks, its capital M a gothic arcade glazed with stained glass, over
/// a filigree swash strung with faceted jewels.
pub const LOGO: &[&str] = &[
    "    ▄██▄   ▄██▄                                                       ",
    "  ▄██░░██▄██░░██▄                                                     ",
    " ███░▒▒░███░▒▒░███                          █▄           ▗█▖          ",
    " ███▒░░▒███▒░░▒███                          ███           ▀           ",
    " ███░▒▒░███░▒▒░███  █▄   █▄  █▄ ███▄ █▄ ██▄ ███▀▀ █▄ ██▄ █▄    ▄█▀▀█▄ ",
    " ███▒░░▒███▒░░▒███  ███  ███ ███  ██ ███▀▀  ███   ███▀▀  ███  ███     ",
    " ███░▒▒░███░▒▒░███  ███  ███ ███▄█▀  ███    ███   ███    ███   ▀██▄   ",
    " ███▒░░▒███▒░░▒███  ███  ███ ███▀    ███    ███   ███    ███     ▀██▄ ",
    " ███░▒▒░███░▒▒░███  ███  ███ ███     ███    ███   ███    ███       ██ ",
    "▄███▄  ▄███▄  ▄███▄ ███▄▄███ ███  ▄█ ███    ███ ▄ ███    ███  █▄  ▄█▀ ",
    " ▀█▀    ▀█▀    ▀█▀   ▀█  ▀██  ▀███▀   ▀██    ▀██▀  ▀██    ▀█▀  ▀██▀   ",
    "                                  ▄                                   ",
    "  ▄▀▄                       ▄▀▄ ▄▀░▀▄ ▄▀▄                        ▄▀▄  ",
    "▀▀▄░▄▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▄░▄▀▄░▒▒▄▀▄░▄▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▄░▄▀▀",
    "   ▀                         ▀   ▀▄▀   ▀                          ▀   ",
];

/// The wordmark's axis, in half cells from its left: the middle of the centre jewel under the word, which the Title
/// sets on the body's middle (half a cell left of the 70 columns' middle: the swash reaches a column further right
/// than the word).
pub const LOGO_AXIS: i32 = 69;

#[cfg(test)]
mod tests {
    use super::*;

    /// The wordmark is the Gotico take's rows exactly (its file in `takes/`, as the owner chose it), all 70 columns,
    /// and its axis the middle of the centre jewel: the lone cell over the swash, with the jewel's facets around it
    /// mirrored but for their shading.
    #[test]
    fn the_logo_is_the_gotico_take_exactly() {
        let take = include_str!("takes/logo-gotico.txt");
        let lines: Vec<&str> = take.split('\n').collect();
        assert_eq!(lines[0], "Gotico");
        let at = lines.iter().position(|l| *l == "---").expect("a --- line");
        let mut rows = lines[at + 1..].to_vec();
        while rows.last().is_some_and(|r| r.is_empty()) {
            rows.pop();
        }
        assert_eq!(LOGO, rows.as_slice());
        assert_eq!(LOGO.len(), 15);
        assert!(LOGO.iter().all(|r| r.chars().count() == 70));
        let jewel: Vec<usize> = LOGO[11].chars().enumerate().filter(|&(_, c)| c != ' ').map(|(i, _)| i).collect();
        assert_eq!(jewel, [34]);
        assert_eq!(LOGO_AXIS, 2 * 34 + 1);
        // (a facet's shade is its own)
        let shape = |c: char| if matches!(c, '░' | '▒' | '▓') { '░' } else { c };
        for row in &LOGO[11..] {
            let r: Vec<char> = row.chars().collect();
            for k in 0..=6 {
                let mirrored = crate::render::take::mirror_char_x(r[34 - k]);
                assert_eq!(shape(mirrored), shape(r[34 + k]), "{row}: {k} from the axis");
            }
        }
    }
}
