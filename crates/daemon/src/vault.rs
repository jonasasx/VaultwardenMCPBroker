//! The vault in the daemon: unlock (with the two-step second factor), the retention of the key, restore after a
//! restart, expiry, lock, and value lookup. The key never leaves memory except as an OS-protected `session.bin`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use engine::ErrorKind;
use engine::lookup::{self, Candidate, ItemMeta, LookupDetail};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use vwclient::{
    Client, Config, Credentials, ItemInfo, ItemRef, ItemType, Secret, TwoFactorAnswer,
    TwoFactorChallenge, TwoFactorPrompt, TwoFactorProvider,
};
use zeroize::Zeroizing;

use crate::audit::AuditLog;
use crate::clock::{Clock, from_unix_secs, unix_secs};
use crate::session_store::{LoadError, SessionStore};
use crate::settings::{Invalid, Policy, SettingsStore, check_email, check_server};

/// Format version of a session packed for another machine.
pub const TRANSFER_VERSION: u32 = 1;
const TRANSFER_KIND: &str = "vaultwarden-mcp-broker-session";
const MAX_TRANSFER: usize = 64 * 1024;

/// A session packed for another machine (the plaintext inside the transport encryption of `send`/`receive`).
#[derive(Serialize, Deserialize)]
struct TransferBlob {
    v: u32,
    kind: String,
    server: String,
    email: String,
    session_b64: String,
    unlocked_at: u64,
    expires_at: Option<u64>,
}

/// What a received session became.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportOutcome {
    /// The end of the retention here, RFC 3339 (`None`: the key stays in memory until the daemon stops).
    pub expires_at: Option<String>,
    /// Set when the key could not be stored and lives in memory only.
    pub warning: Option<String>,
}

const PENDING_TTL: Duration = Duration::from_secs(120);
const STEP_TIMEOUT: Duration = Duration::from_secs(90);
const RESYNC_EVERY: Duration = Duration::from_secs(15 * 60);
const RESYNC_ON_MISS: Duration = Duration::from_secs(30);
const RESTORE_RETRY: Duration = Duration::from_secs(60);

/// How the stored key is brought back after a start, and how long a call waits for it. The defaults are the
/// product's; tests shorten them.
#[derive(Clone, Debug)]
pub struct RestoreTiming {
    /// The longest one attempt (token refresh and sync) may take before it is dropped and tried again.
    pub attempt_timeout: Duration,
    /// Pauses before the next attempts after a transient failure (a network error, a timeout, a 5xx answer);
    /// once they are used up the vault waits for the regular retry of the timer (once a minute).
    pub backoff: Vec<Duration>,
    /// How long a request that needs the vault waits for a restore in progress instead of failing at once.
    pub call_wait: Duration,
    /// How long the start of the daemon waits for the first restore before it serves (the restore goes on).
    pub start_wait: Duration,
}

impl Default for RestoreTiming {
    fn default() -> Self {
        RestoreTiming {
            attempt_timeout: Duration::from_secs(10),
            backoff: [1, 2, 4, 8].map(Duration::from_secs).to_vec(),
            call_wait: Duration::from_secs(15),
            start_wait: Duration::from_secs(3),
        }
    }
}

/// Why the vault is locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LockReason {
    /// Nothing was ever unlocked in this daemon run (and nothing stored).
    NotUnlocked,
    /// The user locked it.
    Manual,
    /// The retention period ended.
    Expired,
    /// The server refused the stored session (master password changed, logged out, token revoked).
    AuthFailed,
    /// Locked after the idle time.
    Idle,
    /// The stored session was damaged or forged.
    Tampered,
    /// The stored session is valid but the server cannot be reached; the daemon retries.
    ServerUnreachable,
    /// The saved sign-in is being checked with the server right now (after a start); a few seconds, no action
    /// is needed.
    Restoring,
}

/// Why an operation failed. Mapped to API codes and agent messages by the callers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultError {
    /// The vault is locked.
    Locked,
    /// No such record or field.
    NotFound,
    /// Several records or fields match.
    Ambiguous,
    /// The server cannot be reached or answered badly.
    Unavailable,
    /// A value could not be decrypted.
    BadResponse,
    /// Wrong master password or second-factor code.
    AuthFailed,
    /// The account needs a second factor the daemon does not support (provider ids).
    TwoFactorUnsupported(Vec<u32>),
    /// The server wants to confirm a new device.
    NewDevice,
    /// A rejected input value.
    Invalid(Invalid),
    /// No unlock waits for a second-factor code (it timed out or never started).
    NoPending,
    /// Local failure (disk, OS).
    Internal(&'static str),
}

/// Why a lookup failed, with what helps the agent to do better: the closest items, the items that share a name,
/// the fields the item has. Names and ids only, never a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupFail {
    /// The class.
    pub error: VaultError,
    /// The exact reason when the class is not enough (`FieldNotFound`, `FieldEmpty`, `FieldAmbiguous`).
    pub reason: Option<ErrorKind>,
    /// The explanation.
    pub detail: Option<Box<LookupDetail>>,
}

impl From<VaultError> for LookupFail {
    fn from(error: VaultError) -> Self {
        LookupFail {
            error,
            reason: None,
            detail: None,
        }
    }
}

impl LookupFail {
    fn not_found(detail: LookupDetail) -> Self {
        LookupFail {
            error: VaultError::NotFound,
            reason: Some(ErrorKind::ItemNotFound),
            detail: Some(Box::new(detail)),
        }
    }

    fn not_found_plain() -> Self {
        LookupFail::from(VaultError::NotFound)
    }

    fn ambiguous(detail: LookupDetail) -> Self {
        LookupFail {
            error: VaultError::Ambiguous,
            reason: Some(ErrorKind::ItemAmbiguous),
            detail: Some(Box::new(detail)),
        }
    }
}

fn is_builtin(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "username" | "password" | "totp" | "notes" | "uri"
    )
}

/// What the lookup keeps of an item of the vault.
fn meta_of(i: &ItemInfo) -> ItemMeta {
    ItemMeta {
        id: i.id.clone(),
        name: i.name.clone(),
        kind: match i.kind {
            ItemType::Login => "login",
            ItemType::Note => "note",
            ItemType::Card => "card",
            ItemType::Identity => "identity",
            ItemType::SshKey => "ssh_key",
            ItemType::Other(_) => "other",
        }
        .into(),
        folder: i.folder.clone(),
        org: i.org_name.clone(),
        fields: i.fields.clone(),
        // origins only: the full URIs (user information, a query) never leave the daemon
        uris: engine::uri_origins(&i.uris),
    }
}

/// A second factor offered to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Factor {
    /// Code from an authenticator application.
    Authenticator,
    /// Code sent by e-mail.
    Email,
}

impl Factor {
    fn id(self) -> TwoFactorProvider {
        match self {
            Factor::Authenticator => TwoFactorProvider::AUTHENTICATOR,
            Factor::Email => TwoFactorProvider::EMAIL,
        }
    }

    /// Parses the API name.
    #[must_use]
    pub fn parse(s: &str) -> Option<Factor> {
        match s {
            "authenticator" => Some(Factor::Authenticator),
            "email" => Some(Factor::Email),
            _ => None,
        }
    }
}

/// Input of the first unlock step.
pub struct UnlockRequest {
    /// Server URL.
    pub server: String,
    /// Account e-mail.
    pub email: String,
    /// Master password; wiped when dropped.
    pub password: Zeroizing<String>,
    /// Chosen retention, days.
    pub retention_days: u32,
}

/// Result of an unlock step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnlockOutcome {
    /// The vault is unlocked.
    Unlocked {
        /// Set when the key could not be stored and lives in memory only.
        warning: Option<String>,
    },
    /// A code is needed.
    TwoFactor {
        /// Offered factors.
        providers: Vec<Factor>,
        /// 1-based number of the attempt.
        attempt: u32,
        /// The previous code was wrong.
        retry: bool,
    },
}

/// Snapshot for the window.
#[derive(Clone, Debug, Serialize)]
pub struct VaultStatus {
    /// Unlocked now.
    pub unlocked: bool,
    /// Why locked.
    pub lock_reason: Option<LockReason>,
    /// When the key expires (RFC 3339), `None` for "until the daemon stops".
    pub expires_at: Option<String>,
    /// Retention chosen at the last unlock.
    pub retention_days: Option<u32>,
    /// The key is not stored on disk.
    pub memory_only: bool,
    /// Server of the unlocked vault.
    pub server: String,
    /// Account of the unlocked vault.
    pub email: String,
    /// A stored key waits for the server to come back.
    pub restore_pending: bool,
}

struct Info {
    server: String,
    email: String,
    unlocked_at: SystemTime,
    expires_at: Option<SystemTime>,
    retention_days: u32,
}

struct Live {
    client: Option<Arc<Client>>,
    info: Option<Info>,
    reason: LockReason,
    last_activity: SystemTime,
    last_sync: SystemTime,
    last_restore_try: SystemTime,
}

/// The result of one restore attempt.
enum Step {
    /// The key is back.
    Restored,
    /// Not reachable now (a network error, a bad status): try again.
    Transient(String),
    /// Decided: restored by somebody else, or locked with a reason that is already set.
    Final,
}

enum UnlockEvent {
    Challenge(TwoFactorChallenge),
    Done(Result<(), vwclient::Error>),
}

struct Pending {
    events: mpsc::UnboundedReceiver<UnlockEvent>,
    answers: mpsc::UnboundedSender<Option<TwoFactorAnswer>>,
    challenge: Option<TwoFactorChallenge>,
    client: Arc<Client>,
    server: String,
    email: String,
    retention_days: u32,
    started: SystemTime,
    attempt: u32,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.task.abort();
        let _ = self.answers.send(None);
    }
}

/// The vault service.
pub struct Vault {
    clock: Arc<dyn Clock>,
    settings: Arc<SettingsStore>,
    policy: Policy,
    store: SessionStore,
    audit: Arc<AuditLog>,
    live: RwLock<Live>,
    pending: tokio::sync::Mutex<Option<Pending>>,
    epoch: AtomicU64,
    hold_lock: Mutex<()>,
    /// `true` while a restore after a start is in progress; calls wait on it.
    restoring: tokio::sync::watch::Sender<bool>,
    timing: Mutex<RestoreTiming>,
}

fn map_err(e: &vwclient::Error) -> VaultError {
    use vwclient::Error as E;
    match e {
        E::Locked | E::NotSynced => VaultError::Locked,
        E::NotFound => VaultError::NotFound,
        E::Ambiguous => VaultError::Ambiguous,
        E::AuthFailed | E::BadSession | E::Prompt(_) => VaultError::AuthFailed,
        E::TwoFactorRequired { providers } => {
            VaultError::TwoFactorUnsupported(providers.iter().map(|p| p.0).collect())
        }
        E::NewDeviceVerification => VaultError::NewDevice,
        E::Server(_) => VaultError::Unavailable,
        E::Decrypt(_) => VaultError::BadResponse,
        E::Config(_) => VaultError::Invalid(Invalid {
            field: "server",
            message: i18n::t!("daemon.settings.serverInvalid"),
        }),
        E::WeakKdf => VaultError::Invalid(Invalid {
            field: "server",
            message: i18n::t!("daemon.vault.weakKdf"),
        }),
        _ => VaultError::Internal("unsupported"),
    }
}

impl Vault {
    /// Creates the service; nothing is unlocked until [`Vault::restore`] or an unlock.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        settings: Arc<SettingsStore>,
        policy: Policy,
        store: SessionStore,
        audit: Arc<AuditLog>,
    ) -> Arc<Vault> {
        let now = clock.now();
        Arc::new(Vault {
            clock,
            settings,
            policy,
            store,
            audit,
            live: RwLock::new(Live {
                client: None,
                info: None,
                reason: LockReason::NotUnlocked,
                last_activity: now,
                last_sync: now,
                last_restore_try: now,
            }),
            pending: tokio::sync::Mutex::new(None),
            epoch: AtomicU64::new(0),
            hold_lock: Mutex::new(()),
            restoring: tokio::sync::watch::channel(false).0,
            timing: Mutex::new(RestoreTiming::default()),
        })
    }

    fn live_r(&self) -> std::sync::RwLockReadGuard<'_, Live> {
        self.live.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn live_w(&self) -> std::sync::RwLockWriteGuard<'_, Live> {
        self.live.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn vault_event(&self, note: &str) {
        self.audit
            .daemon_event("vault", &[("note", serde_json::json!(note))]);
    }

    /// Snapshot of the state.
    #[must_use]
    pub fn status(&self) -> VaultStatus {
        let l = self.live_r();
        match (&l.client, &l.info) {
            (Some(_), Some(i)) => VaultStatus {
                unlocked: true,
                lock_reason: None,
                expires_at: i.expires_at.map(crate::clock::rfc3339),
                retention_days: Some(i.retention_days),
                memory_only: i.expires_at.is_none(),
                server: i.server.clone(),
                email: i.email.clone(),
                restore_pending: false,
            },
            _ => {
                let s = self.settings.get();
                VaultStatus {
                    unlocked: false,
                    lock_reason: Some(l.reason),
                    expires_at: None,
                    retention_days: None,
                    memory_only: false,
                    server: s.server,
                    email: s.email,
                    restore_pending: matches!(
                        l.reason,
                        LockReason::ServerUnreachable | LockReason::Restoring
                    ),
                }
            }
        }
    }

    /// Whether the vault is unlocked (expiry is enforced first).
    #[must_use]
    pub fn is_unlocked(&self) -> bool {
        self.enforce_expiry();
        self.live_r().client.is_some()
    }

    /// Records activity for the idle timer.
    pub fn touch(&self) {
        self.live_w().last_activity = self.clock.now();
    }

    fn enforce_expiry(&self) {
        let now = self.clock.now();
        let expired = {
            let l = self.live_r();
            l.client.is_some()
                && l.info
                    .as_ref()
                    .and_then(|i| i.expires_at)
                    .is_some_and(|e| now >= e)
        };
        if expired {
            self.lock(LockReason::Expired);
        }
    }

    /// Wipes the key in memory and on disk.
    pub fn lock(&self, reason: LockReason) {
        let _g = self
            .hold_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.restoring.send_replace(false);
        let old = {
            let mut l = self.live_w();
            l.info = None;
            l.reason = reason;
            l.client.take()
        };
        if let Some(c) = old {
            c.lock();
        }
        if reason != LockReason::ServerUnreachable {
            self.store.wipe();
        }
        self.vault_event(match reason {
            LockReason::Manual => "lock",
            LockReason::Expired => "expired",
            LockReason::AuthFailed => "auth_failed",
            LockReason::Idle => "idle_lock",
            LockReason::Tampered => "tampered",
            LockReason::ServerUnreachable => "server_unreachable",
            LockReason::Restoring => "restoring",
            LockReason::NotUnlocked => "locked",
        });
    }

    /// Wipes memory only and keeps `session.bin` (orderly stop of the daemon).
    pub fn shutdown(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.restoring.send_replace(false);
        let old = {
            let mut l = self.live_w();
            l.info = None;
            l.reason = LockReason::NotUnlocked;
            l.client.take()
        };
        if let Some(c) = old {
            c.lock();
        }
    }

    fn new_client(&self, server: &str) -> Result<Arc<Client>, VaultError> {
        let device_id = {
            // one read-modify-write at a time: a stale copy must not undo a change of the approval mode
            let _txn = self.settings.txn();
            let mut s = self.settings.get();
            if s.device_id.is_empty() {
                s.device_id = crate::fsutil::random_hex(16)
                    .map(|h| {
                        format!(
                            "{}-{}-4{}-8{}-{}",
                            &h[0..8],
                            &h[8..12],
                            &h[13..16],
                            &h[17..20],
                            &h[20..32]
                        )
                    })
                    .map_err(|_| VaultError::Internal("random"))?;
                let _ = self.settings.set(s.clone());
            }
            s.device_id
        };
        let mut cfg = Config::new(server.trim());
        cfg.timeout = Duration::from_secs(30);
        cfg.device_id = Some(device_id);
        cfg.device_name = "vaultwarden-mcp-broker".into();
        // a server that announces a cheap key derivation is refused unless the administrator allows it
        cfg.allow_weak_kdf = self.policy.allow_weak_kdf;
        Client::new(cfg).map(Arc::new).map_err(|e| map_err(&e))
    }

    /// Asks the server what it is, with no login and no secret (the connection form checks the address before
    /// the password is sent).
    ///
    /// # Errors
    /// [`VaultError::Invalid`] for an address that is not allowed, [`VaultError::Unavailable`] when the server
    /// does not answer.
    pub async fn probe_server(&self, server: &str) -> Result<vwclient::Probe, VaultError> {
        if let Err(message) = check_server(server) {
            return Err(VaultError::Invalid(Invalid {
                field: "server",
                message,
            }));
        }
        let client = self.new_client(server)?;
        match tokio::time::timeout(Duration::from_secs(20), client.probe()).await {
            Ok(Ok(p)) => Ok(p),
            _ => Err(VaultError::Unavailable),
        }
    }

    // ------------------------------------------------------------ unlock

    /// First step: the password. May ask for a second factor.
    ///
    /// # Errors
    /// See [`VaultError`].
    pub async fn begin_unlock(&self, req: UnlockRequest) -> Result<UnlockOutcome, VaultError> {
        if let Err(message) = check_server(&req.server) {
            return Err(VaultError::Invalid(Invalid {
                field: "server",
                message,
            }));
        }
        if let Err(message) = check_email(&req.email) {
            return Err(VaultError::Invalid(Invalid {
                field: "email",
                message,
            }));
        }
        if !self.policy.allows(req.retention_days) {
            return Err(VaultError::Invalid(Invalid {
                field: "retention_days",
                message: i18n::t!(
                    "daemon.vault.retentionMax",
                    count = self.policy.max_retention_days
                ),
            }));
        }
        if req.password.is_empty() {
            return Err(VaultError::AuthFailed);
        }
        let client = self.new_client(&req.server)?;
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let (ans_tx, ans_rx) = mpsc::unbounded_channel::<Option<TwoFactorAnswer>>();
        let ans_rx = Arc::new(tokio::sync::Mutex::new(ans_rx));
        let prompt = {
            let ev_tx = ev_tx.clone();
            let ans_rx = Arc::clone(&ans_rx);
            TwoFactorPrompt::new(move |ch| {
                let ev_tx = ev_tx.clone();
                let ans_rx = Arc::clone(&ans_rx);
                async move {
                    let _ = ev_tx.send(UnlockEvent::Challenge(ch));
                    match ans_rx.lock().await.recv().await {
                        Some(Some(a)) => Ok(a),
                        _ => Err("cancelled".into()),
                    }
                }
            })
        };
        let creds = Credentials::new(
            req.email.trim(),
            Secret::from_slice(req.password.as_bytes()),
        )
        .with_two_factor(prompt);
        drop(req.password);
        let c2 = Arc::clone(&client);
        let task = tokio::spawn(async move {
            let r = c2.unlock(creds).await;
            let _ = ev_tx.send(UnlockEvent::Done(r));
        });
        let mut slot = self.pending.lock().await;
        *slot = Some(Pending {
            events: ev_rx,
            answers: ans_tx,
            challenge: None,
            client,
            server: req.server.trim().to_string(),
            email: req.email.trim().to_string(),
            retention_days: req.retention_days,
            started: self.clock.now(),
            attempt: 0,
            task,
        });
        self.advance(&mut slot).await
    }

    /// Second step: the code. The password is not needed again.
    ///
    /// # Errors
    /// [`VaultError::NoPending`] when no unlock waits for a code.
    pub async fn continue_unlock(
        &self,
        factor: Factor,
        code: Zeroizing<String>,
    ) -> Result<UnlockOutcome, VaultError> {
        let mut slot = self.pending.lock().await;
        let ok = slot.as_ref().is_some_and(|p| {
            p.challenge.is_some()
                && self
                    .clock
                    .now()
                    .duration_since(p.started)
                    .unwrap_or_default()
                    < PENDING_TTL
        });
        if !ok {
            *slot = None;
            return Err(VaultError::NoPending);
        }
        let Some(p) = slot.as_mut() else {
            return Err(VaultError::NoPending);
        };
        let offered = p
            .challenge
            .as_ref()
            .is_some_and(|c| c.providers.contains(&factor.id()));
        if !offered {
            return Err(VaultError::Invalid(Invalid {
                field: "twofactor",
                message: i18n::t!("daemon.vault.twofactorNotEnabled"),
            }));
        }
        p.challenge = None;
        let answer = TwoFactorAnswer {
            provider: factor.id(),
            code: Secret::from_slice(code.trim().as_bytes()),
        };
        drop(code);
        let _ = p.answers.send(Some(answer));
        self.advance(&mut slot).await
    }

    /// Asks the server to e-mail a code (when the user chose the e-mail factor).
    ///
    /// # Errors
    /// [`VaultError::NoPending`] or [`VaultError::Unavailable`].
    pub async fn send_email_code(&self) -> Result<(), VaultError> {
        let ch = {
            let slot = self.pending.lock().await;
            slot.as_ref()
                .and_then(|p| p.challenge.clone())
                .ok_or(VaultError::NoPending)?
        };
        ch.send_email().await.map_err(|e| map_err(&e))
    }

    async fn advance(
        &self,
        slot: &mut tokio::sync::MutexGuard<'_, Option<Pending>>,
    ) -> Result<UnlockOutcome, VaultError> {
        let Some(p) = slot.as_mut() else {
            return Err(VaultError::NoPending);
        };
        let ev = tokio::time::timeout(STEP_TIMEOUT, p.events.recv()).await;
        match ev {
            Ok(Some(UnlockEvent::Challenge(ch))) => {
                p.attempt += 1;
                let providers: Vec<Factor> = [Factor::Authenticator, Factor::Email]
                    .into_iter()
                    .filter(|f| ch.providers.contains(&f.id()))
                    .collect();
                let (attempt, retry) = (p.attempt, p.attempt > 1);
                p.challenge = Some(ch);
                Ok(UnlockOutcome::TwoFactor {
                    providers,
                    attempt,
                    retry,
                })
            }
            Ok(Some(UnlockEvent::Done(Ok(())))) => {
                let Some(p) = slot.take() else {
                    return Err(VaultError::NoPending);
                };
                self.finish_unlock(&p).await
            }
            Ok(Some(UnlockEvent::Done(Err(e)))) => {
                let _ = slot.take();
                Err(map_err(&e))
            }
            Ok(None) | Err(_) => {
                let _ = slot.take();
                Err(VaultError::Unavailable)
            }
        }
    }

    async fn finish_unlock(&self, p: &Pending) -> Result<UnlockOutcome, VaultError> {
        if let Err(e) = p.client.sync().await {
            p.client.lock();
            return Err(map_err(&e));
        }
        let now = self.clock.now();
        let days = p.retention_days;
        let expires_at = (days > 0).then(|| now + Duration::from_secs(u64::from(days) * 86_400));
        let warning = self.activate(
            &p.client,
            &p.server,
            &p.email,
            now,
            expires_at,
            days,
            &format!("unlock retention_days={days}"),
        );
        Ok(UnlockOutcome::Unlocked { warning })
    }

    /// Makes a client with a ready key the live one: stores the session (when it has an end), replaces the old
    /// client, remembers the server and the account. `unlocked_at` is when the master password was entered (for a
    /// transferred session, on the other machine). Returns the warning when the key could not be stored.
    #[allow(clippy::too_many_arguments)]
    fn activate(
        &self,
        client: &Arc<Client>,
        server: &str,
        email: &str,
        unlocked_at: SystemTime,
        expires_at: Option<SystemTime>,
        days: u32,
        event: &str,
    ) -> Option<String> {
        let now = self.clock.now();
        let mut warning = None;
        let mut stored_expiry = expires_at;
        if let Some(exp) = expires_at {
            let saved = client.export_session().map_err(|_| ()).and_then(|s| {
                self.store
                    .save(s.expose(), unlocked_at, exp)
                    .map_err(|_| ())
            });
            if saved.is_err() {
                warning = Some(i18n::t!("daemon.vault.saveSignInFailed"));
                stored_expiry = None;
                self.store.wipe();
                self.vault_event("save_failed");
            }
        } else {
            self.store.wipe();
        }
        let old = {
            let mut l = self.live_w();
            let old = l.client.replace(Arc::clone(client));
            l.info = Some(Info {
                server: server.to_string(),
                email: email.to_string(),
                unlocked_at,
                expires_at: stored_expiry,
                retention_days: if warning.is_some() { 0 } else { days },
            });
            l.reason = LockReason::NotUnlocked;
            l.last_activity = now;
            l.last_sync = now;
            old
        };
        if let Some(o) = old
            && !Arc::ptr_eq(&o, client)
        {
            o.lock();
        }
        let _txn = self.settings.txn();
        let mut s = self.settings.get();
        if s.server != server || s.email != email {
            // the vault password goes to this address from now on: the change is in the trail with the sign-in
            self.audit.daemon_event(
                "settings",
                &[
                    (
                        "note",
                        serde_json::json!(format!(
                            "server={} email={}",
                            crate::app::journal_url(server),
                            email
                        )),
                    ),
                    ("status", serde_json::json!("ok")),
                    ("initiator", serde_json::json!("unlock")),
                ],
            );
            s.server = server.to_string();
            s.email = email.to_string();
            let _ = self.settings.set(s);
        }
        self.vault_event(event);
        warning
    }

    // ------------------------------------------------------------ transfer to another machine

    /// The session of the unlocked vault, packed for another machine (`vaultwarden-mcp-broker send`): server, account,
    /// the exported session (user key, refresh token), when the master password was entered and when the
    /// session ends. `days` shortens the end (the receiver gets at most that); the end is never later than the
    /// end of this machine's own session or than the policy ceiling counted from the entry of the password.
    /// A key held only in memory has no end: it is sent without one, and the receiver keeps it in memory, unless
    /// `days` gives an end.
    ///
    /// # Errors
    /// [`VaultError::Locked`], or [`VaultError::Invalid`] for `days` outside `1..=ceiling of the policy`.
    pub fn export_transfer(&self, days: Option<u32>) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        self.enforce_expiry();
        if let Some(d) = days
            && (d == 0 || d > self.policy.max_retention_days)
        {
            return Err(VaultError::Invalid(Invalid {
                field: "days",
                message: i18n::t!(
                    "daemon.vault.transferDaysRange",
                    count = self.policy.max_retention_days
                ),
            }));
        }
        let (client, server, email, unlocked_at, expires_at) = {
            let l = self.live_r();
            let (Some(c), Some(i)) = (&l.client, &l.info) else {
                return Err(VaultError::Locked);
            };
            (
                Arc::clone(c),
                i.server.clone(),
                i.email.clone(),
                i.unlocked_at,
                i.expires_at,
            )
        };
        let session = client
            .export_session()
            .map_err(|_| VaultError::Internal("export"))?;
        let now = self.clock.now();
        let ceiling =
            unlocked_at + Duration::from_secs(u64::from(self.policy.max_retention_days) * 86_400);
        let mut end = expires_at.map(|e| e.min(ceiling));
        if let Some(d) = days {
            let cap = now + Duration::from_secs(u64::from(d) * 86_400);
            end = Some(end.map_or(cap, |e| e.min(cap)).min(ceiling));
        }
        let blob = TransferBlob {
            v: TRANSFER_VERSION,
            kind: TRANSFER_KIND.to_string(),
            server,
            email,
            session_b64: STANDARD.encode(session.expose()),
            unlocked_at: unix_secs(unlocked_at),
            expires_at: end.map(unix_secs),
        };
        let bytes = serde_json::to_vec(&blob).map_err(|_| VaultError::Internal("encode"))?;
        self.vault_event("transfer_export");
        Ok(Zeroizing::new(bytes))
    }

    /// Takes a session packed by [`Vault::export_transfer`] (`vaultwarden-mcp-broker receive`): checks the format and the
    /// version, restores the key from the refresh token (no master password), syncs, stores the session by this
    /// machine's own rules. The end is the earliest of: the end the sender gave, `days` of the receiver counted
    /// from now, the ceiling of this machine's policy counted from the entry of the password. A session that
    /// brings no end and no `days` stays in memory only.
    ///
    /// # Errors
    /// [`VaultError::Invalid`] (`blob`: the format, the version or the lifetime; `server`/`email`: they differ from
    /// the ones saved here; `days`), [`VaultError::AuthFailed`] when the server does not accept the session,
    /// [`VaultError::Unavailable`].
    pub async fn import_transfer(
        &self,
        blob: &[u8],
        days: Option<u32>,
    ) -> Result<ImportOutcome, VaultError> {
        let bad = |m: &str| {
            VaultError::Invalid(Invalid {
                field: "blob",
                message: m.to_string(),
            })
        };
        if blob.len() > MAX_TRANSFER {
            return Err(bad(&i18n::t!("daemon.vault.transferTooLarge")));
        }
        let t: TransferBlob = serde_json::from_slice(blob)
            .map_err(|_| bad(&i18n::t!("daemon.vault.transferUnrecognized")))?;
        if t.kind != TRANSFER_KIND || t.v != TRANSFER_VERSION {
            return Err(bad(&i18n::t!("daemon.vault.transferUnsupported")));
        }
        if let Err(message) = check_server(&t.server) {
            return Err(VaultError::Invalid(Invalid {
                field: "server",
                message,
            }));
        }
        if let Err(message) = check_email(&t.email) {
            return Err(VaultError::Invalid(Invalid {
                field: "email",
                message,
            }));
        }
        if let Some(d) = days
            && (d == 0 || d > self.policy.max_retention_days)
        {
            return Err(VaultError::Invalid(Invalid {
                field: "days",
                message: i18n::t!(
                    "daemon.vault.transferRetentionRange",
                    count = self.policy.max_retention_days
                ),
            }));
        }
        // the server and the account saved here are not replaced by a transfer: the master password would go
        // to the new address at the next unlock
        let saved = self.settings.get();
        let norm = |u: &str| u.trim().trim_end_matches('/').to_lowercase();
        if !saved.server.is_empty() && norm(&saved.server) != norm(&t.server) {
            return Err(VaultError::Invalid(Invalid {
                field: "server",
                message: i18n::t!(
                    "daemon.vault.transferOtherServer",
                    saved = saved.server,
                    given = t.server
                ),
            }));
        }
        if !saved.email.is_empty() && !saved.email.eq_ignore_ascii_case(t.email.trim()) {
            return Err(VaultError::Invalid(Invalid {
                field: "email",
                message: i18n::t!("daemon.vault.transferOtherEmail"),
            }));
        }
        let now = self.clock.now();
        if t.unlocked_at > unix_secs(now) + 300 {
            return Err(bad(&i18n::t!("daemon.vault.transferFuture")));
        }
        let unlocked_at = from_unix_secs(t.unlocked_at);
        let ceiling =
            unlocked_at + Duration::from_secs(u64::from(self.policy.max_retention_days) * 86_400);
        // an end far beyond any policy is cut before it is turned into a time
        let mut end = t
            .expires_at
            .map(|e| from_unix_secs(e.min(unix_secs(now) + 400 * 86_400)));
        if let Some(d) = days {
            let cap = now + Duration::from_secs(u64::from(d) * 86_400);
            end = Some(end.map_or(cap, |e| e.min(cap)));
        }
        let end = end.map(|e| e.min(ceiling));
        if end.is_some_and(|e| e <= now) {
            return Err(bad(&i18n::t!("daemon.vault.transferExpired")));
        }
        let session = Zeroizing::new(
            STANDARD
                .decode(t.session_b64.as_bytes())
                .map_err(|_| bad(&i18n::t!("daemon.vault.transferUnrecognized")))?,
        );
        let client = self.new_client(&t.server)?;
        let r = client.unlock_from_session(&session).await;
        let r = match r {
            Ok(()) => client.sync().await,
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            client.lock();
            return Err(map_err(&e));
        }
        let days_stored = end.map_or(0, |e| {
            u32::try_from(e.duration_since(unlocked_at).unwrap_or_default().as_secs() / 86_400)
                .unwrap_or(0)
        });
        let warning = self.activate(
            &client,
            t.server.trim(),
            t.email.trim(),
            unlocked_at,
            end,
            days_stored,
            "transfer_import",
        );
        Ok(ImportOutcome {
            expires_at: end.map(crate::clock::rfc3339),
            warning,
        })
    }

    // ------------------------------------------------------------ restore

    /// Sets the timing of the restore and of the calls that wait for it (the daemon does it once at start).
    pub fn set_restore_timing(&self, t: RestoreTiming) {
        *self.timing.lock().unwrap_or_else(PoisonError::into_inner) = t;
    }

    fn restore_timing(&self) -> RestoreTiming {
        self.timing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Marks the vault as restoring when a saved sign-in exists and nothing is unlocked; returns whether a
    /// restore is due. Synchronous on purpose: whoever calls it and then waits for the restore must not see the
    /// state before the mark. [`Vault::run_restore`] does the work.
    pub fn begin_restore(&self) -> bool {
        if !self.store.exists() {
            return false;
        }
        {
            let mut l = self.live_w();
            if l.client.is_some() {
                return false;
            }
            l.reason = LockReason::Restoring;
        }
        self.restoring.send_replace(true);
        true
    }

    /// Whether a restore after a start is in progress.
    #[must_use]
    pub fn is_restoring(&self) -> bool {
        *self.restoring.borrow()
    }

    /// Waits up to `max` for a restore in progress (returns at once when there is none or it has ended).
    pub async fn wait_restored(&self, max: Duration) {
        let mut rx = self.restoring.subscribe();
        let _ = tokio::time::timeout(max, rx.wait_for(|busy| !*busy)).await;
    }

    /// What a request that needs the vault does first: when a restore is in progress it waits for it, for the
    /// bounded time of [`RestoreTiming::call_wait`], instead of being told "locked" for a vault that is about
    /// to open.
    pub async fn wait_for_call(&self) {
        if self.is_restoring() {
            self.wait_restored(self.restore_timing().call_wait).await;
        }
    }

    /// The restore after a start (after [`Vault::begin_restore`]): attempts with the short pauses of
    /// [`RestoreTiming::backoff`] while the failure is transient. A permanent refusal (the server rejects the
    /// saved sign-in, the file is damaged or expired) ends it at once with its reason. When the attempts are
    /// used up the vault is `server_unreachable` and the timer retries once a minute.
    pub async fn run_restore(&self) {
        struct Done<'a>(&'a Vault);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.restoring.send_replace(false);
            }
        }
        let _done = Done(self);
        let timing = self.restore_timing();
        let epoch = self.epoch.load(Ordering::SeqCst);
        let mut n: usize = 0;
        loop {
            n += 1;
            let started = std::time::Instant::now();
            let step = tokio::time::timeout(timing.attempt_timeout, self.restore_once(epoch)).await;
            let cause = match step {
                Ok(Step::Transient(cause)) => cause,
                Ok(_) => return,
                Err(_) => "attempt timed out".to_string(),
            };
            self.audit.daemon_event(
                "vault",
                &[
                    ("note", serde_json::json!("restore_attempt_failed")),
                    ("attempt", serde_json::json!(n)),
                    (
                        "ms",
                        serde_json::json!(
                            u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
                        ),
                    ),
                    ("cause", serde_json::json!(cause)),
                ],
            );
            let Some(pause) = timing.backoff.get(n - 1) else {
                break;
            };
            tokio::time::sleep(*pause).await;
            if self.epoch.load(Ordering::SeqCst) != epoch || self.live_r().client.is_some() {
                return;
            }
        }
        self.mark_server_unreachable(epoch);
    }

    /// One attempt, as the timer makes it: the stored key stays when the server cannot be reached.
    pub async fn restore(&self) {
        let epoch = self.epoch.load(Ordering::SeqCst);
        if let Step::Transient(_) = self.restore_once(epoch).await {
            self.mark_server_unreachable(epoch);
        }
    }

    /// The attempts are over and the server did not answer: the stored key stays, the timer retries.
    fn mark_server_unreachable(&self, epoch: u64) {
        if self.epoch.load(Ordering::SeqCst) != epoch || self.live_r().client.is_some() {
            return;
        }
        self.live_w().reason = LockReason::ServerUnreachable;
        self.vault_event("restore_server_unreachable");
    }

    /// Sets the reason of the lock unless the vault was locked or unlocked since the restore began.
    fn set_reason(&self, epoch: u64, reason: LockReason) {
        let mut l = self.live_w();
        if self.epoch.load(Ordering::SeqCst) == epoch {
            l.reason = reason;
        }
    }

    /// Restores the key from `session.bin` without a password: one attempt. A transient failure leaves the
    /// state as it is (the caller decides); every other outcome sets its own.
    async fn restore_once(&self, epoch: u64) -> Step {
        let now = self.clock.now();
        self.live_w().last_restore_try = now;
        if self.epoch.load(Ordering::SeqCst) != epoch {
            // locked since this restore began: the lock stands
            return Step::Final;
        }
        let nothing = |this: &Self| {
            this.set_reason(epoch, LockReason::NotUnlocked);
            Step::Final
        };
        let stored = match self.store.load(now) {
            Ok(s) => s,
            Err(LoadError::Missing) => return nothing(self),
            Err(LoadError::Expired) => {
                self.set_reason(epoch, LockReason::Expired);
                self.vault_event("expired");
                return Step::Final;
            }
            Err(LoadError::Tampered) => {
                self.set_reason(epoch, LockReason::Tampered);
                self.vault_event("tampered");
                return Step::Final;
            }
        };
        let ceiling = stored.unlocked_at
            + Duration::from_secs(u64::from(self.policy.max_retention_days) * 86_400);
        let expires_at = stored.expires_at.min(ceiling);
        if now >= expires_at {
            self.store.wipe();
            self.set_reason(epoch, LockReason::Expired);
            self.vault_event("expired");
            return Step::Final;
        }
        let server = self.settings.get().server;
        if server.is_empty() {
            self.store.wipe();
            self.set_reason(epoch, LockReason::Tampered);
            return Step::Final;
        }
        let client = match self.new_client(&server) {
            Ok(c) => c,
            Err(_) => return nothing(self),
        };
        let r = client.unlock_from_session(&stored.json).await;
        let r = match r {
            Ok(()) => client.sync().await,
            Err(e) => Err(e),
        };
        match r {
            Ok(()) => {
                let s = self.settings.get();
                let days = u32::try_from(
                    expires_at
                        .duration_since(stored.unlocked_at)
                        .unwrap_or_default()
                        .as_secs()
                        / 86_400,
                )
                .unwrap_or(0);
                {
                    let mut l = self.live_w();
                    if self.epoch.load(Ordering::SeqCst) != epoch || l.client.is_some() {
                        // somebody locked or unlocked the vault while the server was answering: that wins
                        drop(l);
                        client.lock();
                        return Step::Final;
                    }
                    l.client = Some(Arc::clone(&client));
                    l.info = Some(Info {
                        server: s.server,
                        email: s.email,
                        unlocked_at: stored.unlocked_at,
                        expires_at: Some(expires_at),
                        retention_days: days,
                    });
                    l.reason = LockReason::NotUnlocked;
                    l.last_activity = now;
                    l.last_sync = now;
                }
                self.persist_if_dirty();
                self.vault_event("restored");
                Step::Restored
            }
            Err(vwclient::Error::Server(e)) => {
                client.lock();
                Step::Transient(e.to_string())
            }
            Err(_) => {
                client.lock();
                self.store.wipe();
                self.set_reason(epoch, LockReason::AuthFailed);
                self.vault_event("auth_failed");
                Step::Final
            }
        }
    }

    /// Rewrites `session.bin` when the server rotated the refresh token.
    fn persist_if_dirty(&self) {
        let (client, unlocked_at, expires_at) = {
            let l = self.live_r();
            let (Some(c), Some(i)) = (&l.client, &l.info) else {
                return;
            };
            let Some(e) = i.expires_at else { return };
            (Arc::clone(c), i.unlocked_at, e)
        };
        if client.session_dirty()
            && let Ok(s) = client.export_session()
            && self
                .store
                .save(s.expose(), unlocked_at, expires_at)
                .is_err()
        {
            self.vault_event("save_failed");
        }
    }

    // ------------------------------------------------------------ retention

    /// Shortens the retention (never extends it: the period counts from the last master password entry).
    ///
    /// # Errors
    /// [`VaultError::Locked`], or [`VaultError::Invalid`] for a value that is not allowed or would extend.
    pub fn shorten_retention(&self, days: u32) -> Result<(), VaultError> {
        self.enforce_expiry();
        if !self.policy.allows(days) {
            return Err(VaultError::Invalid(Invalid {
                field: "days",
                message: i18n::t!("daemon.vault.retentionUnknown"),
            }));
        }
        let now = self.clock.now();
        let (client, unlocked_at, old_exp) = {
            let l = self.live_r();
            let (Some(c), Some(i)) = (&l.client, &l.info) else {
                return Err(VaultError::Locked);
            };
            (Arc::clone(c), i.unlocked_at, i.expires_at)
        };
        if days == 0 {
            self.store.wipe();
            if let Some(i) = self.live_w().info.as_mut() {
                i.expires_at = None;
                i.retention_days = 0;
            }
            self.vault_event("retention days=0");
            return Ok(());
        }
        let new_exp = unlocked_at + Duration::from_secs(u64::from(days) * 86_400);
        match old_exp {
            None => {
                return Err(VaultError::Invalid(Invalid {
                    field: "days",
                    message: i18n::t!("daemon.vault.retentionMemoryOnly"),
                }));
            }
            Some(old) if new_exp >= old => {
                return Err(VaultError::Invalid(Invalid {
                    field: "days",
                    message: i18n::t!("daemon.vault.retentionShortenOnly"),
                }));
            }
            Some(_) => {}
        }
        if now >= new_exp {
            self.lock(LockReason::Expired);
            return Ok(());
        }
        let saved = client.export_session().map_err(|_| ()).and_then(|s| {
            self.store
                .save(s.expose(), unlocked_at, new_exp)
                .map_err(|_| ())
        });
        if saved.is_err() {
            return Err(VaultError::Internal("save"));
        }
        if let Some(i) = self.live_w().info.as_mut() {
            i.expires_at = Some(new_exp);
            i.retention_days = days;
        }
        self.vault_event(&format!("retention days={days}"));
        Ok(())
    }

    // ------------------------------------------------------------ lookup

    fn client(&self) -> Result<Arc<Client>, VaultError> {
        self.enforce_expiry();
        self.live_r().client.clone().ok_or(VaultError::Locked)
    }

    fn on_lookup_error(&self, e: &vwclient::Error) -> VaultError {
        if matches!(e, vwclient::Error::AuthFailed) {
            self.lock(LockReason::AuthFailed);
        }
        map_err(e)
    }

    /// The vault was last read from the server long enough ago to read it again for a miss; marks it read.
    fn stale_for_miss(&self) -> bool {
        let now = self.clock.now();
        let stale = now
            .duration_since(self.live_r().last_sync)
            .unwrap_or_default()
            >= RESYNC_ON_MISS;
        if stale {
            self.live_w().last_sync = now;
        }
        stale
    }

    /// The item an agent's reference names: `id:<uuid>`, an exact name, a name that is the same after case,
    /// white space and dash folding when no other item is, or a bare id. No value yet. A miss reads the vault
    /// again from the server when it was read long enough ago, because the item may have just been added.
    ///
    /// # Errors
    /// [`LookupFail`] with [`VaultError::Locked`], `NotFound` (the detail names the closest items or says that
    /// the reference looks like a shortened id), `Ambiguous` (the detail lists the items), `Unavailable`.
    pub async fn lookup(&self, reference: &str) -> Result<ItemRef, LookupFail> {
        self.lookup_how(reference).await.map(|(item, _)| item)
    }

    /// [`Vault::lookup`] that also says whether the reference named the item exactly: by its exact name or by
    /// `id:<uuid>`. A folded name or a bare id is a convenience, and an "always" decision is not kept for it
    /// (the item that the same text names may be another one tomorrow). A folded match reads the vault again
    /// first when it was read long ago: an exact name that was added since has to win over it.
    ///
    /// # Errors
    /// As [`Vault::lookup`].
    pub async fn lookup_how(&self, reference: &str) -> Result<(ItemRef, bool), LookupFail> {
        let c = self.client()?;
        match self.lookup_in(&c, reference) {
            Err(f) if f.error == VaultError::NotFound && self.stale_for_miss() => {
                c.sync().await.map_err(|e| self.on_lookup_error(&e))?;
                self.persist_if_dirty();
                self.lookup_in(&c, reference)
            }
            Ok((_, false)) if self.stale_for_miss() => {
                c.sync().await.map_err(|e| self.on_lookup_error(&e))?;
                self.persist_if_dirty();
                self.lookup_in(&c, reference)
            }
            other => other,
        }
    }

    fn lookup_in(&self, c: &Client, reference: &str) -> Result<(ItemRef, bool), LookupFail> {
        let fail = |e: &vwclient::Error| LookupFail::from(self.on_lookup_error(e));
        let by_id = |id: &str| c.find_by_id(id).map_err(|e| fail(&e));
        match lookup::reference(reference) {
            lookup::Reference::Id(id) => by_id(id).map(|r| (r, true)).map_err(|f| {
                if f.error == VaultError::NotFound {
                    LookupFail::not_found(LookupDetail {
                        unknown_id: true,
                        ..LookupDetail::default()
                    })
                } else {
                    f
                }
            }),
            lookup::Reference::Name(name) => match c.find_exact(name) {
                Ok(mut v) if v.len() == 1 => v
                    .pop()
                    .map(|r| (r, true))
                    .ok_or_else(LookupFail::not_found_plain),
                Ok(v) => {
                    // several items have this exact name: list them
                    let metas = self.metas(c)?;
                    let ix: Vec<usize> = (0..metas.len())
                        .filter(|i| v.iter().any(|r| r.id == metas[*i].id))
                        .collect();
                    Err(LookupFail::ambiguous(lookup::ambiguous_detail(&metas, &ix)))
                }
                Err(vwclient::Error::NotFound) => {
                    let metas = self.metas(c)?;
                    match lookup::resolve(&metas, name) {
                        lookup::Resolution::Found(i, how) => {
                            by_id(&metas[i].id).map(|r| (r, how == lookup::Found::Exact))
                        }
                        lookup::Resolution::Ambiguous(ix) => {
                            Err(LookupFail::ambiguous(lookup::ambiguous_detail(&metas, &ix)))
                        }
                        lookup::Resolution::NotFound(d) => Err(LookupFail::not_found(d)),
                    }
                }
                Err(e) => Err(fail(&e)),
            },
        }
    }

    /// The metadata of every item, for the lookup.
    fn metas(&self, c: &Client) -> Result<Vec<ItemMeta>, LookupFail> {
        c.list_items()
            .map(|v| v.iter().map(meta_of).collect())
            .map_err(|e| LookupFail::from(self.on_lookup_error(&e)))
    }

    /// The record with this exact name (no value yet). The lookup of [`Vault::lookup`] without the explanation.
    ///
    /// # Errors
    /// [`VaultError::Locked`], `NotFound`, `Ambiguous`, `Unavailable`.
    pub async fn find_item(&self, name: &str) -> Result<ItemRef, VaultError> {
        self.lookup(name).await.map_err(|f| f.error)
    }

    /// Whether the item has the field (it is listed by [`ItemInfo`]), checked from the metadata before anything is
    /// asked of the user: a typo in a field name is refused at once, not after a question. A field that is listed
    /// but empty, or named twice, is told apart when the value is read.
    ///
    /// # Errors
    /// [`LookupFail`] `field_not_found` (the detail lists the fields), or the state of the vault.
    pub fn check_field(&self, item: &ItemRef, field: &str) -> Result<(), LookupFail> {
        let c = self.client()?;
        let miss = self.field_miss(&c, item, field);
        // `field_miss` classifies a field that is not readable; a listed field is fine here
        match miss.reason {
            Some(ErrorKind::FieldNotFound) => Err(miss),
            _ => Ok(()),
        }
    }

    /// Decrypts one field of a record found by [`Vault::lookup`].
    ///
    /// # Errors
    /// [`LookupFail`]: the vault is locked, the item or the field is gone, the field is missing, empty or
    /// ambiguous (the detail lists the fields the item has), the value cannot be decrypted.
    pub fn field_checked(&self, item: &ItemRef, field: &str) -> Result<Secret, LookupFail> {
        let c = self.client()?;
        match c.resolve(item, field) {
            Ok(s) => Ok(s),
            Err(vwclient::Error::NotFound) => Err(self.field_miss(&c, item, field)),
            Err(vwclient::Error::Ambiguous) => {
                let detail = self.item_detail(&c, item);
                Err(LookupFail {
                    error: VaultError::Ambiguous,
                    reason: Some(ErrorKind::FieldAmbiguous),
                    detail,
                })
            }
            Err(e) => Err(self.on_lookup_error(&e).into()),
        }
    }

    /// The item and its field names as the detail of a failed field lookup.
    fn item_detail(&self, c: &Client, item: &ItemRef) -> Option<Box<LookupDetail>> {
        let info = c.item_info(item).ok()?;
        let meta = meta_of(&info);
        Some(Box::new(LookupDetail {
            item: Some(Candidate::from(&meta)),
            fields: meta.fields,
            ..LookupDetail::default()
        }))
    }

    /// Why a field did not give a value: the item is gone, the field is not there, or it is there and empty.
    fn field_miss(&self, c: &Client, item: &ItemRef, field: &str) -> LookupFail {
        let Ok(info) = c.item_info(item) else {
            // the item was removed between the lookup and the read
            return LookupFail::not_found_plain();
        };
        let meta = meta_of(&info);
        let wanted = field.trim();
        let wanted = if wanted.len() >= 6
            && wanted.is_char_boundary(6)
            && wanted[..6].eq_ignore_ascii_case("field:")
        {
            wanted[6..].trim()
        } else {
            wanted
        };
        let wanted = if wanted.eq_ignore_ascii_case("login") {
            "username"
        } else {
            wanted
        };
        // a field that is listed has a value in the item; one that resolves to nothing although it is listed is
        // empty (a custom field with no text, a TOTP seed that is blank)
        let listed = meta.fields.iter().any(|f| {
            let bare = f.strip_prefix("field:").unwrap_or(f);
            bare == wanted || (bare.eq_ignore_ascii_case(wanted) && is_builtin(bare))
        });
        let reason = if listed {
            ErrorKind::FieldEmpty
        } else {
            ErrorKind::FieldNotFound
        };
        LookupFail {
            error: VaultError::NotFound,
            reason: Some(reason),
            detail: Some(Box::new(LookupDetail {
                item: Some(Candidate::from(&meta)),
                fields: meta.fields,
                ..LookupDetail::default()
            })),
        }
    }

    /// The items that match a query, best first (at most `limit`), and how many matched in all (`find_items`). No
    /// value is read. When nothing matches and the vault was read long ago, it is read again once.
    ///
    /// # Errors
    /// [`VaultError::Locked`], `Unavailable`.
    pub async fn search_items(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<(Vec<ItemMeta>, usize), VaultError> {
        let c = self.client()?;
        let run = |c: &Client| -> Result<(Vec<ItemMeta>, usize), VaultError> {
            let metas: Vec<ItemMeta> = c
                .list_items()
                .map_err(|e| self.on_lookup_error(&e))?
                .iter()
                .map(meta_of)
                .collect();
            let (ix, total) = lookup::search(&metas, query, limit);
            Ok((ix.into_iter().map(|i| metas[i].clone()).collect(), total))
        };
        let first = run(&c)?;
        if first.0.is_empty() && !query.trim().is_empty() && self.stale_for_miss() {
            c.sync().await.map_err(|e| self.on_lookup_error(&e))?;
            self.persist_if_dirty();
            return run(&c);
        }
        Ok(first)
    }

    /// Decrypts one field of a record found by [`Vault::find_item`].
    ///
    /// # Errors
    /// [`VaultError::Locked`], `NotFound`, `Ambiguous`, `BadResponse`.
    pub fn field(&self, item: &ItemRef, field: &str) -> Result<Secret, VaultError> {
        self.field_checked(item, field).map_err(|f| f.error)
    }

    // ------------------------------------------------------------ timer

    /// Periodic work: expiry, idle lock, retry of a stored session, re-sync, token rotation.
    pub async fn tick(&self) {
        self.enforce_expiry();
        let now = self.clock.now();
        let idle = self.settings.get().idle_lock_minutes;
        let (unlocked, last_activity, last_sync, reason, last_try) = {
            let l = self.live_r();
            (
                l.client.is_some(),
                l.last_activity,
                l.last_sync,
                l.reason,
                l.last_restore_try,
            )
        };
        if unlocked {
            if idle > 0
                && now.duration_since(last_activity).unwrap_or_default()
                    >= Duration::from_secs(u64::from(idle) * 60)
            {
                self.lock(LockReason::Idle);
                return;
            }
            if now.duration_since(last_sync).unwrap_or_default() >= RESYNC_EVERY {
                let c = self.live_r().client.clone();
                if let Some(c) = c {
                    self.live_w().last_sync = now;
                    if let Err(e) = c.sync().await {
                        let _ = self.on_lookup_error(&e);
                    }
                }
            }
            self.persist_if_dirty();
        } else if reason == LockReason::ServerUnreachable
            && now.duration_since(last_try).unwrap_or_default() >= RESTORE_RETRY
        {
            self.restore().await;
        }
    }

    /// Unix seconds of the end of the retention, if any (tests).
    #[must_use]
    pub fn expires_unix(&self) -> Option<u64> {
        self.live_r()
            .info
            .as_ref()
            .and_then(|i| i.expires_at)
            .map(unix_secs)
    }

    /// The stored session file exists (tests).
    #[must_use]
    pub fn session_on_disk(&self) -> bool {
        self.store.exists()
    }

    /// Wall time helper for tests.
    #[must_use]
    pub fn now(&self) -> SystemTime {
        from_unix_secs(unix_secs(self.clock.now()))
    }
}
