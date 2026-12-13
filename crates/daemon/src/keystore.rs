//! Where the 32-byte key behind the stored session lives on macOS and Linux (the part of [`crate::protector`] that
//! talks to the operating system).
//!
//! The choice is made once per process, in this order:
//!
//! 1. macOS: the login Keychain.
//! 2. Linux: the Secret Service (GNOME Keyring, KWallet) when a D-Bus session exists and the service answers.
//! 3. Linux: the kernel keyring of the user (`keyctl`, `@u`), for sessions without D-Bus (SSH, a server). The key
//!    stays in kernel memory, lives until the user's last process ends or the retention period runs out, and never
//!    reaches a disk. A reboot or a full logout loses it: the vault must be unlocked again.
//! 4. Otherwise memory of the daemon: the stored session survives a lock, not a restart of the daemon. The daemon
//!    says so in the audit trail and in the status.
//!
//! Every call into a system service runs on a thread of its own and is given a time limit: the Secret Service may
//! show an unlock dialog nobody answers, the Keychain may wait for a window that never opens, and `zbus` must not
//! be driven from a Tokio worker thread.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use zeroize::Zeroizing;

use crate::protector::{KeyStore, Purpose};

/// Name of the service in the keychains and in the description of the kernel key.
const SERVICE: &str = "vaultwarden-mcp-broker";
/// How long the first look at a store may take (it can wait for an unlock dialog).
const PROBE_WAIT: Duration = Duration::from_secs(8);
/// How long one read or write may take.
const OP_WAIT: Duration = Duration::from_secs(15);
/// The development switch that chooses the store: `memory` (the default of a development build), `file` (a file
/// next to the data, survives a restart of the daemon), `kernel` (Linux), `system` (the real choice of a release).
pub const ENV_KEY_STORE: &str = "VW_MCP_BROKER_KEY_STORE";

/// Where the keys are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// The macOS login Keychain.
    Keychain,
    /// The Secret Service of the desktop session (Linux).
    SecretService,
    /// The kernel keyring of the user (Linux).
    KernelKeyring,
    /// Memory of the daemon: the key does not survive a restart.
    Memory,
    /// Files next to the data (a development build and tests only).
    File,
}

impl Backend {
    /// A short name for the audit trail and the status.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Backend::Keychain => "keychain",
            Backend::SecretService => "secret-service",
            Backend::KernelKeyring => "kernel-keyring",
            Backend::Memory => "memory",
            Backend::File => "file",
        }
    }

    /// The key outlives a restart of the daemon.
    #[must_use]
    pub fn survives_restart(self) -> bool {
        !matches!(self, Backend::Memory)
    }
}

static CHOSEN: OnceLock<Backend> = OnceLock::new();

/// The store this process uses (decided at the first call, after a short look at the system).
#[must_use]
pub fn backend() -> Backend {
    *CHOSEN.get_or_init(choose)
}

fn choose() -> Backend {
    // A development build and the tests keep the keys in memory unless told otherwise: the real Keychain or Secret
    // Service may ask the person at the screen, and a test must not touch the keys of the user who runs it.
    if crate::DEV_ENV {
        return match std::env::var(ENV_KEY_STORE).as_deref() {
            Ok("file") => Backend::File,
            #[cfg(target_os = "linux")]
            Ok("kernel") => Backend::KernelKeyring,
            Ok("system") => detect(),
            _ => Backend::Memory,
        };
    }
    detect()
}

#[cfg(target_os = "macos")]
fn detect() -> Backend {
    // `get` on a missing entry is an answer; a refusal or a time-out means that this session cannot use the Keychain
    match with_timeout(PROBE_WAIT, || ring_get("probe")) {
        Ok(_) => Backend::Keychain,
        Err(_) => Backend::Memory,
    }
}

#[cfg(target_os = "linux")]
fn detect() -> Backend {
    if session_bus_present() && with_timeout(PROBE_WAIT, || ring_get("probe")).is_ok() {
        return Backend::SecretService;
    }
    if with_timeout(PROBE_WAIT, kernel::probe).is_ok() {
        return Backend::KernelKeyring;
    }
    Backend::Memory
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn detect() -> Backend {
    Backend::Memory
}

/// A D-Bus session bus is reachable: the address is in the environment, or the socket of the user's runtime
/// directory exists (where `systemd --user` puts it).
#[cfg(target_os = "linux")]
fn session_bus_present() -> bool {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty()) {
        return true;
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .is_some_and(|d| std::path::Path::new(&d).join("bus").exists())
}

/// Runs `f` on a thread of its own (outside any Tokio runtime) and waits at most `limit`. A call that does not
/// return leaves its thread behind until the system service answers; the caller gets an error.
fn with_timeout<T, F>(limit: Duration, f: F) -> io::Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> io::Result<T> + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("key-store".into())
        .spawn(move || {
            let _ = tx.send(f());
        })?;
    match rx.recv_timeout(limit) {
        Ok(r) => r,
        Err(mpsc::RecvTimeoutError::Timeout) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the system key store did not answer in time",
        )),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(io::Error::other("the system key store call failed"))
        }
    }
}

// ---------- Keychain and Secret Service through `keyring` ----------

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn entry(account: &str) -> io::Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, account).map_err(io::Error::other)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn ring_get(account: &str) -> io::Result<Option<Vec<u8>>> {
    match entry(account)?.get_secret() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(io::Error::other(e)),
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn ring_set(account: &str, key: &[u8]) -> io::Result<()> {
    entry(account)?.set_secret(key).map_err(io::Error::other)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn ring_delete(account: &str) {
    if let Ok(e) = entry(account) {
        let _ = e.delete_credential();
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn ring_get(_: &str) -> io::Result<Option<Vec<u8>>> {
    Err(io::Error::other("no system key store"))
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn ring_set(_: &str, _: &[u8]) -> io::Result<()> {
    Err(io::Error::other("no system key store"))
}
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn ring_delete(_: &str) {}

// ---------- the kernel keyring (Linux) ----------

#[cfg(target_os = "linux")]
mod kernel {
    use std::io;

    use linux_keyutils::{KeyError, KeyPermissionsBuilder, KeyRing, KeyRingIdentifier, Permission};

    fn describe(account: &str) -> String {
        format!("{}:{account}", super::SERVICE)
    }

    fn err(e: KeyError) -> io::Error {
        io::Error::other(format!("kernel keyring: {e}"))
    }

    fn ring() -> io::Result<KeyRing> {
        KeyRing::from_special_id(KeyRingIdentifier::User, true).map_err(err)
    }

    /// The user keyring exists, accepts a key and gives it back.
    pub fn probe() -> io::Result<()> {
        let r = ring()?;
        let key = r
            .add_key("vaultwarden-mcp-broker:probe", b"probe")
            .map_err(err)?;
        let back = key.read_to_vec().map_err(err)?;
        let _ = key.invalidate();
        if back == b"probe" {
            Ok(())
        } else {
            Err(io::Error::other("kernel keyring: a key reads back wrong"))
        }
    }

    pub fn get(account: &str) -> io::Result<Option<Vec<u8>>> {
        match ring()?.search(&describe(account)) {
            Ok(key) => match key.read_to_vec() {
                Ok(v) => Ok(Some(v)),
                Err(KeyError::KeyDoesNotExist | KeyError::KeyExpired | KeyError::KeyRevoked) => {
                    Ok(None)
                }
                Err(e) => Err(err(e)),
            },
            Err(KeyError::KeyDoesNotExist | KeyError::KeyExpired | KeyError::KeyRevoked) => {
                Ok(None)
            }
            Err(e) => Err(err(e)),
        }
    }

    pub fn set(account: &str, key: &[u8]) -> io::Result<()> {
        let k = ring()?.add_key(&describe(account), key).map_err(err)?;
        // owner and possessor only: no group, no world
        let perms = KeyPermissionsBuilder::builder()
            .posessor(Permission::ALL)
            .user(Permission::ALL)
            .group(Permission::empty())
            .world(Permission::empty())
            .build();
        k.set_perms(perms).map_err(err)
    }

    pub fn expire_after(account: &str, ttl: std::time::Duration) -> io::Result<()> {
        let key = ring()?.search(&describe(account)).map_err(err)?;
        let secs = usize::try_from(ttl.as_secs().max(1)).unwrap_or(usize::MAX);
        key.set_timeout(secs).map_err(err)
    }

    pub fn delete(account: &str) {
        if let Ok(r) = ring()
            && let Ok(key) = r.search(&describe(account))
        {
            let _ = key.invalidate();
        }
    }
}

// ---------- memory and files ----------

type KeyMap = BTreeMap<String, Zeroizing<Vec<u8>>>;

fn memory() -> &'static Mutex<KeyMap> {
    static MEM: OnceLock<Mutex<KeyMap>> = OnceLock::new();
    MEM.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn account_of(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::Session => "session-key",
        Purpose::Integrity => "integrity-key",
    }
}

/// The key store of the operating system for one purpose.
#[derive(Clone, Debug)]
pub struct OsKeyStore {
    account: &'static str,
    /// Where the `file` store keeps the key (a development build and tests).
    file: PathBuf,
}

impl OsKeyStore {
    /// The key of the `memory` store: the purpose and the place of the data, so that two daemons of one process
    /// (tests) do not share a key.
    fn memory_key(&self) -> String {
        format!("{}|{}", self.account, self.file.display())
    }

    /// The store for `purpose`. `file` is used by the development switch `VW_MCP_BROKER_KEY_STORE=file` only.
    #[must_use]
    pub fn new(purpose: Purpose, file: impl Into<PathBuf>) -> Self {
        OsKeyStore {
            account: account_of(purpose),
            file: file.into(),
        }
    }
}

impl KeyStore for OsKeyStore {
    fn get(&self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        let account = self.account;
        let found = match backend() {
            Backend::Memory => memory()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&self.memory_key())
                .map(|k| k.to_vec()),
            Backend::File => match std::fs::read(&self.file) {
                Ok(v) => Some(v),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            },
            Backend::Keychain | Backend::SecretService => {
                with_timeout(OP_WAIT, move || ring_get(account))?
            }
            #[cfg(target_os = "linux")]
            Backend::KernelKeyring => with_timeout(OP_WAIT, move || kernel::get(account))?,
            #[cfg(not(target_os = "linux"))]
            Backend::KernelKeyring => None,
        };
        Ok(found.map(Zeroizing::new))
    }

    fn set(&self, key: &[u8]) -> io::Result<()> {
        let account = self.account;
        let key = Zeroizing::new(key.to_vec());
        match backend() {
            Backend::Memory => {
                memory()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(self.memory_key(), key);
                Ok(())
            }
            Backend::File => crate::fsutil::write_private(&self.file, &key),
            Backend::Keychain | Backend::SecretService => {
                with_timeout(OP_WAIT, move || ring_set(account, &key))
            }
            #[cfg(target_os = "linux")]
            Backend::KernelKeyring => with_timeout(OP_WAIT, move || kernel::set(account, &key)),
            #[cfg(not(target_os = "linux"))]
            Backend::KernelKeyring => Err(io::Error::other("no kernel keyring")),
        }
    }

    fn expire_after(&self, ttl: Duration) {
        #[cfg(target_os = "linux")]
        if backend() == Backend::KernelKeyring {
            let account = self.account;
            let _ = with_timeout(OP_WAIT, move || kernel::expire_after(account, ttl));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = ttl;
    }

    fn delete(&self) {
        let account = self.account;
        match backend() {
            Backend::Memory => {
                memory()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&self.memory_key());
            }
            Backend::File => {
                let _ = crate::fsutil::wipe_and_remove(&self.file);
            }
            Backend::Keychain | Backend::SecretService => {
                let _ = with_timeout(OP_WAIT, move || {
                    ring_delete(account);
                    Ok(())
                });
            }
            #[cfg(target_os = "linux")]
            Backend::KernelKeyring => {
                let _ = with_timeout(OP_WAIT, move || {
                    kernel::delete(account);
                    Ok(())
                });
            }
            #[cfg(not(target_os = "linux"))]
            Backend::KernelKeyring => {}
        }
    }
}

/// Removes the keys of both purposes from the store (`uninstall --purge`).
pub fn forget_all(session_file: impl Into<PathBuf>, integrity_file: impl Into<PathBuf>) {
    OsKeyStore::new(Purpose::Session, session_file).delete();
    OsKeyStore::new(Purpose::Integrity, integrity_file).delete();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_does_not_return_times_out() {
        let r: io::Result<()> = with_timeout(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_millis(400));
            Ok(())
        });
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_call_runs_outside_the_runtime_of_the_caller() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let inside = rt.block_on(async {
            with_timeout(Duration::from_secs(5), || {
                Ok(tokio::runtime::Handle::try_current().is_err())
            })
            .unwrap()
        });
        assert!(inside, "the call must not see the runtime of its caller");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_kernel_keyring_keeps_a_key_and_forgets_it() {
        if kernel::probe().is_err() {
            eprintln!("skipped: this machine has no usable kernel keyring");
            return;
        }
        let account = "test-kernel-keyring-roundtrip";
        kernel::delete(account);
        assert_eq!(kernel::get(account).unwrap(), None);
        kernel::set(account, &[7u8; 32]).unwrap();
        assert_eq!(kernel::get(account).unwrap(), Some(vec![7u8; 32]));
        // a second `set` replaces the key
        kernel::set(account, &[9u8; 32]).unwrap();
        assert_eq!(kernel::get(account).unwrap(), Some(vec![9u8; 32]));
        kernel::expire_after(account, Duration::from_secs(3600)).unwrap();
        assert_eq!(kernel::get(account).unwrap(), Some(vec![9u8; 32]));
        kernel::delete(account);
        assert_eq!(kernel::get(account).unwrap(), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_kernel_key_expires_with_its_period() {
        if kernel::probe().is_err() {
            eprintln!("skipped: this machine has no usable kernel keyring");
            return;
        }
        let account = "test-kernel-keyring-expiry";
        kernel::set(account, &[1u8; 32]).unwrap();
        kernel::expire_after(account, Duration::from_secs(1)).unwrap();
        std::thread::sleep(Duration::from_millis(2200));
        assert_eq!(kernel::get(account).unwrap(), None);
    }

    /// The real Keychain or Secret Service. Run by hand in a desktop session:
    /// `cargo test -p daemon --lib keystore -- --ignored`.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    #[ignore = "uses the real Keychain or Secret Service of the desktop session"]
    fn the_system_store_keeps_a_key_and_forgets_it() {
        let account = "test-system-store-roundtrip";
        ring_delete(account);
        assert_eq!(ring_get(account).unwrap(), None);
        ring_set(account, &[5u8; 32]).unwrap();
        assert_eq!(ring_get(account).unwrap(), Some(vec![5u8; 32]));
        ring_delete(account);
        assert_eq!(ring_get(account).unwrap(), None);
    }
}
