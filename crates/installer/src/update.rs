//! The automatic update: fetch the signed manifest from the release address, verify it, download the file for
//! this system, verify its size and SHA-256, and hand it to the installer ([`crate::lifecycle`]), which replaces
//! the program, restarts the daemon, checks that it answers and goes back to the old file when it does not.
//!
//! Trust. The only thing this module takes on faith is the public key built into the program. The manifest is
//! accepted only with a signature of that key over its exact bytes ([`crate::release::verify_manifest`]); the
//! file only with the size and hash listed in the manifest. Everything that comes from the network (the address
//! of a file, the notes, the version) is data, never a command. A state file (`update.json` in the data
//! directory) is a cache for the window: an install never trusts it, it fetches and verifies again.
//!
//! The release address is `https://github.com/<owner>/<repo>/releases/latest/download/latest.json`; the
//! signature is `latest.json.sig` next to it. A development build reads another address from
//! `VW_MCP_BROKER_UPDATE_URL` (tests serve a manifest from the loopback); a development build without it
//! checks nothing, so that the tests never reach the network. A release build ignores the variable.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use daemon::clock::{parse_rfc3339, rfc3339, unix_secs};
use daemon::integrations::{Fail, FailKind};
use daemon::updates::{ApplyRecord, UpdateState, UpdateStatus, Updater};
use serde::{Deserialize, Serialize};

use crate::config::{Config, EXE_NAME, VERSION};
use crate::release::{self, Asset, Manifest, Refuse, Verdict, Version};

/// Where the manifest of the latest release lives.
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/jonasasx/vaultwarden-mcp-broker/releases/latest/download/latest.json";
/// The address override of a development build.
pub const URL_ENV: &str = "VW_MCP_BROKER_UPDATE_URL";
/// The folder (in the data directory) where a verified download waits for the installer.
pub const DOWNLOAD_DIR: &str = "update-download";
/// The folder (in the data directory) that keeps the previous program file for `rollback`.
pub const PREVIOUS_DIR: &str = "previous";
/// After a rollback or a failed install the automatic update leaves that version alone for this long.
const RETRY_HOLD: Duration = Duration::from_secs(24 * 3600);
/// How long the status says "applying" before the helper must have finished.
const APPLYING_FOR: u64 = 180;
/// The helper waits this many seconds before it touches the daemon, so that the answer to the window is sent.
pub const HELPER_DELAY_SECS: u32 = 3;

/// Texts of the module (in the language of the process, see `i18n::language`).
pub mod text {
    /// A development build without an address.
    #[must_use]
    pub fn not_configured() -> String {
        i18n::t!("installer.update.notConfigured")
    }
    /// The network failed.
    #[must_use]
    pub fn network() -> String {
        i18n::t!("installer.update.network")
    }
    /// The server answered with an error.
    #[must_use]
    pub fn http_status() -> String {
        i18n::t!("installer.update.httpStatus")
    }
    /// A file that is too large.
    #[must_use]
    pub fn too_large() -> String {
        i18n::t!("installer.update.tooLarge")
    }
    /// Nothing to install.
    #[must_use]
    pub fn no_update() -> String {
        i18n::t!("installer.update.noUpdate")
    }
    /// The helper did not start.
    #[must_use]
    pub fn helper_failed() -> String {
        i18n::t!("installer.update.helperFailed")
    }
    /// A disk failure.
    #[must_use]
    pub fn disk() -> String {
        i18n::t!("installer.update.disk")
    }
    /// The version is not understood.
    #[must_use]
    pub fn own_version() -> String {
        i18n::t!("installer.update.ownVersion")
    }
    /// An update is already running.
    #[must_use]
    pub fn already_applying() -> String {
        i18n::t!("installer.update.alreadyApplying")
    }
}

/// How the last install ended, kept in the state file.
pub type Applied = ApplyRecord;

/// The previous program file kept for `rollback`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Previous {
    /// Its version.
    pub version: String,
    /// Its SHA-256.
    pub sha256: String,
}

/// `update.json`: a cache for the window and the memory of the last install.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The last check, Unix seconds.
    pub checked_unix: Option<u64>,
    /// The newest version seen.
    pub latest: Option<String>,
    /// The installed version was below `min_version`.
    pub forced: bool,
    /// Release notes of that version.
    pub notes: Option<String>,
    /// Why the last check failed.
    pub error: Option<String>,
    /// The last install.
    pub last_apply: Option<ApplyRecord>,
    /// The version the user rolled back from: the automatic update leaves it alone.
    pub skip_version: Option<String>,
    /// The file `rollback` restores.
    pub previous: Option<Previous>,
    /// An install was started at this time (Unix seconds).
    pub applying_since: Option<u64>,
}

/// `<data>/update.json`.
#[must_use]
pub fn state_path(cfg: &Config) -> PathBuf {
    cfg.data.dir.join("update.json")
}

/// Reads the state; a missing or damaged file is an empty state.
#[must_use]
pub fn load_state(cfg: &Config) -> State {
    std::fs::read(state_path(cfg))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Writes the state (best effort: a failure only costs the window its cache).
pub fn save_state(cfg: &Config, s: &State) {
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::create_dir_all(&cfg.data.dir);
        let _ = daemon::fsutil::write_private(&state_path(cfg), &b);
    }
}

/// Changes the state under the file's current content (the daemon and the helper both write it).
pub fn update_state(cfg: &Config, f: impl FnOnce(&mut State)) {
    let mut s = load_state(cfg);
    f(&mut s);
    save_state(cfg, &s);
}

/// The address of the manifest, when this build has one.
#[must_use]
pub fn manifest_url() -> Option<String> {
    #[cfg(any(test, feature = "dev-env"))]
    {
        std::env::var(URL_ENV).ok().filter(|v| !v.is_empty())
    }
    #[cfg(not(any(test, feature = "dev-env")))]
    {
        Some(DEFAULT_MANIFEST_URL.to_string())
    }
}

/// Everything a check needs.
#[derive(Clone, Debug)]
pub struct Env {
    /// Address of `latest.json`.
    pub url: String,
    /// Trusted public keys.
    pub keys: Vec<[u8; 32]>,
    /// The installed version.
    pub current: Version,
    /// `windows`, `linux`, `macos`.
    pub os: String,
    /// `x86_64`, `aarch64`.
    pub arch: String,
}

impl Env {
    /// The environment of this installation.
    ///
    /// # Errors
    /// A message for the user: no address (a development build), or the own version is not a version.
    pub fn from_build() -> Result<Env, String> {
        let url = manifest_url().ok_or_else(text::not_configured)?;
        let (os, arch) = release::platform();
        Ok(Env {
            url,
            keys: release::trusted_keys(),
            current: Version::parse(&crate::config::program_version_text())
                .ok_or_else(text::own_version)?,
            os: os.into(),
            arch: arch.into(),
        })
    }
}

/// Why a check or a download failed.
#[derive(Clone, Debug)]
pub enum UpdateError {
    /// The network, the server or the disk.
    Transport(String),
    /// The manifest or the file was refused.
    Refused(Refuse),
}

impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UpdateError::Transport(m) => f.write_str(m),
            UpdateError::Refused(r) => f.write_str(&r.message),
        }
    }
}

impl From<Refuse> for UpdateError {
    fn from(r: Refuse) -> Self {
        UpdateError::Refused(r)
    }
}

/// The certificates the update client trusts: the roots of the operating system (a company CA of a proxy that
/// inspects traffic included) and, next to them, the Mozilla list built into the program, for a machine whose
/// store is empty (a minimal container).
fn trusted_roots() -> Vec<reqwest::Certificate> {
    let native = rustls_native_certs::load_native_certs().certs;
    native
        .iter()
        .map(|c| c.as_ref())
        .chain(
            webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .map(|c| c.as_ref()),
        )
        // the client refuses to start when one root is not usable as a trust anchor (an old algorithm in the store of
        // the system), so each is tried first and the unusable ones are left out
        .filter(|der| {
            rustls::RootCertStore::empty()
                .add(rustls::pki_types::CertificateDer::from(*der))
                .is_ok()
        })
        .filter_map(|der| reqwest::Certificate::from_der(der).ok())
        .collect()
}

fn build_client() -> Result<reqwest::Client, UpdateError> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        let u = attempt.url();
        let loopback_http = cfg!(any(test, feature = "dev-env"))
            && u.scheme() == "http"
            && u.host_str() == Some("127.0.0.1");
        if attempt.previous().len() >= 5 {
            attempt.error("too many redirects")
        } else if u.scheme() == "https" || loopback_http {
            attempt.follow()
        } else {
            attempt.error("redirect to a non-https address")
        }
    });
    // `tls_certs_only` makes the client verify the chain itself (rustls, no revocation lookups). The default is the
    // verifier of the operating system, which on Windows asks the CRL and OCSP servers of the certificate for every
    // new host (github.com, then the download host it redirects to) and waits up to 10 s each when those servers
    // answer slowly or not at all: a check took 12 s on a machine where the manifest itself loads in 0.7 s. What
    // the program installs is protected by the signature of the manifest and the hash of the file, not by the
    // connection (docs/releasing.md, "The client")
    reqwest::Client::builder()
        .redirect(policy)
        .tls_certs_only(trusted_roots())
        .connect_timeout(Duration::from_secs(15))
        .user_agent(format!("vaultwarden-mcp-broker/{VERSION}"))
        .build()
        .map_err(|_| UpdateError::Transport(text::network()))
}

/// The client of the update: built once per process (the roots are read from the system once), so the checks of a
/// long-running daemon share it, and its connections while they are open.
async fn http() -> Result<reqwest::Client, UpdateError> {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c.clone());
    }
    let c = tokio::task::spawn_blocking(build_client)
        .await
        .map_err(|_| UpdateError::Transport(text::network()))??;
    Ok(CLIENT.get_or_init(|| c).clone())
}

async fn get(
    c: &reqwest::Client,
    url: &str,
    limit: u64,
    timeout: Duration,
) -> Result<reqwest::Response, UpdateError> {
    let r = c
        .get(url)
        .timeout(timeout)
        .send()
        .await
        .map_err(|_| UpdateError::Transport(text::network()))?;
    if !r.status().is_success() {
        return Err(UpdateError::Transport(format!(
            "{} ({})",
            text::http_status(),
            r.status().as_u16()
        )));
    }
    if r.content_length().is_some_and(|n| n > limit) {
        return Err(UpdateError::Transport(text::too_large()));
    }
    Ok(r)
}

async fn get_bytes(c: &reqwest::Client, url: &str, limit: usize) -> Result<Vec<u8>, UpdateError> {
    let mut r = get(c, url, limit as u64, Duration::from_secs(30)).await?;
    let mut out = Vec::new();
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|_| UpdateError::Transport(text::network()))?
    {
        if out.len() + chunk.len() > limit {
            return Err(UpdateError::Transport(text::too_large()));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// The result of a check.
#[derive(Clone, Debug)]
pub struct Checked {
    /// The verified manifest.
    pub manifest: Manifest,
    /// What it means for the installed version.
    pub verdict: Verdict,
    /// The file for this system (`Some` when a newer version is offered).
    pub asset: Option<Asset>,
    /// The bytes of the manifest that was verified, and its signature: the helper that installs verifies them again
    /// itself, so that no hash typed on a command line stands for the signature.
    pub raw: (Vec<u8>, Vec<u8>),
}

/// Fetches and verifies the manifest and compares it with the installed version.
///
/// # Errors
/// [`UpdateError`]: the network, a bad signature, an expired or malformed manifest, a version older than the
/// installed one, no file for this system.
pub async fn check(env: &Env, now: SystemTime) -> Result<Checked, UpdateError> {
    let c = http().await?;
    // both files at once: the first connection is the slow part, the second request does not wait for the first
    let sig_url = format!("{}.sig", env.url);
    let (manifest, sig) = tokio::join!(
        get_bytes(&c, &env.url, release::MAX_MANIFEST_BYTES),
        get_bytes(&c, &sig_url, 4096)
    );
    let (manifest, sig) = (manifest?, sig?);
    let m = release::verify_manifest(&manifest, &sig, &env.keys, now)?;
    let verdict = m.verdict(&env.current)?;
    let asset = match verdict {
        Verdict::UpToDate => None,
        Verdict::Available { .. } => Some(m.asset_for(&env.os, &env.arch)?.clone()),
    };
    Ok(Checked {
        manifest: m,
        verdict,
        asset,
        raw: (manifest.to_vec(), sig.to_vec()),
    })
}

/// Downloads `asset` into a fresh private folder `dir` and checks its size and SHA-256 against the manifest.
/// Returns the path of the file. On any failure the folder is removed.
///
/// # Errors
/// [`UpdateError`].
pub async fn download(asset: &Asset, dir: &Path) -> Result<PathBuf, UpdateError> {
    let disk = || UpdateError::Transport(text::disk());
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|_| disk())?;
    let _ = daemon::sys::restrict_to_owner(dir, true);
    let res = download_into(asset, &dir.join(EXE_NAME)).await;
    if res.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    res
}

async fn download_into(asset: &Asset, file: &Path) -> Result<PathBuf, UpdateError> {
    use std::io::Write;
    let disk = || UpdateError::Transport(text::disk());
    let limit = asset.size.min(release::MAX_ASSET_BYTES);
    let c = http().await?;
    let mut r = get(&c, &asset.url, limit, Duration::from_secs(900)).await?;
    let mut f = std::fs::File::create(file).map_err(|_| disk())?;
    let mut total = 0u64;
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|_| UpdateError::Transport(text::network()))?
    {
        total += chunk.len() as u64;
        if total > limit {
            return Err(UpdateError::Transport(text::too_large()));
        }
        f.write_all(&chunk).map_err(|_| disk())?;
    }
    f.sync_all().map_err(|_| disk())?;
    drop(f);
    release::check_asset_file(asset, file)?;
    release::make_runnable(file).map_err(|_| disk())?;
    Ok(file.to_path_buf())
}

/// The folder of the verified download.
#[must_use]
pub fn download_dir(cfg: &Config) -> PathBuf {
    cfg.data.dir.join(DOWNLOAD_DIR)
}

/// The previous program file and its folder.
#[must_use]
pub fn previous_file(cfg: &Config) -> PathBuf {
    cfg.data.dir.join(PREVIOUS_DIR).join(EXE_NAME)
}

/// Records a finished check in the state.
pub fn record_check(cfg: &Config, now: SystemTime, r: &Result<Checked, UpdateError>) {
    update_state(cfg, |s| {
        s.checked_unix = Some(unix_secs(now));
        match r {
            Ok(c) => {
                s.error = None;
                s.latest = Some(c.manifest.version.as_str().to_string());
                s.forced = matches!(c.verdict, Verdict::Available { forced: true });
                s.notes = Some(c.manifest.notes.clone()).filter(|n| !n.is_empty());
            }
            Err(e) => s.error = Some(e.to_string()),
        }
    });
}

/// What the window and the terminal are told, from the state file and the installed version.
#[must_use]
pub fn status_from(cfg: &Config, now: SystemTime) -> UpdateStatus {
    let s = load_state(cfg);
    let current = crate::config::program_version_text();
    let cur = Version::parse(&current);
    let newer = match (&s.latest, &cur) {
        (Some(l), Some(c)) => Version::parse(l).is_some_and(|l| &l > c),
        _ => false,
    };
    let now_s = unix_secs(now);
    let applying = s
        .applying_since
        .is_some_and(|t| now_s.saturating_sub(t) < APPLYING_FOR);
    let state = if applying {
        UpdateState::Applying
    } else if s.error.is_some() {
        UpdateState::Error
    } else if s.checked_unix.is_none() {
        UpdateState::Unchecked
    } else if newer {
        UpdateState::Available
    } else {
        UpdateState::UpToDate
    };
    let latest_text = s.latest.clone();
    let recently_failed = s.last_apply.as_ref().is_some_and(|a| {
        a.outcome != "applied"
            && Some(&a.to) == latest_text.as_ref()
            && parse_rfc3339(&a.at)
                .is_some_and(|t| now.duration_since(t).unwrap_or_default() < RETRY_HOLD)
    });
    let skipped = s.skip_version.is_some() && s.skip_version == latest_text;
    UpdateStatus {
        current,
        state,
        latest: s.latest,
        forced: s.forced && newer,
        notes: s.notes,
        checked_at: s
            .checked_unix
            .map(|t| rfc3339(daemon::clock::from_unix_secs(t))),
        checked_unix: s.checked_unix,
        error: s.error,
        last_apply: s.last_apply,
        can_rollback: s.previous.is_some() && previous_file(cfg).is_file(),
        auto_hold: newer && (recently_failed || skipped),
    }
}

fn fail(kind: FailKind, code: &'static str, message: String) -> Fail {
    Fail {
        kind,
        code,
        message,
    }
}

/// The updater the daemon uses: checks over the network, downloads, and starts the helper that installs.
pub struct UpdateService {
    cfg: Config,
    busy: tokio::sync::Mutex<()>,
    started: AtomicBool,
}

impl UpdateService {
    /// A service for this installation. `None` when the build has no release address (a development build
    /// without `VW_MCP_BROKER_UPDATE_URL`): the daemon then has no update section at all.
    #[must_use]
    pub fn new(cfg: Config) -> Option<Arc<UpdateService>> {
        manifest_url()?;
        // folders of an install that was cut short
        if let Ok(rd) = std::fs::read_dir(&cfg.data.dir) {
            for e in rd.filter_map(Result::ok) {
                if e.file_name().to_string_lossy().starts_with("update-")
                    && e.file_name() != DOWNLOAD_DIR
                    && e.path().is_dir()
                {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        Some(Arc::new(UpdateService {
            cfg,
            busy: tokio::sync::Mutex::new(()),
            started: AtomicBool::new(false),
        }))
    }

    async fn do_check(&self) -> Result<Checked, UpdateError> {
        let env = Env::from_build().map_err(UpdateError::Transport)?;
        let now = SystemTime::now();
        let r = check(&env, now).await;
        record_check(&self.cfg, now, &r);
        r
    }
}

#[async_trait]
impl Updater for UpdateService {
    async fn status(&self) -> UpdateStatus {
        status_from(&self.cfg, SystemTime::now())
    }

    async fn check(&self) -> Result<UpdateStatus, Fail> {
        let _g = self.busy.lock().await;
        match self.do_check().await {
            Ok(_) => Ok(status_from(&self.cfg, SystemTime::now())),
            Err(e) => Err(fail(FailKind::Failed, "update_check_failed", e.to_string())),
        }
    }

    async fn apply(&self, allow_lock: bool) -> Result<UpdateStatus, Fail> {
        let _g = self.busy.lock().await;
        if self.started.load(Ordering::SeqCst) {
            return Err(fail(
                FailKind::Conflict,
                "already_applying",
                text::already_applying(),
            ));
        }
        // fresh: what was cached is not trusted
        let c = self
            .do_check()
            .await
            .map_err(|e| fail(FailKind::Failed, "update_check_failed", e.to_string()))?;
        let (Some(asset), Verdict::Available { .. }) = (c.asset.clone(), c.verdict) else {
            return Err(fail(FailKind::Conflict, "no_update", text::no_update()));
        };
        let dir = download_dir(&self.cfg);
        let file = download(&asset, &dir)
            .await
            .map_err(|e| fail(FailKind::Failed, "update_download_failed", e.to_string()))?;
        // the signed manifest goes next to the file: the helper checks the signature and the hash itself. A hash on
        // the command line would be the caller's word, which anything that can run the program could also give
        let manifest_file = dir.join("latest.json");
        let signature_file = dir.join("latest.json.sig");
        std::fs::write(&manifest_file, &c.raw.0)
            .and_then(|()| std::fs::write(&signature_file, &c.raw.1))
            .map_err(|_| fail(FailKind::Failed, "update_download_failed", text::disk()))?;
        let mut cmd = std::process::Command::new(&self.cfg.self_exe);
        cmd.arg("update")
            .arg("--from")
            .arg(&file)
            .arg("--manifest")
            .arg(&manifest_file)
            .arg("--signature")
            .arg(&signature_file)
            .args(["--expect-version", c.manifest.version.as_str()])
            .args(["--delay", &HELPER_DELAY_SECS.to_string()])
            .args(["--source", "auto"]);
        if allow_lock {
            cmd.arg("--yes");
        }
        if self.cfg.data_dir_overridden {
            cmd.arg("--data-dir").arg(&self.cfg.data.dir);
        }
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW: it outlives the daemon it replaces
            cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // a group of its own: the end of the daemon (and of its service unit) does not take it along
            cmd.process_group(0);
        }
        if cmd.spawn().is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(fail(
                FailKind::Failed,
                "update_start_failed",
                text::helper_failed(),
            ));
        }
        self.started.store(true, Ordering::SeqCst);
        update_state(&self.cfg, |s| {
            s.applying_since = Some(unix_secs(SystemTime::now()));
        });
        Ok(status_from(&self.cfg, SystemTime::now()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_builds_with_the_roots_of_the_system_and_of_mozilla_and_is_built_once() {
        // a root of the system store that rustls cannot use as a trust anchor must not stop the client: it is left out
        let roots = trusted_roots();
        assert!(
            roots.len() >= webpki_root_certs::TLS_SERVER_ROOT_CERTS.len() - 5,
            "{} roots",
            roots.len()
        );
        assert!(build_client().is_ok());
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            assert!(http().await.is_ok());
            assert!(http().await.is_ok(), "the second call reuses the client");
        });
    }

    #[test]
    fn the_state_survives_a_round_trip_and_a_damaged_file_is_empty() {
        let dir = engine::testkit::tmp_dir();
        let mut cfg = crate::config::Config::from_env(Some(dir.path())).unwrap();
        cfg.data = daemon::paths::Paths::new(dir.path());
        assert!(load_state(&cfg).latest.is_none());
        update_state(&cfg, |s| s.latest = Some("0.2.0".into()));
        assert_eq!(load_state(&cfg).latest.as_deref(), Some("0.2.0"));
        std::fs::write(state_path(&cfg), b"{not json").unwrap();
        assert!(load_state(&cfg).latest.is_none());
    }

    #[test]
    fn the_status_follows_the_state_and_holds_a_failed_version() {
        let dir = engine::testkit::tmp_dir();
        let mut cfg = crate::config::Config::from_env(Some(dir.path())).unwrap();
        cfg.data = daemon::paths::Paths::new(dir.path());
        let now = SystemTime::now();
        assert_eq!(status_from(&cfg, now).state, UpdateState::Unchecked);
        update_state(&cfg, |s| {
            s.checked_unix = Some(unix_secs(now));
            s.latest = Some("99.0.0".into());
        });
        let st = status_from(&cfg, now);
        assert_eq!(st.state, UpdateState::Available);
        assert!(!st.auto_hold);
        update_state(&cfg, |s| {
            s.last_apply = Some(ApplyRecord {
                at: rfc3339(now),
                from: VERSION.into(),
                to: "99.0.0".into(),
                outcome: "rolled_back".into(),
                detail: String::new(),
            });
        });
        assert!(
            status_from(&cfg, now).auto_hold,
            "a failed install is not repeated at once"
        );
        let later = now + RETRY_HOLD + Duration::from_secs(60);
        assert!(
            !status_from(&cfg, later).auto_hold,
            "but it is tried again after a day"
        );
        update_state(&cfg, |s| {
            s.last_apply = None;
            s.skip_version = Some("99.0.0".into());
        });
        assert!(
            status_from(&cfg, later).auto_hold,
            "a rolled back version is skipped"
        );
        update_state(&cfg, |s| s.error = Some("x".into()));
        assert_eq!(status_from(&cfg, now).state, UpdateState::Error);
        update_state(&cfg, |s| {
            s.error = None;
            s.latest = Some("0.0.1".into());
        });
        assert_eq!(status_from(&cfg, now).state, UpdateState::UpToDate);
    }
}
