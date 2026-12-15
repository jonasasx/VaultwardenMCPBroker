//! Protection of the stored key by the operating system.
//!
//! Windows: DPAPI (`CryptProtectData`), bound to the user account, with 32 random bytes of extra entropy kept in
//! a file next to the blob. macOS and Linux: a random 32-byte key in the system key store (Keychain, Secret
//! Service, kernel keyring, see [`crate::keystore`]), AES-256-CBC plus HMAC-SHA256 (encrypt-then-MAC) over the
//! data. The cipher part is portable and tested everywhere; only the key store glue is platform code.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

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
    /// Encrypts data that stops being needed at `expires`: a protector whose key lives in the system may let the
    /// key go at that moment. The default is [`Protector::protect`].
    ///
    /// # Errors
    /// When the OS refuses.
    fn protect_until(&self, plain: &[u8], expires: SystemTime) -> io::Result<Vec<u8>> {
        let _ = expires;
        self.protect(plain)
    }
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
    /// The key may go after `ttl` (a store with a lifetime of its own; the others keep it until `delete`).
    fn expire_after(&self, ttl: Duration) {
        let _ = ttl;
    }
    /// Deletes the key.
    fn delete(&self);
}

impl<T: KeyStore + ?Sized> KeyStore for Arc<T> {
    fn get(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        (**self).get()
    }
    fn set(&self, key: &[u8]) -> io::Result<()> {
        (**self).set(key)
    }
    fn expire_after(&self, ttl: Duration) {
        (**self).expire_after(ttl);
    }
    fn delete(&self) {
        (**self).delete();
    }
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
    fn protect_until(&self, plain: &[u8], expires: SystemTime) -> io::Result<Vec<u8>> {
        let blob = self.protect(plain)?;
        // the key of a store with a lifetime of its own goes when the data stops being needed
        self.store.expire_after(
            expires
                .duration_since(SystemTime::now())
                .unwrap_or(Duration::from_secs(1)),
        );
        Ok(blob)
    }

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

/// No protection beyond the file's own permissions: the key of the checksums when the system has no store that
/// outlives the daemon. The checksums then detect a stray edit, not an attacker who can read the user's files.
#[cfg(unix)]
struct OwnerOnly;

#[cfg(unix)]
impl Protector for OwnerOnly {
    fn protect(&self, plain: &[u8]) -> io::Result<Vec<u8>> {
        Ok(plain.to_vec())
    }
    fn unprotect(&self, blob: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        Ok(Zeroizing::new(blob.to_vec()))
    }
}

/// Which key a store holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// The key that seals the stored session.
    Session,
    /// The key of the checksums of the state files.
    Integrity,
}

/// Where the key of the stored session lives on this machine and whether it outlives the daemon: the text for the
/// status and the audit trail (`dpapi`, `keychain`, `secret-service`, `kernel-keyring`, `memory`).
#[must_use]
pub fn key_store_info() -> (&'static str, bool) {
    #[cfg(windows)]
    {
        ("dpapi", true)
    }
    #[cfg(unix)]
    {
        let b = crate::keystore::backend();
        (b.label(), b.survives_restart())
    }
}

/// Removes the keys that this platform keeps outside the data directory (Keychain, Secret Service, kernel keyring)
/// for the data directory `dir`: `uninstall --purge`. On Windows the entropy files in `dir` are the whole story.
pub fn forget_platform_keys(dir: &std::path::Path) {
    #[cfg(unix)]
    crate::keystore::forget_all(
        dir.join("session.entropy").with_extension("devkey"),
        dir.join("integrity.entropy").with_extension("devkey"),
    );
    #[cfg(windows)]
    let _ = dir;
}

/// [`key_store_info`] as the `key_store` object of the status.
#[must_use]
pub fn key_store_json() -> serde_json::Value {
    let (kind, survives_restart) = key_store_info();
    serde_json::json!({"kind": kind, "survives_restart": survives_restart})
}

/// The protector of this platform. `entropy_path` names the file next to the data that Windows keeps its entropy
/// in; elsewhere it only locates the store of a development build.
#[must_use]
pub fn platform_protector(entropy_path: &std::path::Path, purpose: Purpose) -> Box<dyn Protector> {
    #[cfg(windows)]
    {
        let _ = purpose;
        Box::new(DpapiProtector::new(entropy_path))
    }
    #[cfg(unix)]
    {
        use crate::keystore::{Backend, OsKeyStore};
        // an integrity key that would be lost at every restart would reset the settings at every start
        if purpose == Purpose::Integrity && crate::keystore::backend() == Backend::Memory {
            return Box::new(OwnerOnly);
        }
        Box::new(KeyStoreProtector::new(OsKeyStore::new(
            purpose,
            entropy_path.with_extension("devkey"),
        )))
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
