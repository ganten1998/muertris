//! `pack [--wasm PATH] [--out DIR]`: builds `DIR/<id>/` (default `dist/muertris/`), the package Grimoire
//! installs (DESIGN.md 8.9): `app.wasm`, `icon.ico` and `package.yaml`, the manifest with their sizes and SHA-256.
//!
//! It refuses an `app.wasm` over 512 KiB or one that imports anything outside DESIGN.md 2.2's list, and a
//! manifest (`crates/app/package.yaml`) whose name, id, version, author or repository is not `brand.rs`'s.
//! Run after `cargo build -p game-app --release --target wasm32-unknown-unknown` (tools/build-package.sh does both).

use std::path::PathBuf;
use std::process::ExitCode;

use game_app::abi::IMPORTS;
use game_app::brand;
use game_app::render::ornaments::CALAVERA;

/// The manifest, with `<computed>` where the sizes and digests go.
const TEMPLATE: &str = include_str!("../../../crates/app/package.yaml");
/// This app's own limit for its module (DESIGN.md 2.6).
const WASM_MAX: usize = 512 * 1024;
/// Grimoire's limit for a bundled icon (APPS.md).
const ICON_MAX: usize = 256 * 1024;
const COMPUTED: &str = "<computed>";

fn main() -> ExitCode {
    let mut wasm = PathBuf::from("target/wasm32-unknown-unknown/release/game_app.wasm");
    let mut out = PathBuf::from("dist");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.next()) {
            ("--wasm", Some(p)) => wasm = PathBuf::from(p),
            ("--out", Some(p)) => out = PathBuf::from(p),
            _ => {
                eprintln!("usage: pack [--wasm PATH] [--out DIR]");
                return ExitCode::from(2);
            }
        }
    }
    match pack(&wasm, &out) {
        Ok(dir) => {
            println!("pack: wrote {}", dir.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pack: {e}");
            ExitCode::FAILURE
        }
    }
}

fn pack(wasm_path: &std::path::Path, out: &std::path::Path) -> Result<PathBuf, String> {
    let wasm = std::fs::read(wasm_path).map_err(|e| format!("{}: {e}", wasm_path.display()))?;
    if wasm.len() > WASM_MAX {
        return Err(format!("app.wasm is {} bytes, over {WASM_MAX}", wasm.len()));
    }
    for (m, n) in wasm_imports(&wasm)? {
        if !IMPORTS.iter().any(|&(im, iname)| im == m && iname == n) {
            return Err(format!("app.wasm imports {m}.{n}, which is not on DESIGN.md 2.2's list"));
        }
    }
    let icon = icon_ico();
    if icon.len() > ICON_MAX {
        return Err(format!("icon.ico is {} bytes, over {ICON_MAX}", icon.len()));
    }
    let manifest = manifest(TEMPLATE, &wasm, &icon)?;
    let dir = out.join(brand::ID);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, bytes) in [("app.wasm", &wasm[..]), ("icon.ico", &icon[..]), ("package.yaml", manifest.as_bytes())] {
        let p = dir.join(name);
        std::fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(dir)
}

/// The manifest with the module's and the icon's sizes and digests, after checking it names what `brand.rs` does.
fn manifest(template: &str, wasm: &[u8], icon: &[u8]) -> Result<String, String> {
    let want = [
        ("name", brand::NAME),
        ("id", brand::ID),
        ("version", brand::VERSION),
        ("author", brand::AUTHOR),
        ("repository", brand::REPOSITORY),
    ];
    for (key, value) in want {
        let found = template.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(": ")));
        if found != Some(value) {
            return Err(format!("package.yaml's {key} is {found:?}, brand.rs says {value:?}"));
        }
    }
    let mut section = "";
    let mut out = String::with_capacity(template.len() + 160);
    for line in template.lines() {
        if !line.starts_with(' ') {
            section = line.split(':').next().unwrap_or("");
        }
        let key = line.trim_start().split(':').next().unwrap_or("");
        let value = match (section, key) {
            ("artifact", "sha256") => Some(hex(&sha256(wasm))),
            ("artifact", "size") => Some(wasm.len().to_string()),
            ("spec", "icon_sha256") => Some(hex(&sha256(icon))),
            ("spec", "icon_size") => Some(icon.len().to_string()),
            _ => None,
        };
        match value {
            Some(v) if line.ends_with(COMPUTED) => {
                out.push_str(&line[..line.len() - COMPUTED.len()]);
                out.push_str(&v);
            }
            _ => out.push_str(line),
        }
        out.push('\n');
    }
    if out.contains(COMPUTED) {
        return Err("package.yaml has a <computed> value pack does not know".into());
    }
    Ok(out)
}

// ---- the icon: the calavera as 32 x 32 and 64 x 64 32-bit BMP entries of an .ico ----

/// One BMP entry of an .ico: the header, BGRA rows from the bottom, then the 1-bit mask (1: transparent).
fn bmp_entry(side: usize) -> Vec<u8> {
    let scale = side / 16;
    let off = (side - 12 * scale) / 2;
    let ink = |x: usize, y: usize| -> bool {
        let (ax, ay) = (x.wrapping_sub(off) / scale, y.wrapping_sub(off) / scale);
        x >= off && y >= off && ax < 12 && ay < 12 && CALAVERA[ay][ax] == b'#'
    };
    let mask_row = side.div_ceil(32) * 4;
    let mut b = Vec::with_capacity(40 + side * side * 4 + mask_row * side);
    let u32le = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
    u32le(&mut b, 40);
    u32le(&mut b, side as u32);
    u32le(&mut b, 2 * side as u32);
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    u32le(&mut b, 0);
    u32le(&mut b, (side * side * 4 + mask_row * side) as u32);
    for _ in 0..4 {
        u32le(&mut b, 0);
    }
    for y in (0..side).rev() {
        for x in 0..side {
            // (ink black and opaque; paper white and clear, so a reader that ignores the alpha sees paper)
            b.extend_from_slice(if ink(x, y) { &[0, 0, 0, 255] } else { &[255, 255, 255, 0] });
        }
    }
    for y in (0..side).rev() {
        let mut row = vec![0u8; mask_row];
        for x in 0..side {
            if !ink(x, y) {
                row[x / 8] |= 0x80 >> (x % 8);
            }
        }
        b.extend_from_slice(&row);
    }
    b
}

fn icon_ico() -> Vec<u8> {
    let entries: Vec<(usize, Vec<u8>)> = [32, 64].into_iter().map(|s| (s, bmp_entry(s))).collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * entries.len();
    for (side, data) in &entries {
        ico.extend_from_slice(&[*side as u8, *side as u8, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in &entries {
        ico.extend_from_slice(data);
    }
    ico
}

// ---- the module's imports ----

fn leb_u32(b: &[u8], at: &mut usize) -> Result<u32, String> {
    let (mut v, mut shift) = (0u32, 0);
    loop {
        let byte = *b.get(*at).ok_or("app.wasm ends inside a number")?;
        *at += 1;
        v |= ((byte & 0x7f) as u32).checked_shl(shift).ok_or("app.wasm has a number too long")?;
        if byte & 0x80 == 0 {
            return Ok(v);
        }
        shift += 7;
        if shift > 35 {
            return Err("app.wasm has a number too long".into());
        }
    }
}

fn name(b: &[u8], at: &mut usize) -> Result<String, String> {
    let n = leb_u32(b, at)? as usize;
    let s = b.get(*at..*at + n).ok_or("app.wasm ends inside a name")?;
    *at += n;
    Ok(String::from_utf8_lossy(s).into_owned())
}

/// The (module, name) of every import of a WebAssembly module.
fn wasm_imports(b: &[u8]) -> Result<Vec<(String, String)>, String> {
    if b.get(..8) != Some(b"\0asm\x01\0\0\0") {
        return Err("app.wasm is not a WebAssembly module".into());
    }
    let mut at = 8;
    let mut out = Vec::new();
    while at < b.len() {
        let id = b[at];
        at += 1;
        let size = leb_u32(b, &mut at)? as usize;
        let end = at + size;
        if end > b.len() {
            return Err("app.wasm ends inside a section".into());
        }
        if id == 2 {
            let mut p = at;
            for _ in 0..leb_u32(b, &mut p)? {
                let m = name(b, &mut p)?;
                let n = name(b, &mut p)?;
                let kind = *b.get(p).ok_or("app.wasm ends inside an import")?;
                p += 1;
                let limits = |b: &[u8], p: &mut usize| -> Result<(), String> {
                    let flags = *b.get(*p).ok_or("app.wasm ends inside limits")?;
                    *p += 1;
                    leb_u32(b, p)?;
                    if flags & 1 != 0 {
                        leb_u32(b, p)?;
                    }
                    Ok(())
                };
                match kind {
                    0 => {
                        leb_u32(b, &mut p)?;
                    }
                    1 => {
                        p += 1;
                        limits(b, &mut p)?;
                    }
                    2 => limits(b, &mut p)?,
                    3 => p += 2,
                    _ => return Err(format!("app.wasm has an import of kind {kind}")),
                }
                out.push((m, n));
            }
        }
        at = end;
    }
    Ok(out)
}

// ---- SHA-256 (FIPS 180-4), for the manifest's digests ----

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_vectors() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha256(long)), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn the_manifest_is_filled_and_matches_brand() {
        let m = manifest(TEMPLATE, b"abc", b"").unwrap();
        assert!(m.contains("  sha256: ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n"));
        assert!(m.contains("  size: 3\n"));
        assert!(m.contains("  icon_size: 0\n"));
        assert!(m.contains("capabilities: [storage:app-local]\n"));
        assert!(!m.contains(COMPUTED));
        assert!(manifest(&TEMPLATE.replace("id: muertris", "id: other"), b"", b"").is_err());
    }

    #[test]
    fn the_icon_has_two_entries() {
        let ico = icon_ico();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 2, 0]);
        // (the first entry: 32 x 32, 32 bits, its data right after the two directory entries)
        assert_eq!((ico[6], ico[7]), (32, 32));
        assert_eq!(u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]), 6 + 32);
        assert_eq!(ico.len(), 6 + 32 + bmp_entry(32).len() + bmp_entry(64).len());
    }

    #[test]
    fn imports_are_read() {
        // (a module importing grimoire.close: type section with () -> (), then the import section)
        let mut m = b"\0asm\x01\0\0\0".to_vec();
        m.extend_from_slice(&[1, 4, 1, 0x60, 0, 0]);
        let mut imp = vec![1, 8];
        imp.extend_from_slice(b"grimoire");
        imp.push(5);
        imp.extend_from_slice(b"close");
        imp.extend_from_slice(&[0, 0]);
        m.push(2);
        m.push(imp.len() as u8);
        m.extend_from_slice(&imp);
        assert_eq!(wasm_imports(&m).unwrap(), vec![("grimoire".to_string(), "close".to_string())]);
    }
}
