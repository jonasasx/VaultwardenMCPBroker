//! Checking an update file before it is run or installed.
//!
//! `update --from <file>` takes a file from wherever the user (or an agent that wrote it) put it. It is not
//! started, not even to ask for its version, until its SHA-256 matches either a hash the user typed
//! (`--sha256`, taken from the release announcement) or the hash in a manifest signed with the release key
//! (`--manifest`, ed25519 signature over the manifest bytes, public key built into this program). The file is
//! copied to a folder of the user's own first and the copy is checked, so that it cannot be swapped between the
//! check and the start.
//!
//! `RELEASE_PUBLIC_KEYS` holds the public key of the release signing key (the same key is committed as
//! `release/update-public.key`). How the key pair is made and kept, and how a release is signed, is described in
//! `docs/releasing.md`. Authenticode (a code-signing certificate for the .exe itself) is a separate step that
//! needs a certificate; it is not done here.

use std::io::Read;
use std::path::{Path, PathBuf};

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::EXE_NAME;

/// Public keys whose signatures a manifest may carry (ed25519, 32 bytes). Current key `update-2026-12`, base64
/// `SCoHZy7YHFMBF4iiBDLqMIH8L8udWBkMuGXtCbFsjcY=`, the same as `release/update-public.key`. During a key rotation
/// the list holds two keys (see `docs/releasing.md`).
pub const RELEASE_PUBLIC_KEYS: [[u8; 32]; 1] = [[
    0x48, 0x2a, 0x07, 0x67, 0x2e, 0xd8, 0x1c, 0x53, 0x01, 0x17, 0x88, 0xa2, 0x04, 0x32, 0xea, 0x30,
    0x81, 0xfc, 0x2f, 0xcb, 0x9d, 0x58, 0x19, 0x0c, 0xb8, 0x65, 0xed, 0x09, 0xb1, 0x6c, 0x8d, 0xc6,
]];

/// A manifest of a release: the version and the SHA-256 of each file.
#[derive(Debug, Deserialize)]
struct Manifest {
    #[allow(dead_code)]
    version: Option<String>,
    files: std::collections::BTreeMap<String, String>,
}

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
        Err("хэш должен быть записан 64 шестнадцатеричными цифрами (SHA-256)".into())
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

/// Verifies the signature of a manifest with one of `keys` and returns the SHA-256 it lists for the program
/// file (`vaultwarden-mcp-broker.exe`).
///
/// # Errors
/// A message for the user: bad signature, unreadable manifest, no entry for the program.
pub fn verify_manifest(
    manifest: &[u8],
    signature: &[u8],
    keys: &[[u8; 32]],
) -> Result<String, String> {
    let sig = decode_signature(signature)
        .ok_or("подпись манифеста не в формате ed25519 (64 байта или base64)")?;
    let signed = keys.iter().any(|k| {
        *k != [0u8; 32]
            && UnparsedPublicKey::new(&ED25519, k)
                .verify(manifest, &sig)
                .is_ok()
    });
    if !signed {
        return Err("подпись манифеста не подтверждена ключом релизов, встроенным в программу. Проверьте файл по хэшу из объявления о релизе: update --from <файл> --sha256 <хэш>".into());
    }
    let m: Manifest = serde_json::from_slice(manifest).map_err(|_| "манифест не читается")?;
    let h = m
        .files
        .get(EXE_NAME)
        .ok_or_else(|| format!("в манифесте нет записи для {EXE_NAME}"))?;
    normalize_sha256(h)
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
    std::fs::create_dir_all(&dir)
        .map_err(|_| "не удалось подготовить каталог для проверки файла")?;
    let _ = daemon::sys::restrict_to_owner(&dir, true);
    let copy = dir.join(EXE_NAME);
    std::fs::copy(src, &copy).map_err(|_| "файл обновления не читается")?;
    let got = sha256_file(&copy).map_err(|_| "файл обновления не читается")?;
    if !constant_eq(&got, expected) {
        discard(&copy);
        return Err("хэш файла не совпал с указанным (или с записанным в подписанном манифесте): файл не запускался и не установлен".into());
    }
    // a downloaded file has no right to run; the copy is checked and private now, so it gets one (to answer `version`)
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| "не удалось подготовить файл обновления к запуску")?;
    }
    Ok(copy)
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

    #[test]
    fn manifest_with_a_good_signature_gives_the_hash() {
        let (kp, pk) = pair();
        let hash = "ab".repeat(32);
        let m = format!(r#"{{"version":"0.2.0","files":{{"{EXE_NAME}":"{hash}"}}}}"#);
        let sig = kp.sign(m.as_bytes());
        assert_eq!(
            verify_manifest(m.as_bytes(), sig.as_ref(), &[pk]).unwrap(),
            hash
        );
        // the same signature as base64 text, with a line break
        let b64 = {
            const T: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut s = String::new();
            for c in sig.as_ref().chunks(3) {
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
        assert_eq!(
            verify_manifest(m.as_bytes(), b64.as_bytes(), &[pk]).unwrap(),
            hash
        );
    }

    #[test]
    fn a_changed_manifest_or_a_foreign_key_or_the_zero_key_fails() {
        let (kp, pk) = pair();
        let hash = "cd".repeat(32);
        let m = format!(r#"{{"files":{{"{EXE_NAME}":"{hash}"}}}}"#);
        let sig = kp.sign(m.as_bytes());
        let tampered = m.replace("cd", "ce");
        assert!(verify_manifest(tampered.as_bytes(), sig.as_ref(), &[pk]).is_err());
        let other = [9u8; 32];
        assert!(verify_manifest(m.as_bytes(), sig.as_ref(), &[other]).is_err());
        assert!(
            verify_manifest(m.as_bytes(), sig.as_ref(), &[[0u8; 32]]).is_err(),
            "the all-zero key verifies nothing"
        );
        assert!(
            verify_manifest(m.as_bytes(), sig.as_ref(), &RELEASE_PUBLIC_KEYS).is_err(),
            "a signature made with a key of the test does not verify against the release key"
        );
        assert!(verify_manifest(m.as_bytes(), b"short", &[pk]).is_err());
        // signed, but without an entry for the program
        let none = r#"{"files":{"other.exe":"00"}}"#;
        let s2 = kp.sign(none.as_bytes());
        assert!(verify_manifest(none.as_bytes(), s2.as_ref(), &[pk]).is_err());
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
        assert!(err.contains("не совпал"), "{err}");
        assert!(
            !dir.join(format!("update-{}", std::process::id()))
                .join(EXE_NAME)
                .exists()
        );
    }
}
