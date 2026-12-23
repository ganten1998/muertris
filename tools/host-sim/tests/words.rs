//! The word check (DESIGN.md 15): every file git tracks but docs/LEGAL.md, read as text, holds none of the
//! words LEGAL.md's "Terms to avoid" lists, in any case, and no em dash. The list is kept ROT13-encoded so that the
//! words themselves never appear in the repository; add a word the same way (`tr 'A-Za-z' 'N-ZA-Mn-za-m'`).
//!
//! Other games' names are not listed here at all: they are read from a private file outside the repository (the
//! path `MUERTRIS_EXTRA_WORDS` names, else `~/.config/muertris/words`; one word per line, `#` starts a comment,
//! `word:` before one matches it as a word of its own) and checked in every tracked file, LEGAL.md included.

use std::path::{Path, PathBuf};

/// How a listed word is found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Match {
    /// Anywhere, inside other words too.
    Part,
    /// As a word of its own: no letter or digit just before or after it (an underscore or a hyphen is a gap, so
    /// a name in code is caught too).
    Word,
}

/// The words, ROT13-encoded. A space in one stands for a space, a hyphen, an underscore or nothing.
const WORDS: [(&str, Match); 16] = [
    // the original's name and every word built on it, its piece words and the maths word that shares the prefix
    ("grge", Match::Part),
    // the names built on its suffix that drew objections
    ("orqgevf", Match::Part),
    ("frgevf", Match::Part),
    // the folk tune, and the music named for its game type
    ("xbeborvavxv", Match::Part),
    ("glcr n zhfvp", Match::Word),
    // the rule book, and the rotation system's name and abbreviation
    ("thvqryvar", Match::Part),
    ("fhcre ebgngvba flfgrz", Match::Part),
    ("fef", Match::Word),
    // the T piece's spin term
    ("g fcva", Match::Word),
    // the rule book's mode names
    ("znenguba", Match::Word),
    ("fcevag", Match::Word),
    ("hygen", Match::Word),
    ("mra", Match::Word),
    // its streak bonus and its emptied board
    ("onpx gb onpx", Match::Part),
    ("o2o", Match::Word),
    ("cresrpg pyrne", Match::Part),
];

/// Words a file may hold, as many times as given and no more: the owner's brief (docs/BRIEF.md) names the
/// rule book's modes and scoring terms it asks us to replace. Only words LEGAL.md rates "Caution" may be here.
/// The check fails when a file holds fewer than its allowance too, so an allowance goes once the file changes.
const ALLOWED: [(&str, &str, usize); 6] = [
    ("docs/BRIEF.md", "znenguba", 2),
    ("docs/BRIEF.md", "fcevag", 2),
    ("docs/BRIEF.md", "hygen", 2),
    ("docs/BRIEF.md", "mra", 2),
    ("docs/BRIEF.md", "onpx gb onpx", 2),
    ("docs/BRIEF.md", "cresrpg pyrne", 2),
];

const SKIPPED: &str = "docs/LEGAL.md";
const EM_DASH: char = '\u{2014}';
/// How a bracket the check refuses begins (ROT13 too).
const BRACKET: &str = "[nabgure";

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='m' | 'A'..='M' => (c as u8 + 13) as char,
            'n'..='z' | 'N'..='Z' => (c as u8 - 13) as char,
            _ => c,
        })
        .collect()
}

/// Where `word` (plain, lowercase) is found in `text` (lowercase bytes), as byte offsets.
fn find(text: &[u8], word: &str, how: Match) -> Vec<usize> {
    let w = word.as_bytes();
    let gap = |b: u8| matches!(b, b' ' | b'-' | b'_');
    let alnum = |b: u8| b.is_ascii_alphanumeric();
    let mut out = Vec::new();
    for start in 0..text.len() {
        if how == Match::Word && start > 0 && alnum(text[start - 1]) {
            continue;
        }
        let (mut i, mut j) = (start, 0);
        let mut ok = true;
        while j < w.len() {
            if w[j] == b' ' {
                if i < text.len() && gap(text[i]) {
                    i += 1;
                }
                j += 1;
                continue;
            }
            if i < text.len() && text[i] == w[j] {
                i += 1;
                j += 1;
            } else {
                ok = false;
                break;
            }
        }
        if ok && (how == Match::Part || i >= text.len() || !alnum(text[i])) {
            out.push(start);
        }
    }
    out
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the repository's root")
}

/// The files git tracks, relative to the root; without git, every file under it but the build's.
fn tracked(root: &Path) -> Vec<String> {
    let listed = std::process::Command::new("git").arg("-C").arg(root).args(["ls-files", "-z"]).output();
    if let Ok(out) = listed {
        if out.status.success() {
            return out
                .stdout
                .split(|&b| b == 0)
                .filter(|p| !p.is_empty())
                .map(|p| String::from_utf8_lossy(p).into_owned())
                .collect();
        }
    }
    let mut files = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), ".git" | "target" | "build" | "dist") {
                    dirs.push(path);
                }
            } else if let Ok(rel) = path.strip_prefix(root) {
                files.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    files
}

/// A file's text, or None for one that is not text (a NUL in its first 8 KiB, or not UTF-8).
fn text_of(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// Where the private list is, if anywhere.
fn extra_words_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MUERTRIS_EXTRA_WORDS") {
        return Some(PathBuf::from(p));
    }
    std::env::var_os("HOME").map(|h| Path::new(&h).join(".config/muertris/words"))
}

/// The private list's words (plain, lowercase), from its text.
fn parse_extra(text: &str) -> Vec<(String, Match)> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(|l| match l.strip_prefix("word:") {
            Some(w) => (w.trim().to_ascii_lowercase(), Match::Word),
            None => (l.to_ascii_lowercase(), Match::Part),
        })
        .collect()
}

/// The private list, or none (with the reason) when it cannot be read.
fn extra_words() -> Result<Vec<(String, Match)>, String> {
    let path = extra_words_path().ok_or("no HOME and no MUERTRIS_EXTRA_WORDS")?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(parse_extra(&text))
}

/// Where each of the private words is found in `text`, as messages.
fn check_extra(name: &str, text: &str, extra: &[(String, Match)]) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    for (k, (word, how)) in extra.iter().enumerate() {
        // (the word itself stays out of the message, which a log may keep)
        found.extend(
            find(lower.as_bytes(), word, *how)
                .iter()
                .map(|&at| format!("{name}:{}: private word {}", line_of(text, at), k + 1)),
        );
    }
    found
}

fn line_of(text: &str, at: usize) -> usize {
    text.as_bytes()[..at].iter().filter(|&&b| b == b'\n').count() + 1
}

/// Every word and em dash `text` holds, as messages; with `name`'s allowances, those it did not use whole too.
fn check(name: &str, text: &str, allowances: bool) -> Vec<String> {
    let mut found = Vec::new();
    let lower = text.to_ascii_lowercase();
    for (code, how) in WORDS {
        let word = rot13(code);
        let at = find(lower.as_bytes(), &word, how);
        let allowed = ALLOWED.iter().find(|a| allowances && a.0 == name && a.1 == code).map(|a| a.2);
        match allowed {
            Some(n) if at.len() == n => {}
            Some(n) if at.len() < n => found.push(format!(
                "{name}: allowed {n} of {word:?} but holds {}: lower the allowance in words.rs",
                at.len()
            )),
            _ => found.extend(at.iter().map(|&k| format!("{name}:{}: {word:?}", line_of(text, k)))),
        }
    }
    for (k, _) in text.match_indices(EM_DASH) {
        found.push(format!("{name}:{}: an em dash", line_of(text, k)));
    }
    for (k, _) in lower.match_indices(&rot13(BRACKET)) {
        found.push(format!("{name}:{}: a bracket the check refuses", line_of(text, k)));
    }
    found
}

#[test]
fn no_tracked_file_holds_a_word_to_avoid_or_an_em_dash() {
    let root = repo_root();
    let files = tracked(&root);
    assert!(files.iter().any(|f| f == "Cargo.toml"), "no files found under {}", root.display());
    let extra = extra_words().unwrap_or_else(|why| {
        eprintln!("words: no private list of other games' names ({why}); checking the listed words only");
        Vec::new()
    });
    let mut found = Vec::new();
    let mut read = 0;
    for name in &files {
        found.extend(check_extra(name, name, &extra).into_iter().map(|m| format!("the path {m}")));
        let text = text_of(&root.join(name));
        if let Some(text) = &text {
            found.extend(check_extra(name, text, &extra));
        }
        if name == SKIPPED {
            continue;
        }
        // (a file's path is checked as its text is)
        found.extend(check(name, name, false).into_iter().map(|m| format!("the path {m}")));
        let Some(text) = text else { continue };
        read += 1;
        found.extend(check(name, &text, true));
    }
    for (file, code, _) in ALLOWED {
        if !files.iter().any(|f| f == file) {
            found.push(format!("{file}: an allowance for {:?}, but git does not track it", rot13(code)));
        }
    }
    assert!(read > 10, "only {read} text files read");
    assert!(found.is_empty(), "{} found:\n{}", found.len(), found.join("\n"));
}

#[test]
fn the_list_holds_legal_md_s_terms() {
    assert!(ALLOWED.iter().all(|a| WORDS.iter().any(|w| w.0 == a.1)));
    // Each word but two is one LEGAL.md names: the music named for a game type (named there in quotes) and the
    // streak bonus's short form (added beside its long one). LEGAL.md is not in the public repository (it went
    // public on 2026-12-16 without it): this part runs in a checkout that has it, the private archive's.
    let Ok(legal) = std::fs::read_to_string(repo_root().join(SKIPPED)) else { return };
    let legal = legal.to_ascii_lowercase();
    let not_in_legal: Vec<&str> =
        WORDS.iter().filter(|(c, _)| find(legal.as_bytes(), &rot13(c), Match::Part).is_empty()).map(|w| w.0).collect();
    assert_eq!(not_in_legal, ["glcr n zhfvp", "o2o"]);
}

#[test]
fn words_are_found_as_listed() {
    // (the texts are ROT13 too, decoded here)
    let found =
        |text: &str, code: &str, how: Match| find(rot13(text).to_ascii_lowercase().as_bytes(), &rot13(code), how).len();
    // The working name never matches: no word is its suffix.
    for (code, how) in WORDS {
        assert_eq!(found("Zhregevf zhregevf ZHREGEVF", code, how), 0, "{}", rot13(code));
    }
    // A word on its own, in code and in a sentence; not inside another word.
    assert_eq!(found("sa fef_xvpxf() {}", "fef", Match::Word), 1);
    assert_eq!(found("FEF, gura", "fef", Match::Word), 1);
    assert_eq!(found("ubfgrq (fefv)", "fef", Match::Word), 0);
    assert_eq!(found("cevags! fcevags", "fcevag", Match::Word), 0);
    assert_eq!(found("ybmratr sebmra", "mra", Match::Word), 0);
    assert_eq!(found("hygenpbqr", "hygen", Match::Word), 0);
    // A space in a word stands for a space, a hyphen, an underscore or nothing.
    for text in ["onpx gb onpx", "onpx-gb-onpx", "onpx_gb_onpx", "onpxgbonpx", "Onpx-gb-Onpx"] {
        assert_eq!(found(text, "onpx gb onpx", Match::Part), 1, "{text}");
    }
    assert_eq!(found("g-fcva", "g fcva", Match::Word), 1);
    assert_eq!(found("ng fcva", "g fcva", Match::Word), 0);
    // A part of a word, anywhere.
    assert_eq!(found("Grgen", "grge", Match::Part), 1);
    assert_eq!(check("a.md", "one \u{2014} two\n\u{2014}", true), ["a.md:1: an em dash", "a.md:2: an em dash"]);
    let quote = rot13("> bar\n> gjb [Nabgure guvat]");
    assert_eq!(check("a.md", &quote, true), ["a.md:2: a bracket the check refuses"]);
    // An allowance holds its count exactly: a use more is found, as is one fewer.
    let once = "Znenguba, fcevag, hygen, mra, onpx-gb-onpx, cresrpg pyrne. ";
    let twice = once.repeat(2);
    assert!(check("docs/BRIEF.md", &rot13(&twice), true).is_empty());
    assert_eq!(check("docs/BRIEF.md", &rot13(&(twice.clone() + "Znenguba.")), true).len(), 3);
    assert_eq!(check("docs/BRIEF.md", &rot13(once), true).len(), 6);
    assert_eq!(check("other.md", &rot13(&twice), true).len(), 12);
}

#[test]
fn the_private_list_is_read_and_its_words_found() {
    let extra = parse_extra(
        "# other games
alpha

word: be ta  # a word of its own
  Gamma
",
    );
    assert_eq!(
        extra,
        [("alpha".to_string(), Match::Part), ("be ta".to_string(), Match::Word), ("gamma".to_string(), Match::Part)]
    );
    assert_eq!(
        check_extra(
            "a.md",
            "Alphabet
be_ta, beta
alphabeta",
            &extra
        ),
        ["a.md:1: private word 1", "a.md:3: private word 1", "a.md:2: private word 2", "a.md:2: private word 2",]
    );
    // (the word itself is never in a message)
    assert!(check_extra("a.md", "gamma", &extra).iter().all(|m| !m.contains("gamma")));
}
