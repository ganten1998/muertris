//! Bakes the screen borders' takes (`src/takes/border-*.txt`) into the app as runs of cells, so the app parses
//! nothing as it runs (DESIGN.md 8.8): `src/render/take.rs` parses them, as the app's tests do, and
//! `src/render/border.rs` includes what this writes and draws it.

use std::path::PathBuf;
use std::{env, fs};

#[path = "src/render/take.rs"]
#[allow(dead_code)]
mod take;

/// The takes the Looks setting offers after None, in its order (the judge's 1, 2 and 3 of the eight), each with the
/// `Border` it is.
const TAKES: [(&str, &str); 3] =
    [("Verja", "border-verja.txt"), ("Catedral", "border-catedral.txt"), ("Traceria", "border-traceria.txt")];

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo names the crate's folder"));
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/render/take.rs");
    let mut out = String::from("// Baked by build.rs from src/takes/border-*.txt.\n");
    out.push_str(&format!("pub static TAKES: [Take; {}] = [\n", TAKES.len()));
    for (border, file) in TAKES {
        let path = dir.join("src/takes").join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let t = take::Take::parse(&text).unwrap_or_else(|p| panic!("{file}: {}", p.join("; ")));
        out.push_str(&format!("    {},\n", t.baked(border)));
    }
    out.push_str("];\n");
    let to = PathBuf::from(env::var("OUT_DIR").expect("cargo names the build's folder")).join("border_takes.rs");
    fs::write(&to, out).unwrap_or_else(|e| panic!("{}: {e}", to.display()));
}
