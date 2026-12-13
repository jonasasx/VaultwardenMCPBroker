//! Protection of the stored key by the operating system.
//!
//! Windows: DPAPI (`CryptProtectData`), bound to the user account, with 32 random bytes of extra entropy kept in
//! a file next to the blob. macOS and Linux: a random 32-byte key in the system keychain (Keychain, Secret
//! Service) through the `keyring` crate, AES-256-CBC plus HMAC-SHA256 (encrypt-then-MAC) over the data. The
//! cipher part is portable and tested everywhere; only the keychain glue is platform code.

use std::io;
use std::sync::Mutex;

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::fsutil;

/// Encrypts and decrypts the stored session. Wrong user, damaged data or lost entropy fail in `unprotect`.
pub trait Protector: Send + Sync {
    /// Encrypts.
    ///
    /// # Errors
    /// When the OS refuses.
    fn protect(&self, plain: &[u8]) -> io::Result<Vec<u8>>;
    /// Decrypts; the plaintext is wiped when dropped.
    ///
    /// # Errors
    /// When the data is damaged or was made for another user.
    fn unprotect(&self, blob: &[u8]) -> io::Result<Zeroizing<Vec<u8>>>;
    /// Removes what the protector keeps elsewhere (entropy file, keychain entry).
    fn forget(&self) {}
}

/// DPAPI with an entropy file.
#[cfg(windows)]
#[derive(Debug)]
pub struct DpapiProtector {
    entropy_path: std::path::PathBuf,
}

#[cfg(windows)]
impl DpapiProtector {
    /// Entropy lives in `entropy_path` (created on first use, owner-only).
    #[must_use]
    pub fn new(entropy_path: impl Into<std::path::PathBuf>) -> Self {
        DpapiProtector {
            entropy_path: entropy_path.into(),
        }
    }

    fn entropy(&self, create: bool) -> io::Result<Zeroizing<Vec<u8>>> {
        match std::fs::read(&self.entropy_path) {
            Ok(b) if b.len() == 32 => Ok(Zeroizing::new(b)),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bad entropy file",
            )),
            Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
                let b = fsutil::random_bytes(32)?;
                fsutil::write_private(&self.entropy_path, &b)?;
                Ok(Zeroizing::new(b))
            }
            Err(e) => Err(e),
        }
    }
}

#[cfg(windows)]
impl Protector for DpapiProtector {
    fn protect(&self, plain: &[u8]) -> io::Result<Vec<u8>> {
        let ent = self.entropy(true)?;
        crate::sys::dpapi_protect(plain, &ent)
    }

    fn unprotect(&self, blob: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        let ent = self.entropy(false)?;
        crate::sys::dpapi_unprotect(blob, &ent)
    }

    fn forget(&self) {
        let _ = fsutil::wipe_and_remove(&self.entropy_path);
    }
}

/// A place for the 32-byte key of [`KeyStoreProtector`]: the system keychain, or memory in tests.
pub trait KeyStore: Send + Sync {
    /// The key, if one is stored.
    ///
    /// # Errors
    /// When the store cannot be read.
    fn get(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>>;
    /// Stores the key.
    ///
    /// # Errors
    /// When the store refuses.
    fn set(&self, key: &[u8]) -> io::Result<()>;
    /// Deletes the key.
    fn delete(&self);
}

/// Key kept in memory: tests.
#[derive(Default)]
pub struct MemKeyStore(Mutex<Option<Vec<u8>>>);

impl KeyStore for MemKeyStore {
    fn get(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .map(Zeroizing::new))
    }
    fn set(&self, key: &[u8]) -> io::Result<()> {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(key.to_vec());
        Ok(())
    }
    fn delete(&self) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

/// The system keychain through `keyring` (macOS Keychain, Linux Secret Service). Compiled on Unix only and not
/// exercised by the Windows test run.
#[cfg(unix)]
pub struct OsKeyStore;

#[cfg(unix)]
impl OsKeyStore {
    fn entry() -> io::Result<keyring::Entry> {
        keyring::Entry::new("vaultwarden-mcp-broker", "session-key").map_err(io::Error::other)
    }
}

#[cfg(unix)]
impl KeyStore for OsKeyStore {
    fn get(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        match Self::entry()?.get_secret() {
            Ok(v) => Ok(Some(Zeroizing::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(io::Error::other(e)),
        }
    }
    fn set(&self, key: &[u8]) -> io::Result<()> {
        Self::entry()?.set_secret(key).map_err(io::Error::other)
    }
    fn delete(&self) {
        if let Ok(e) = Self::entry() {
            let _ = e.delete_credential();
        }
    }
}

/// AES-256-CBC + HMAC-SHA256 under a key from a [`KeyStore`].
pub struct KeyStoreProtector<K: KeyStore> {
    store: K,
}

type HmacSha = Hmac<Sha256>;
type KeyPair = (Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>);

impl<K: KeyStore> KeyStoreProtector<K> {
    /// A protector over `store`.
    pub fn new(store: K) -> Self {
        KeyStoreProtector { store }
    }

    fn keys(&self, create: bool) -> io::Result<KeyPair> {
        let master = match self.store.get()? {
            Some(k) if k.len() == 32 => k,
            Some(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, "bad key")),
            None if create => {
                let k = fsutil::random_bytes(32)?;
                self.store.set(&k)?;
                Zeroizing::new(k)
            }
            None => return Err(io::Error::new(io::ErrorKind::NotFound, "no key")),
        };
        let derive = |label: &[u8]| -> io::Result<Zeroizing<Vec<u8>>> {
            let mut m = <HmacSha as KeyInit>::new_from_slice(&master)
                .map_err(|_| io::Error::other("key"))?;
            m.update(label);
            Ok(Zeroizing::new(m.finalize().into_bytes().to_vec()))
        };
        Ok((
            derive(b"vaultwarden-mcp-broker enc")?,
            derive(b"vaultwarden-mcp-broker mac")?,
        ))
    }
}

impl<K: KeyStore> Protector for KeyStoreProtector<K> {
    fn protect(&self, plain: &[u8]) -> io::Result<Vec<u8>> {
        let (enc, mac) = self.keys(true)?;
        let iv = fsutil::random_bytes(16)?;
        let mut buf = Zeroizing::new(vec![0u8; plain.len() + 16]);
        buf[..plain.len()].copy_from_slice(plain);
        let ct = cbc::Encryptor::<Aes256>::new_from_slices(&enc, &iv)
            .map_err(|_| io::Error::other("key"))?
            .encrypt_padded::<Pkcs7>(&mut buf, plain.len())
            .map_err(|_| io::Error::other("padding"))?
            .to_vec();
        let mut m =
            <HmacSha as KeyInit>::new_from_slice(&mac).map_err(|_| io::Error::other("key"))?;
        m.update(&iv);
        m.update(&ct);
        let tag = m.finalize().into_bytes();
        let mut out = iv;
        out.extend_from_slice(&ct);
        out.extend_from_slice(&tag);
        Ok(out)
    }

    fn unprotect(&self, blob: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "damaged data");
        if blob.len() < 16 + 16 + 32 || !(blob.len() - 48).is_multiple_of(16) {
            return Err(bad());
        }
        let (enc, mac) = self.keys(false)?;
        let (iv, rest) = blob.split_at(16);
        let (ct, tag) = rest.split_at(rest.len() - 32);
        let mut m =
            <HmacSha as KeyInit>::new_from_slice(&mac).map_err(|_| io::Error::other("key"))?;
        m.update(iv);
        m.update(ct);
        m.verify_slice(tag).map_err(|_| bad())?;
        let mut buf = Zeroizing::new(ct.to_vec());
        let n = cbc::Decryptor::<Aes256>::new_from_slices(&enc, iv)
            .map_err(|_| io::Error::other("key"))?
            .decrypt_padded::<Pkcs7>(&mut buf)
            .map_err(|_| bad())?
            .len();
        buf.truncate(n);
        Ok(buf)
    }

    fn forget(&self) {
        self.store.delete();
    }
}

/// The protector of this platform.
#[must_use]
pub fn platform_protector(entropy_path: &std::path::Path) -> Box<dyn Protector> {
    #[cfg(windows)]
    {
        Box::new(DpapiProtector::new(entropy_path))
    }
    #[cfg(unix)]
    {
        let _ = entropy_path;
        Box::new(KeyStoreProtector::new(OsKeyStore))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystore_roundtrip_and_tamper() {
        let p = KeyStoreProtector::new(MemKeyStore::default());
        let blob = p.protect(b"session-json").unwrap();
        assert_eq!(&**p.unprotect(&blob).unwrap(), b"session-json");
        let mut t = blob.clone();
        t[20] ^= 1;
        assert!(p.unprotect(&t).is_err());
        assert!(p.unprotect(&blob[..blob.len() - 1]).is_err());
        let other = KeyStoreProtector::new(MemKeyStore::default());
        let _ = other.protect(b"x").unwrap();
        assert!(other.unprotect(&blob).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip() {
        let dir = engine::testkit::tmp_dir();
        let p = DpapiProtector::new(dir.join("e.bin"));
        let blob = p.protect(b"secret-key-material").unwrap();
        assert!(!blob.windows(6).any(|w| w == b"secret"));
        assert_eq!(&**p.unprotect(&blob).unwrap(), b"secret-key-material");
        // other entropy fails
        std::fs::write(dir.join("e.bin"), [7u8; 32]).unwrap();
        assert!(p.unprotect(&blob).is_err());
    }
}
