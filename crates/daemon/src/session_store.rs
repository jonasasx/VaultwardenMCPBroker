//! `session.bin`: the exported vault session (user key, refresh token) under OS protection.
//!
//! File layout: `"SBSN"`, version (1 byte, `1`), expiry (u64 LE, Unix seconds), blob length (u32 LE), blob. The
//! blob is the OS-protected plaintext `"SBP1" | expiry (u64 LE) | unlocked_at (u64 LE) | session JSON`. The
//! expiry in the clear header is repeated inside the protected part and compared on load, so an edited header
//! (a longer lifetime) is detected. Any damage, foreign data or an expired lifetime wipes the file.

use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use zeroize::Zeroizing;

use crate::clock::{from_unix_secs, unix_secs};
use crate::fsutil;
use crate::protector::Protector;

const MAGIC: &[u8; 4] = b"SBSN";
const INNER: &[u8; 4] = b"SBP1";
const VERSION: u8 = 1;
const MAX_BLOB: usize = 1 << 20;

/// Why a stored session could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// No file.
    Missing,
    /// The lifetime has passed; the file was wiped.
    Expired,
    /// The file is damaged, forged or made for another user; it was wiped.
    Tampered,
}

/// A session read back from disk.
pub struct StoredSession {
    /// The `export_session` JSON; wiped when dropped.
    pub json: Zeroizing<Vec<u8>>,
    /// Absolute end of the lifetime.
    pub expires_at: SystemTime,
    /// When the master password was entered.
    pub unlocked_at: SystemTime,
}

/// The file with the stored session.
pub struct SessionStore {
    path: PathBuf,
    protector: Box<dyn Protector>,
}

impl SessionStore {
    /// A store at `path` using `protector`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, protector: Box<dyn Protector>) -> Self {
        SessionStore {
            path: path.into(),
            protector,
        }
    }

    /// Whether a file exists.
    #[must_use]
    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// Writes (or replaces) the stored session.
    ///
    /// # Errors
    /// When the OS cannot protect the data or the file cannot be written.
    pub fn save(
        &self,
        json: &[u8],
        unlocked_at: SystemTime,
        expires_at: SystemTime,
    ) -> io::Result<()> {
        let exp = unix_secs(expires_at);
        let mut plain = Zeroizing::new(Vec::with_capacity(json.len() + 20));
        plain.extend_from_slice(INNER);
        plain.extend_from_slice(&exp.to_le_bytes());
        plain.extend_from_slice(&unix_secs(unlocked_at).to_le_bytes());
        plain.extend_from_slice(json);
        let blob = self.protector.protect_until(&plain, expires_at)?;
        let len = u32::try_from(blob.len()).map_err(|_| io::Error::other("blob too large"))?;
        let mut file = Vec::with_capacity(blob.len() + 17);
        file.extend_from_slice(MAGIC);
        file.push(VERSION);
        file.extend_from_slice(&exp.to_le_bytes());
        file.extend_from_slice(&len.to_le_bytes());
        file.extend_from_slice(&blob);
        fsutil::write_private(&self.path, &file)
    }

    /// Reads the stored session. Expired, damaged or forged data is wiped and reported.
    ///
    /// # Errors
    /// See [`LoadError`].
    pub fn load(&self, now: SystemTime) -> Result<StoredSession, LoadError> {
        let file = match std::fs::read(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
            Err(_) => return Err(self.tampered()),
        };
        let parsed = (|| {
            if file.len() < 17 || &file[..4] != MAGIC || file[4] != VERSION {
                return None;
            }
            let exp = u64::from_le_bytes(file[5..13].try_into().ok()?);
            let len = u32::from_le_bytes(file[13..17].try_into().ok()?) as usize;
            if len > MAX_BLOB || file.len() != 17 + len {
                return None;
            }
            Some((exp, &file[17..]))
        })();
        let Some((exp, blob)) = parsed else {
            return Err(self.tampered());
        };
        let plain = match self.protector.unprotect(blob) {
            Ok(p) => p,
            // the key is gone (a restart with a store that lives in memory, a logout that emptied the kernel
            // keyring, the end of its period): not a forgery, there is just nothing to restore
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.wipe();
                return Err(LoadError::Missing);
            }
            Err(_) => return Err(self.tampered()),
        };
        if plain.len() < 20 || &plain[..4] != INNER || plain[4..12] != exp.to_le_bytes() {
            return Err(self.tampered());
        }
        let mut u = [0u8; 8];
        u.copy_from_slice(&plain[12..20]);
        let unlocked = u64::from_le_bytes(u);
        if unix_secs(now) >= exp {
            self.wipe();
            return Err(LoadError::Expired);
        }
        Ok(StoredSession {
            json: Zeroizing::new(plain[20..].to_vec()),
            expires_at: from_unix_secs(exp),
            unlocked_at: from_unix_secs(unlocked),
        })
    }

    fn tampered(&self) -> LoadError {
        self.wipe();
        LoadError::Tampered
    }

    /// Removes the file and what the protector keeps for it.
    pub fn wipe(&self) {
        let _ = fsutil::wipe_and_remove(&self.path);
        self.protector.forget();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::protector::{KeyStoreProtector, MemKeyStore};

    fn store(dir: &std::path::Path) -> SessionStore {
        SessionStore::new(
            dir.join("session.bin"),
            Box::new(KeyStoreProtector::new(MemKeyStore::default())),
        )
    }

    #[test]
    fn roundtrip_expiry_and_tamper() {
        let dir = engine::testkit::tmp_dir();
        let s = store(dir.path());
        let now = SystemTime::now();
        s.save(b"{\"k\":1}", now, now + Duration::from_secs(3600))
            .unwrap();
        let got = s.load(now).unwrap();
        assert_eq!(&**got.json, b"{\"k\":1}");
        // expired: refused and wiped
        assert_eq!(
            s.load(now + Duration::from_secs(7200)).err(),
            Some(LoadError::Expired)
        );
        assert!(!s.exists());
        assert_eq!(s.load(now).err(), Some(LoadError::Missing));
    }

    #[test]
    fn edited_header_expiry_is_detected() {
        let dir = engine::testkit::tmp_dir();
        let s = store(dir.path());
        let now = SystemTime::now();
        s.save(b"x", now, now + Duration::from_secs(60)).unwrap();
        let p = dir.join("session.bin");
        let mut f = std::fs::read(&p).unwrap();
        f[12] = f[12].wrapping_add(1); // push the lifetime far into the future
        std::fs::write(&p, &f).unwrap();
        assert_eq!(s.load(now).err(), Some(LoadError::Tampered));
        assert!(!p.exists());
    }

    #[test]
    fn garbage_and_truncation_wipe() {
        let dir = engine::testkit::tmp_dir();
        let s = store(dir.path());
        let p = dir.join("session.bin");
        let now = SystemTime::now();
        for bad in [&b"junk"[..], &b""[..], &[0u8; 64][..]] {
            std::fs::write(&p, bad).unwrap();
            assert_eq!(s.load(now).err(), Some(LoadError::Tampered));
            assert!(!p.exists());
        }
        s.save(b"x", now, now + Duration::from_secs(60)).unwrap();
        let f = std::fs::read(&p).unwrap();
        std::fs::write(&p, &f[..f.len() - 3]).unwrap();
        assert_eq!(s.load(now).err(), Some(LoadError::Tampered));
    }
}
