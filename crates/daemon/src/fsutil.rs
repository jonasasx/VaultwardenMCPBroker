//! Small file helpers: owner-only files, atomic writes, best-effort wiping.

use std::io::{self, Write};
use std::path::Path;

use crate::sys;

/// `n` random bytes from the OS.
///
/// # Errors
/// When the OS random source fails.
pub fn random_bytes(n: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|_| io::Error::other("os random source failed"))?;
    Ok(b)
}

/// `n` random bytes as lower-case hex.
///
/// # Errors
/// When the OS random source fails.
pub fn random_hex(n: usize) -> io::Result<String> {
    Ok(random_bytes(n)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Creates the directory (and parents) and restricts it to the owner.
///
/// # Errors
/// When the directory cannot be created or restricted.
pub fn ensure_private_dir(p: &Path) -> io::Result<()> {
    std::fs::create_dir_all(p)?;
    sys::restrict_to_owner(p, true)
}

/// Writes a file that only the owner can access: the content goes to a temporary file in the same directory
/// (restricted before the first byte is written), then replaces `path`.
///
/// # Errors
/// On any I/O failure; the temporary file is removed.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let r = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        sys::restrict_to_owner(&tmp, false)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Overwrites the file with zeros and removes it. A missing file is not an error.
///
/// # Errors
/// When the file exists and cannot be removed.
pub fn wipe_and_remove(path: &Path) -> io::Result<()> {
    if let Ok(md) = std::fs::metadata(path)
        && let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(path)
    {
        let zeros = vec![0u8; usize::try_from(md.len().min(1 << 20)).unwrap_or(0)];
        let _ = f.write_all(&zeros);
        let _ = f.sync_all();
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
