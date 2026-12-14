//! A check that `settings.json` and `decisions.json` were not changed behind the daemon's back.
//!
//! Every write of the daemon records an HMAC-SHA256 of the file in `integrity.json`; the key lives in
//! `integrity.key`, protected by the operating system (Windows: DPAPI with an entropy file of its own). At start
//! the files are compared with the recorded checksums. A mismatch, a file that appeared without a record, or a
//! lost key means the files were edited outside the daemon: the settings go back to the safe defaults, the
//! "always" decisions are dropped, and the window shows a notice.
//!
//! This is a detector of a crude edit or of corruption, not a defence against an agent: code that runs as the
//! same user can read the key as well and write a matching checksum. The check is meant to make a careless
//! edit visible (an agent that turns `ask_on_first_use` off in the file and restarts the daemon), nothing more.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::fsutil;
use crate::paths::Paths;
use crate::protector::Protector;

type HmacSha = Hmac<Sha256>;

/// What the check found out about one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The file matches its record (or there is no file and nothing is recorded).
    Fine,
    /// The file differs from its record, appeared without one, or the record cannot be trusted.
    Tampered,
}

#[derive(Default, Serialize, Deserialize)]
struct Record {
    version: u32,
    macs: BTreeMap<String, String>,
}

/// The checksums of the files and their key.
pub struct Integrity {
    record_path: PathBuf,
    key: Option<Zeroizing<Vec<u8>>>,
    /// The key or the record was missing or unreadable although the other one exists.
    untrusted: bool,
    rec: Mutex<Record>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Integrity {
    /// Opens the check for the data directory. A fresh directory (neither key nor record) is initialised; a
    /// directory with only one of the two is `untrusted`: every file counts as changed. `protector` seals the
    /// key (`None`: the key is kept in a file readable by the owner only).
    #[must_use]
    pub fn open(paths: &Paths, protector: Option<Box<dyn Protector>>) -> Self {
        let key_path = paths.dir.join("integrity.key");
        let record_path = paths.dir.join("integrity.json");
        let key_blob = std::fs::read(&key_path).ok();
        let record: Option<Record> = std::fs::read(&record_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let unseal = |blob: &[u8]| -> Option<Zeroizing<Vec<u8>>> {
            let k = match &protector {
                Some(p) => p.unprotect(blob).ok()?,
                None => Zeroizing::new(blob.to_vec()),
            };
            (k.len() == 32).then_some(k)
        };
        let seal = |key: &[u8]| -> Option<Vec<u8>> {
            match &protector {
                Some(p) => p.protect(key).ok(),
                None => Some(key.to_vec()),
            }
        };
        let fresh = || -> Option<Zeroizing<Vec<u8>>> {
            let k = fsutil::random_bytes(32).ok().map(Zeroizing::new)?;
            let blob = seal(&k)?;
            fsutil::write_private(&key_path, &blob).ok()?;
            Some(k)
        };
        let (key, rec, untrusted) = match (key_blob, record) {
            (Some(blob), Some(rec)) => match unseal(&blob) {
                Some(k) => (Some(k), rec, false),
                // the key cannot be read (another user, a lost entropy file): a new one, and nothing is trusted
                None => (fresh(), Record::default(), true),
            },
            // first start, or a version that did not keep checksums: what is there is taken as it is
            (None, None) => (fresh(), Record::default(), false),
            // one of the two is gone: whoever removed it wanted the files to go unchecked
            _ => (fresh(), Record::default(), true),
        };
        Integrity {
            record_path,
            key,
            untrusted,
            rec: Mutex::new(rec),
        }
    }

    fn mac(&self, name: &str, content: &[u8]) -> Option<String> {
        let key = self.key.as_ref()?;
        let mut m = <HmacSha as KeyInit>::new_from_slice(key).ok()?;
        m.update(name.as_bytes());
        m.update(&[0]);
        m.update(content);
        Some(hex(&m.finalize().into_bytes()))
    }

    /// Compares a file with its record. `content` is `None` when the file does not exist.
    #[must_use]
    pub fn check(&self, name: &str, content: Option<&[u8]>) -> Verdict {
        let rec = self.rec.lock().unwrap_or_else(PoisonError::into_inner);
        let recorded = rec.macs.get(name);
        let Some(content) = content else {
            // a deleted file only brings the defaults back
            return Verdict::Fine;
        };
        if self.untrusted {
            return Verdict::Tampered;
        }
        // a brand new directory: nothing is recorded yet, the file is taken as it is and recorded by `record`
        let Some(recorded) = recorded else {
            return if rec.macs.is_empty() {
                Verdict::Fine
            } else {
                Verdict::Tampered
            };
        };
        match self.mac(name, content) {
            Some(m) if constant_eq(m.as_bytes(), recorded.as_bytes()) => Verdict::Fine,
            _ => Verdict::Tampered,
        }
    }

    /// Whether a checksum of this very content is on record: the daemon wrote it (the key is not guessable and
    /// a record that was removed cannot be made up). Unlike [`Integrity::check`] a file without a record is `false`.
    #[must_use]
    pub fn is_recorded(&self, name: &str, content: &[u8]) -> bool {
        if self.untrusted {
            return false;
        }
        let rec = self.rec.lock().unwrap_or_else(PoisonError::into_inner);
        let (Some(recorded), Some(m)) = (rec.macs.get(name), self.mac(name, content)) else {
            return false;
        };
        constant_eq(m.as_bytes(), recorded.as_bytes())
    }

    /// Records the checksum of a file the daemon has just written.
    pub fn record(&self, name: &str, content: &[u8]) {
        let Some(m) = self.mac(name, content) else {
            return;
        };
        let mut rec = self.rec.lock().unwrap_or_else(PoisonError::into_inner);
        rec.version = 1;
        rec.macs.insert(name.to_string(), m);
        if let Ok(b) = serde_json::to_vec(&*rec) {
            let _ = fsutil::write_private(&self.record_path, &b);
        }
    }
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Id;
    impl Protector for Id {
        fn protect(&self, plain: &[u8]) -> std::io::Result<Vec<u8>> {
            Ok(plain.iter().map(|b| b ^ 0x5a).collect())
        }
        fn unprotect(&self, blob: &[u8]) -> std::io::Result<Zeroizing<Vec<u8>>> {
            Ok(Zeroizing::new(blob.iter().map(|b| b ^ 0x5a).collect()))
        }
    }

    fn open(dir: &std::path::Path) -> Integrity {
        Integrity::open(&Paths::new(dir), Some(Box::new(Id)))
    }

    #[test]
    fn recorded_file_is_fine_and_an_edit_is_caught() {
        let dir = engine::testkit::tmp_dir();
        let i = open(dir.path());
        assert_eq!(
            i.check("settings.json", Some(b"{}")),
            Verdict::Fine,
            "a new directory takes the file as it is"
        );
        i.record("settings.json", b"{\"a\":1}");
        let again = open(dir.path());
        assert_eq!(
            again.check("settings.json", Some(b"{\"a\":1}")),
            Verdict::Fine
        );
        assert_eq!(
            again.check("settings.json", Some(b"{\"a\":2}")),
            Verdict::Tampered
        );
        assert_eq!(again.check("settings.json", None), Verdict::Fine);
    }

    #[test]
    fn a_file_without_a_record_is_caught_once_others_are_recorded() {
        let dir = engine::testkit::tmp_dir();
        let i = open(dir.path());
        i.record("settings.json", b"s");
        let again = open(dir.path());
        assert_eq!(
            again.check("decisions.json", Some(b"{}")),
            Verdict::Tampered
        );
    }

    #[test]
    fn a_missing_record_or_key_makes_everything_untrusted() {
        let dir = engine::testkit::tmp_dir();
        let i = open(dir.path());
        i.record("settings.json", b"s");
        std::fs::remove_file(dir.join("integrity.json")).unwrap();
        assert_eq!(
            open(dir.path()).check("settings.json", Some(b"s")),
            Verdict::Tampered
        );
        let dir2 = engine::testkit::tmp_dir();
        let i = open(dir2.path());
        i.record("settings.json", b"s");
        std::fs::remove_file(dir2.join("integrity.key")).unwrap();
        assert_eq!(
            open(dir2.path()).check("settings.json", Some(b"s")),
            Verdict::Tampered
        );
    }

    #[test]
    fn a_key_of_another_user_cannot_verify() {
        let dir = engine::testkit::tmp_dir();
        let i = open(dir.path());
        i.record("settings.json", b"s");
        // a key that does not unseal (a protector that refuses)
        struct No;
        impl Protector for No {
            fn protect(&self, p: &[u8]) -> std::io::Result<Vec<u8>> {
                Ok(p.to_vec())
            }
            fn unprotect(&self, _: &[u8]) -> std::io::Result<Zeroizing<Vec<u8>>> {
                Err(std::io::Error::other("other user"))
            }
        }
        let other = Integrity::open(&Paths::new(dir.path()), Some(Box::new(No)));
        assert_eq!(other.check("settings.json", Some(b"s")), Verdict::Tampered);
    }
}
