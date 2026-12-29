//! Chrome Native Messaging and the local pipes share length-prefixed UTF-8 frames.
use std::io::{self, Read, Write};
pub fn channel() -> Option<String> {
    let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Smooth\audio-channel");
    let name = std::fs::read_to_string(path).ok()?;
    let name = name.trim();
    (name.len() == 32 && name.bytes().all(|c| c.is_ascii_hexdigit())).then(|| format!(r"\\.\pipe\SmoothAudio-{name}"))
}
pub fn read(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if !(1..=262144).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    r.read_exact(&mut bytes)?;
    Ok(bytes)
}
pub fn write(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(b)?;
    w.flush()
}
#[test]
fn reject_oversized_and_truncated_frames() {
    assert!(read(&mut &u32::MAX.to_le_bytes()[..]).is_err());
    assert!(read(&mut &[1, 0, 0, 0][..]).is_err());
}
