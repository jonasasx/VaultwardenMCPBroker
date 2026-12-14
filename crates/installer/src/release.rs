//! Checking an update before it is run or installed.
//!
//! Two sources of trust. `update --from <file>` takes a file from wherever the user (or an agent that wrote it)
//! put it: it is not started, not even to ask for its version, until its SHA-256 matches either a hash the user
//! typed (`--sha256`, taken from the release announcement) or the hash in a manifest signed with the release key
//! (`--manifest`). The automatic update (`update`, the daemon, the window) fetches the manifest itself. Both use
//! the manifest schema 1 of `docs/releasing.md`, which `release/verify_manifest.py` implements as well: the
//! signature is checked over the exact bytes before anything is parsed, then the schema, the dates, the
//! version policy, and the size and hash of the file.
//!
//! The file is copied to a folder of the user's own first and the copy is checked, so that it cannot be swapped
//! between the check and the start.
//!
//! `RELEASE_PUBLIC_KEYS` holds the public key of the release signing key (the same key is committed as
//! `release/update-public.key`). How the key pair is made and kept, and how a release is signed, is described in
//! `docs/releasing.md`. Authenticode (a code-signing certificate for the .exe itself) is a separate step that
//! needs a certificate; it is not done here.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use sha2::{Digest, Sha256};

use crate::config::EXE_NAME;

/// Public keys whose signatures a manifest may carry (ed25519, 32 bytes). Current key `update-2026-12`, base64
/// `SCoHZy7YHFMBF4iiBDLqMIH8L8udWBkMuGXtCbFsjcY=`, the same as `release/update-public.key`. During a key rotation
/// the list holds two keys (see `docs/releasing.md`).
pub const RELEASE_PUBLIC_KEYS: [[u8; 32]; 1] = [[
    0x48, 0x2a, 0x07, 0x67, 0x2e, 0xd8, 0x1c, 0x53, 0x01, 0x17, 0x88, 0xa2, 0x04, 0x32, 0xea, 0x30,
    0x81, 0xfc, 0x2f, 0xcb, 0x9d, 0x58, 0x19, 0x0c, 0xb8, 0x65, 0xed, 0x09, 0xb1, 0x6c, 0x8d, 0xc6,
]];

/// Lower-case hex of the SHA-256 of a file.
///
/// # Errors
/// When the file cannot be read.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// A SHA-256 as typed by a person: 64 hex digits, any case, spaces and a leading `sha256:` ignored.
///
/// # Errors
/// A message for the user when the text is not a SHA-256.
pub fn normalize_sha256(text: &str) -> Result<String, String> {
    let t: String = text
        .trim()
        .trim_start_matches("sha256:")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    if t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(t)
    } else {
        Err(i18n::t!("installer.release.hashFormat"))
    }
}

fn constant_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The signature, raw (64 bytes) or as base64 text.
fn decode_signature(sig: &[u8]) -> Option<Vec<u8>> {
    if sig.len() == 64 {
        return Some(sig.to_vec());
    }
    let text: String = String::from_utf8_lossy(sig)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    // standard base64 by hand: the installer carries no base64 crate
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.trim_end_matches('=').chars() {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    (out.len() == 64).then_some(out)
}

/// Why a manifest or a file is refused. `message` is for the user; `kind` is what the callers and tests look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refuse {
    /// What failed.
    pub kind: RefuseKind,
    /// Text for the user.
    pub message: String,
}

/// The ways a manifest can be refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefuseKind {
    /// The signature is not by a trusted key, or is not a signature.
    Signature,
    /// Not schema 1 or a field is wrong.
    Malformed,
    /// `expires_at` has passed.
    Expired,
    /// `released_at` is in the future (a clock far behind).
    Future,
    /// The version is lower than the installed one.
    Downgrade,
    /// No file for this system.
    NoAsset,
    /// The file has another size or hash than the manifest says.
    FileMismatch,
}

impl std::fmt::Display for Refuse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn refuse(kind: RefuseKind, message: impl Into<String>) -> Refuse {
    Refuse {
        kind,
        message: message.into(),
    }
}

/// Texts of the refusals (in the language of the process, see `i18n::language`).
pub mod text {
    /// The signature does not match.
    #[must_use]
    pub fn bad_signature() -> String {
        i18n::t!("installer.release.badSignature")
    }
    /// The signature file is not ed25519.
    #[must_use]
    pub fn signature_format() -> String {
        i18n::t!("installer.release.signatureFormat")
    }
    /// The manifest has expired.
    #[must_use]
    pub fn expired() -> String {
        i18n::t!("installer.release.expired")
    }
    /// The date of the manifest is ahead of the clock.
    #[must_use]
    pub fn future() -> String {
        i18n::t!("installer.release.future")
    }
    /// An older version.
    #[must_use]
    pub fn downgrade() -> String {
        i18n::t!("installer.release.downgrade")
    }
    /// The size differs.
    #[must_use]
    pub fn size() -> String {
        i18n::t!("installer.release.sizeMismatch")
    }
    /// The hash differs.
    #[must_use]
    pub fn hash() -> String {
        i18n::t!("installer.release.hashMismatch")
    }
}

/// A semantic version `x.y.z[-pre]` with the precedence of semver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    pre: Option<Vec<PreId>>,
    text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PreId {
    Num(u64),
    Word(String),
}

impl Version {
    /// Parses `x.y.z` or `x.y.z-suffix` (no leading zeros, suffix of dot-separated `[0-9A-Za-z-]`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Version> {
        let (core_text, pre_text) = match text.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (text, None),
        };
        let mut core = [0u64; 3];
        let mut parts = core_text.split('.');
        for slot in &mut core {
            let p = parts.next()?;
            if p.is_empty()
                || (p.len() > 1 && p.starts_with('0'))
                || !p.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            *slot = p.parse().ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre_text {
            None => None,
            Some(p) => {
                let mut ids = Vec::new();
                for id in p.split('.') {
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    {
                        return None;
                    }
                    ids.push(if id.bytes().all(|b| b.is_ascii_digit()) {
                        PreId::Num(id.parse().ok()?)
                    } else {
                        PreId::Word(id.to_string())
                    });
                }
                Some(ids)
            }
        };
        Some(Version {
            core,
            pre,
            text: text.to_string(),
        })
    }

    /// The text as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering::{Equal, Greater, Less};
        match self.core.cmp(&other.core) {
            Equal => {}
            o => return o,
        }
        match (&self.pre, &other.pre) {
            (None, None) => Equal,
            // a release is above its own pre-releases
            (None, Some(_)) => Greater,
            (Some(_), None) => Less,
            (Some(a), Some(b)) => {
                for (x, y) in a.iter().zip(b) {
                    let o = match (x, y) {
                        (PreId::Num(_), PreId::Word(_)) => Less,
                        (PreId::Word(_), PreId::Num(_)) => Greater,
                        _ => x.cmp(y),
                    };
                    if o != Equal {
                        return o;
                    }
                }
                a.len().cmp(&b.len())
            }
        }
    }
}

/// One file of a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    /// `windows`, `linux`, `macos`.
    pub os: String,
    /// `x86_64`, `aarch64`.
    pub arch: String,
    /// The file name.
    pub name: String,
    /// Where to download it.
    pub url: String,
    /// SHA-256, lower-case hex.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
}

/// A manifest that passed the signature and the checks of schema 1.
#[derive(Clone, Debug)]
pub struct Manifest {
    /// The version the manifest offers.
    pub version: Version,
    /// When it was published.
    pub released_at: SystemTime,
    /// When it stops being valid.
    pub expires_at: SystemTime,
    /// Installed versions below this are updated without asking.
    pub min_version: Option<Version>,
    /// Text for the user.
    pub notes: String,
    /// The files.
    pub assets: Vec<Asset>,
}

/// The largest manifest that is read.
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
const CLOCK_SKEW: Duration = Duration::from_secs(600);
/// The largest program file that is downloaded.
pub const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;

fn is_time(s: &str) -> bool {
    // YYYY-MM-DDTHH:MM:SS[.f]{Z|+hh:mm}: the shape the scripts check as well
    let b = s.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19))
    {
        return false;
    }
    let mut i = 19;
    if b[i] == b'.' {
        i += 1;
        let from = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == from || i - from > 9 {
            return false;
        }
    }
    match &b[i..] {
        b"Z" => true,
        z if z.len() == 6 && (z[0] == b'+' || z[0] == b'-') && z[3] == b':' => {
            z[1].is_ascii_digit()
                && z[2].is_ascii_digit()
                && z[4].is_ascii_digit()
                && z[5].is_ascii_digit()
        }
        _ => false,
    }
}

/// "Manifest: {reason}".
fn manifest_msg(reason: &str) -> String {
    i18n::t!("installer.release.manifestPrefix", reason = reason)
}

fn get_time(v: &serde_json::Value, field: &str) -> Result<SystemTime, Refuse> {
    let s = v
        .get(field)
        .and_then(|x| x.as_str())
        .filter(|s| is_time(s))
        .ok_or_else(|| {
            refuse(
                RefuseKind::Malformed,
                manifest_msg(&i18n::t!(
                    "installer.release.manifest.timeFormat",
                    field = field
                )),
            )
        })?;
    daemon::clock::parse_rfc3339(s).ok_or_else(|| {
        refuse(
            RefuseKind::Malformed,
            manifest_msg(&i18n::t!(
                "installer.release.manifest.timeUnparsable",
                field = field
            )),
        )
    })
}

fn url_ok(url: &str, name: &str) -> bool {
    let https = url.starts_with("https://");
    // a development build lets a test serve files from the loopback over plain http
    let loopback = cfg!(any(test, feature = "dev-env")) && url.starts_with("http://127.0.0.1:");
    (https || loopback) && !url.contains(['?', '#', ' ']) && url.rsplit('/').next() == Some(name)
}

fn plain_name(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|f| f.is_ascii_alphanumeric())
        && n.len() <= 201
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Parses a manifest and checks it against schema 1 (`release/verify_manifest.py`, `validate_schema`).
fn parse_manifest(bytes: &[u8]) -> Result<Manifest, Refuse> {
    let bad = |m: &str| refuse(RefuseKind::Malformed, manifest_msg(m));
    let text = std::str::from_utf8(bytes)
        .map_err(|_| bad(&i18n::t!("installer.release.manifest.notUtf8")))?;
    let doc: serde_json::Value = serde_json::from_str(text)
        .map_err(|_| bad(&i18n::t!("installer.release.manifest.notJson")))?;
    if !doc.is_object() {
        return Err(bad(&i18n::t!("installer.release.manifest.notObject")));
    }
    if doc.get("schema").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(bad(&i18n::t!("installer.release.manifest.unknownSchema")));
    }
    let version = doc
        .get("version")
        .and_then(|v| v.as_str())
        .and_then(Version::parse)
        .ok_or_else(|| bad(&i18n::t!("installer.release.manifest.versionFormat")))?;
    let released_at = get_time(&doc, "released_at")?;
    let expires_at = get_time(&doc, "expires_at")?;
    if expires_at <= released_at {
        return Err(bad(&i18n::t!("installer.release.manifest.expiresNotLater")));
    }
    let min_version = match doc.get("min_version") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => {
            let m = v
                .as_str()
                .and_then(Version::parse)
                .ok_or_else(|| bad(&i18n::t!("installer.release.manifest.minVersionFormat")))?;
            if m > version {
                return Err(bad(&i18n::t!("installer.release.manifest.minVersionAbove")));
            }
            Some(m)
        }
    };
    let notes = match doc.get("notes") {
        None => String::new(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(_) => return Err(bad(&i18n::t!("installer.release.manifest.notesNotString"))),
    };
    let list = doc
        .get("assets")
        .and_then(|a| a.as_array())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| bad(&i18n::t!("installer.release.manifest.assetsEmpty")))?;
    let mut assets: Vec<Asset> = Vec::new();
    for a in list {
        let s = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let (Some(os), Some(arch), Some(name), Some(url), Some(sha256)) =
            (s("os"), s("arch"), s("name"), s("url"), s("sha256"))
        else {
            return Err(bad(&i18n::t!("installer.release.manifest.assetIncomplete")));
        };
        let size = a
            .get("size")
            .and_then(serde_json::Value::as_u64)
            .filter(|n| *n > 0)
            .ok_or_else(|| bad(&i18n::t!("installer.release.manifest.sizeNotPositive")))?;
        if !["windows", "linux", "macos"].contains(&os.as_str())
            || !["x86_64", "aarch64"].contains(&arch.as_str())
        {
            return Err(bad(&i18n::t!("installer.release.manifest.osArchUnknown")));
        }
        if !plain_name(&name) || !url_ok(&url, &name) {
            return Err(bad(&i18n::t!("installer.release.manifest.assetNameOrUrl")));
        }
        if sha256.len() != 64
            || !sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(bad(&i18n::t!("installer.release.manifest.sha256Format")));
        }
        if assets.iter().any(|x| x.os == os && x.arch == arch) {
            return Err(bad(&i18n::t!("installer.release.manifest.assetDuplicate")));
        }
        assets.push(Asset {
            os,
            arch,
            name,
            url,
            sha256,
            size,
        });
    }
    Ok(Manifest {
        version,
        released_at,
        expires_at,
        min_version,
        notes,
        assets,
    })
}

/// Verifies a manifest in the order the release scripts use: the signature over the exact bytes (nothing is
/// parsed before it), then the schema, then the dates. The version policy is [`Manifest::verdict`].
///
/// # Errors
/// [`Refuse`] with the reason.
pub fn verify_manifest(
    manifest: &[u8],
    signature: &[u8],
    keys: &[[u8; 32]],
    now: SystemTime,
) -> Result<Manifest, Refuse> {
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(refuse(
            RefuseKind::Malformed,
            i18n::t!("installer.release.manifestTooLarge"),
        ));
    }
    let sig = decode_signature(signature)
        .ok_or_else(|| refuse(RefuseKind::Signature, text::signature_format()))?;
    let signed = keys.iter().any(|k| {
        *k != [0u8; 32]
            && UnparsedPublicKey::new(&ED25519, k)
                .verify(manifest, &sig)
                .is_ok()
    });
    if !signed {
        return Err(refuse(RefuseKind::Signature, text::bad_signature()));
    }
    let m = parse_manifest(manifest)?;
    if m.released_at > now + CLOCK_SKEW {
        return Err(refuse(RefuseKind::Future, text::future()));
    }
    if m.expires_at <= now {
        return Err(refuse(RefuseKind::Expired, text::expired()));
    }
    Ok(m)
}

/// What a verified manifest means for the installed version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The installed version is the offered one.
    UpToDate,
    /// A newer version; `forced`: the installed one is below `min_version`.
    Available {
        /// Update without asking.
        forced: bool,
    },
}

impl Manifest {
    /// Compares with the installed version.
    ///
    /// # Errors
    /// [`RefuseKind::Downgrade`] when the manifest is older than the installed version.
    pub fn verdict(&self, installed: &Version) -> Result<Verdict, Refuse> {
        use std::cmp::Ordering::{Equal, Greater, Less};
        match self.version.cmp(installed) {
            Less => Err(refuse(RefuseKind::Downgrade, text::downgrade())),
            Equal => Ok(Verdict::UpToDate),
            Greater => Ok(Verdict::Available {
                forced: self.min_version.as_ref().is_some_and(|m| installed < m),
            }),
        }
    }

    /// The file for this system.
    ///
    /// # Errors
    /// [`RefuseKind::NoAsset`].
    pub fn asset_for(&self, os: &str, arch: &str) -> Result<&Asset, Refuse> {
        self.assets
            .iter()
            .find(|a| a.os == os && a.arch == arch)
            .ok_or_else(|| {
                refuse(
                    RefuseKind::NoAsset,
                    i18n::t!("installer.release.noAsset", os = os, arch = arch),
                )
            })
    }
}

/// The system of this build in the words of the manifest.
#[must_use]
pub fn platform() -> (&'static str, &'static str) {
    (std::env::consts::OS, std::env::consts::ARCH)
}

/// Compares a downloaded file with its entry: size first, then SHA-256.
///
/// # Errors
/// [`RefuseKind::FileMismatch`] or an unreadable file.
pub fn check_asset_file(asset: &Asset, path: &Path) -> Result<(), Refuse> {
    let len = std::fs::metadata(path)
        .map_err(|_| {
            refuse(
                RefuseKind::FileMismatch,
                i18n::t!("installer.release.fileUnreadable"),
            )
        })?
        .len();
    if len != asset.size {
        return Err(refuse(RefuseKind::FileMismatch, text::size()));
    }
    let got = sha256_file(path).map_err(|_| {
        refuse(
            RefuseKind::FileMismatch,
            i18n::t!("installer.release.fileUnreadable"),
        )
    })?;
    if !constant_eq(&got, &asset.sha256) {
        return Err(refuse(RefuseKind::FileMismatch, text::hash()));
    }
    Ok(())
}

/// The keys this build trusts: the built-in ones, and in a development build the one from
/// `VW_MCP_BROKER_RELEASE_PUBKEY` (64 hex digits), so that tests can sign with a key of their own.
#[must_use]
pub fn trusted_keys() -> Vec<[u8; 32]> {
    #[allow(unused_mut)]
    let mut keys = RELEASE_PUBLIC_KEYS.to_vec();
    #[cfg(any(test, feature = "dev-env"))]
    if let Some(h) = std::env::var("VW_MCP_BROKER_RELEASE_PUBKEY")
        .ok()
        .filter(|v| v.len() == 64)
    {
        let mut k = [0u8; 32];
        let ok = (0..32).all(|i| {
            u8::from_str_radix(&h[2 * i..2 * i + 2], 16)
                .map(|b| k[i] = b)
                .is_ok()
        });
        if ok {
            keys.push(k);
        }
    }
    keys
}

/// Copies `src` to a private folder under `work_dir` and checks the copy against `expected` (a SHA-256 in
/// lower-case hex). Returns the path of the verified copy; the caller removes it ([`discard`]).
///
/// # Errors
/// A message for the user: the file cannot be read or its hash differs. Nothing was started.
pub fn stage_and_verify(src: &Path, work_dir: &Path, expected: &str) -> Result<PathBuf, String> {
    let dir = work_dir.join(format!("update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|_| i18n::t!("installer.release.stageDirFailed"))?;
    let _ = daemon::sys::restrict_to_owner(&dir, true);
    let copy = dir.join(EXE_NAME);
    std::fs::copy(src, &copy).map_err(|_| i18n::t!("installer.release.fileUnreadable"))?;
    let got = sha256_file(&copy).map_err(|_| i18n::t!("installer.release.fileUnreadable"))?;
    if !constant_eq(&got, expected) {
        discard(&copy);
        return Err(text::hash());
    }
    // a downloaded file has no right to run; the copy is checked and private now, so it gets one (to answer `version`)
    make_runnable(&copy).map_err(|_| i18n::t!("installer.release.notRunnable"))?;
    Ok(copy)
}

/// Gives a verified file the right to run (a download has none on Unix).
///
/// # Errors
/// When the mode cannot be set.
pub fn make_runnable(_path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(_path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Removes a staged copy and its folder.
pub fn discard(copy: &Path) {
    let _ = std::fs::remove_file(copy);
    if let Some(d) = copy.parent() {
        let _ = std::fs::remove_dir(d);
    }
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};

    use super::*;

    fn pair() -> (Ed25519KeyPair, [u8; 32]) {
        let kp = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        let mut pk = [0u8; 32];
        pk.copy_from_slice(kp.public_key().as_ref());
        (kp, pk)
    }

    fn at(secs: u64) -> SystemTime {
        daemon::clock::from_unix_secs(secs)
    }

    /// 2026-12-13T12:00:00Z
    const T0: u64 = 1_797_163_200;

    fn manifest_json(version: &str, expires: &str, extra: &str) -> String {
        format!(
            r#"{{"schema":1,"version":"{version}","released_at":"2026-12-13T12:00:00Z","expires_at":"{expires}",{extra}"notes":"n","assets":[{{"os":"windows","arch":"x86_64","name":"b.exe","url":"https://example.com/d/b.exe","sha256":"{}","size":10}}]}}"#,
            "ab".repeat(32)
        )
    }

    fn sign(kp: &Ed25519KeyPair, m: &str) -> Vec<u8> {
        kp.sign(m.as_bytes()).as_ref().to_vec()
    }

    #[test]
    fn a_signed_manifest_passes_and_gives_the_asset() {
        let (kp, pk) = pair();
        let m = manifest_json("0.2.0", "2027-03-13T12:00:00Z", "");
        let ok = verify_manifest(m.as_bytes(), &sign(&kp, &m), &[pk], at(T0 + 60)).unwrap();
        assert_eq!(ok.version.as_str(), "0.2.0");
        assert_eq!(ok.asset_for("windows", "x86_64").unwrap().size, 10);
        assert_eq!(
            ok.asset_for("linux", "x86_64").unwrap_err().kind,
            RefuseKind::NoAsset
        );
        // the signature as base64 text with a line break
        let b64 = {
            const T: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let sig = sign(&kp, &m);
            let mut s = String::new();
            for c in sig.chunks(3) {
                let n = (u32::from(c[0]) << 16)
                    | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                    | u32::from(*c.get(2).unwrap_or(&0));
                s.push(T[(n >> 18) as usize & 63] as char);
                s.push(T[(n >> 12) as usize & 63] as char);
                s.push(if c.len() > 1 {
                    T[(n >> 6) as usize & 63] as char
                } else {
                    '='
                });
                s.push(if c.len() > 2 {
                    T[n as usize & 63] as char
                } else {
                    '='
                });
            }
            s.push('\n');
            s
        };
        assert!(verify_manifest(m.as_bytes(), b64.as_bytes(), &[pk], at(T0 + 60)).is_ok());
    }

    #[test]
    fn a_changed_manifest_a_foreign_key_the_zero_key_and_the_release_key_fail() {
        let (kp, pk) = pair();
        let m = manifest_json("0.2.0", "2027-03-13T12:00:00Z", "");
        let sig = sign(&kp, &m);
        let now = at(T0 + 60);
        let tampered = m.replace("0.2.0", "0.2.1");
        for (bytes, s, keys) in [
            (tampered.as_bytes(), sig.as_slice(), vec![pk]),
            (m.as_bytes(), sig.as_slice(), vec![[9u8; 32]]),
            (m.as_bytes(), sig.as_slice(), vec![[0u8; 32]]),
            (m.as_bytes(), sig.as_slice(), RELEASE_PUBLIC_KEYS.to_vec()),
        ] {
            assert_eq!(
                verify_manifest(bytes, s, &keys, now).unwrap_err().kind,
                RefuseKind::Signature
            );
        }
        assert_eq!(
            verify_manifest(m.as_bytes(), b"short", &[pk], now)
                .unwrap_err()
                .kind,
            RefuseKind::Signature
        );
    }

    #[test]
    fn expired_future_and_malformed_manifests_are_refused() {
        let (kp, pk) = pair();
        let check = |m: &str, now: SystemTime| {
            verify_manifest(m.as_bytes(), &sign(&kp, m), &[pk], now).map(|_| ())
        };
        let good = manifest_json("0.2.0", "2027-03-13T12:00:00Z", "");
        assert!(check(&good, at(T0 + 60)).is_ok());
        // after expires_at (2027-03-13T12:00:00Z = T0 + 90 days)
        assert_eq!(
            check(&good, at(T0 + 91 * 86_400)).unwrap_err().kind,
            RefuseKind::Expired
        );
        // the clock is more than ten minutes behind released_at
        assert_eq!(
            check(&good, at(T0 - 3600)).unwrap_err().kind,
            RefuseKind::Future
        );
        assert!(check(&good, at(T0 - 300)).is_ok());
        for bad in [
            good.replace("\"schema\":1", "\"schema\":2"),
            good.replace("0.2.0", "0.2"),
            good.replace("https://example.com/d/b.exe", "http://example.com/d/b.exe"),
            good.replace("/d/b.exe\"", "/d/other.exe\""),
            good.replace(&"ab".repeat(32), &"AB".repeat(32)),
            good.replace("\"size\":10", "\"size\":0"),
            good.replace("\"windows\"", "\"plan9\""),
            good.replace("2027-03-13T12:00:00Z", "2026-12-13T12:00:00Z"),
            manifest_json(
                "0.2.0",
                "2027-03-13T12:00:00Z",
                "\"min_version\":\"0.3.0\",",
            ),
            "[]".to_string(),
        ] {
            assert_eq!(
                check(&bad, at(T0 + 60)).unwrap_err().kind,
                RefuseKind::Malformed,
                "{bad}"
            );
        }
    }

    #[test]
    fn the_version_policy_detects_downgrade_forced_and_current() {
        let (kp, pk) = pair();
        let m = manifest_json(
            "0.2.0",
            "2027-03-13T12:00:00Z",
            "\"min_version\":\"0.1.5\",",
        );
        let v = verify_manifest(m.as_bytes(), &sign(&kp, &m), &[pk], at(T0 + 60)).unwrap();
        let ver = |s: &str| Version::parse(s).unwrap();
        assert_eq!(v.verdict(&ver("0.2.0")).unwrap(), Verdict::UpToDate);
        assert_eq!(
            v.verdict(&ver("0.1.9")).unwrap(),
            Verdict::Available { forced: false }
        );
        assert_eq!(
            v.verdict(&ver("0.1.1")).unwrap(),
            Verdict::Available { forced: true }
        );
        assert_eq!(
            v.verdict(&ver("0.3.0")).unwrap_err().kind,
            RefuseKind::Downgrade
        );
        // the semver precedence: a pre-release is below its release
        assert!(ver("1.0.0-rc.1") < ver("1.0.0"));
        assert!(ver("1.0.0-rc.2") < ver("1.0.0-rc.10"));
        assert!(ver("1.0.0-1") < ver("1.0.0-alpha"));
        assert!(Version::parse("01.2.3").is_none() && Version::parse("1.2").is_none());
    }

    /// `release/testdata` is verified by `release/tests` with the Python reference as well: the same manifest, the
    /// same signature and the same test key, so that the two implementations agree on the schema.
    #[test]
    fn the_shared_fixture_verifies_with_the_rust_client_too() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../release/testdata");
        let manifest = std::fs::read(dir.join("latest.json")).unwrap();
        let sig = std::fs::read(dir.join("latest.json.sig")).unwrap();
        let key = std::fs::read_to_string(dir.join("test-public.key")).unwrap();
        let pk = b64_key(key.trim());
        let now = at(T0 + 86_400);
        let m = verify_manifest(&manifest, &sig, &[pk], now).unwrap();
        assert_eq!(m.version.as_str(), "9.9.9");
        assert_eq!(m.min_version.as_ref().unwrap().as_str(), "0.1.5");
        assert_eq!(m.assets.len(), 3);
        assert_eq!(
            m.asset_for("windows", "x86_64").unwrap().name,
            "example-windows-x64.exe"
        );
        assert_eq!(
            m.verdict(&Version::parse("0.1.1").unwrap()).unwrap(),
            Verdict::Available { forced: true }
        );
        // the committed release key does not verify it
        assert_eq!(
            verify_manifest(&manifest, &sig, &RELEASE_PUBLIC_KEYS, now)
                .unwrap_err()
                .kind,
            RefuseKind::Signature
        );
    }

    fn b64_key(text: &str) -> [u8; 32] {
        let mut out = Vec::new();
        let (mut acc, mut bits) = (0u32, 0);
        for c in text.trim_end_matches('=').chars() {
            let v = match c {
                'A'..='Z' => c as u32 - 'A' as u32,
                'a'..='z' => c as u32 - 'a' as u32 + 26,
                '0'..='9' => c as u32 - '0' as u32 + 52,
                '+' => 62,
                _ => 63,
            };
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(u8::try_from((acc >> bits) & 0xff).unwrap());
            }
        }
        out.try_into().unwrap()
    }

    #[test]
    fn a_file_is_checked_for_size_and_hash() {
        let dir = engine::testkit::tmp_dir();
        let f = dir.join("b.exe");
        std::fs::write(&f, b"0123456789").unwrap();
        let mut a = Asset {
            os: "windows".into(),
            arch: "x86_64".into(),
            name: "b.exe".into(),
            url: "https://example.com/b.exe".into(),
            sha256: sha256_file(&f).unwrap(),
            size: 10,
        };
        assert!(check_asset_file(&a, &f).is_ok());
        a.size = 11;
        assert_eq!(check_asset_file(&a, &f).unwrap_err().message, text::size());
        a.size = 10;
        a.sha256 = "00".repeat(32);
        assert_eq!(check_asset_file(&a, &f).unwrap_err().message, text::hash());
    }

    #[test]
    fn typed_hashes_are_normalised() {
        let h = "AB".repeat(32);
        assert_eq!(normalize_sha256(&h).unwrap(), "ab".repeat(32));
        assert_eq!(
            normalize_sha256(&format!(" sha256:{h}\n")).unwrap(),
            "ab".repeat(32)
        );
        assert!(normalize_sha256("abc").is_err());
        assert!(normalize_sha256(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn staged_copy_is_checked_before_anything_runs() {
        let dir = engine::testkit::tmp_dir();
        let src = dir.join("new.exe");
        std::fs::write(&src, b"MZ not really a program").unwrap();
        let want = sha256_file(&src).unwrap();
        let copy = stage_and_verify(&src, dir.path(), &want).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"MZ not really a program");
        discard(&copy);
        assert!(!copy.exists());
        let err = stage_and_verify(&src, dir.path(), &"00".repeat(32)).unwrap_err();
        assert_eq!(err, text::hash());
        assert!(
            !dir.join(format!("update-{}", std::process::id()))
                .join(EXE_NAME)
                .exists()
        );
    }
}
