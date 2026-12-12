//! The save: read once at the first pass, written only at rests, never while a run is live (DESIGN.md 8.6, 8.7):
//! the host writes `state/runtime.bin` after every call that set it.

use game_play::save::SaveFile;

use crate::abi::Host;

/// Reads the save (`state_get`), or a new one when there is none or it cannot be read.
pub fn load(host: &mut dyn Host) -> SaveFile {
    let mut buf = vec![0u8; SaveFile::MAX];
    let n = host.state_get(&mut buf);
    if n == 0 {
        return SaveFile::new();
    }
    SaveFile::decode(&buf[..n])
}

/// Writes the save (`state_set`).
pub fn write(host: &mut dyn Host, save: &mut SaveFile) {
    let bytes = save.encode();
    host.state_set(&bytes);
}
