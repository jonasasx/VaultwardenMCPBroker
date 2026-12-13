//! `vaultwarden-mcp-broker send` and `receive`: the key of the unlocked vault goes from a laptop to a machine without a
//! screen, over SSH, without the password from the vault. The scheme is in docs/cli.md ("Передача ключа").
//!
//! ```text
//! laptop: send                                      remote machine: ssh <target> vaultwarden-mcp-broker receive
//!   ssh starts `receive`  ─────────────────────────►  makes a code of 8 digits and a salt
//!                          ◄── hello (salt, KDF) ───   prints the code to its standard error (it reaches the
//!   asks the person for the code ◄───────────────────  terminal of the laptop through ssh)
//!   key = Argon2id(code, salt)
//!   session = the local daemon (cli_export)
//!   blob = AES-256-GCM(key, session, aad = header) ──►  key = Argon2id(code, salt); opens the blob,
//!                          ◄── result ─────────────   hands the session to its daemon (cli_import)
//! ```
//!
//! The blob crosses the pipes of ssh only as ciphertext. SSH already encrypts the channel; the code adds that a
//! process of the same user on the remote machine that reads the standard input of `receive` (a pipe) gets
//! nothing it can open without the code, which it does not see unless it also reads the standard error that ssh
//! carries to the laptop. One blob is accepted per run and a wrong code ends the run.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use daemon::DaemonClient;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::text::{Style, human_time, para, styled};
use crate::{EXIT_FAIL, EXIT_OK, EXIT_USAGE, Fail, Line, Term, call, report, require_terminal};

/// Prefix of every protocol line: whatever else the remote shell prints to its standard output is skipped.
const PREFIX: &str = "SBX1 ";
/// Version of the exchange.
pub const PROTOCOL: u32 = 1;
/// How long the sender waits for each step of the receiver, and the receiver for the blob.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(120);
/// Lines before the first protocol line that are skipped (a login banner).
const MAX_NOISE: usize = 50;
/// The longest protocol line.
const MAX_FRAME: usize = 256 * 1024;
/// Digits of the code.
pub const CODE_DIGITS: usize = 8;

/// Cost of the key derivation from the code: Argon2id, 64 MiB, 3 passes, 1 lane. A test may lower it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kdf {
    /// Memory in KiB.
    pub m_kib: u32,
    /// Passes.
    pub t: u32,
    /// Lanes.
    pub p: u32,
}

/// The cost every release uses.
pub const KDF: Kdf = Kdf {
    m_kib: 64 * 1024,
    t: 3,
    p: 1,
};

/// The lowest cost a receiver's `hello` may ask the sender for (a hostile or broken remote must not make the
/// laptop use a cheap derivation, and must not make it burn memory).
const KDF_FLOOR: Kdf = Kdf {
    m_kib: 19 * 1024,
    t: 2,
    p: 1,
};
const KDF_CEIL_MEM: u32 = 256 * 1024;

fn derive(code_digits: &str, salt: &[u8], k: Kdf) -> Result<Zeroizing<[u8; 32]>, String> {
    use argon2::{Algorithm, Argon2, Params, Version};
    let params = Params::new(k.m_kib, k.t, k.p, Some(32)).map_err(|_| "параметры".to_string())?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(code_digits.as_bytes(), salt, &mut *out)
        .map_err(|_| "ключ".to_string())?;
    Ok(out)
}

/// The header that the cipher authenticates: version, salt and the cost, so that none of them can be swapped.
fn aad(version: u32, salt: &[u8], k: Kdf) -> Vec<u8> {
    let mut a = format!(
        "vaultwarden-mcp-broker/transfer/v{version}/{}/{}/{}/",
        k.m_kib, k.t, k.p
    )
    .into_bytes();
    a.extend_from_slice(salt);
    a
}

/// Encrypts `plain` with the key made from the code.
///
/// # Errors
/// When the cipher or the derivation fails.
pub fn seal(
    code_digits: &str,
    salt: &[u8],
    k: Kdf,
    plain: &[u8],
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let key = derive(code_digits, salt, k)?;
    let nonce_bytes =
        daemon::fsutil::random_bytes(NONCE_LEN).map_err(|_| "случайные числа".to_string())?;
    let unbound = UnboundKey::new(&AES_256_GCM, &*key).map_err(|_| "ключ".to_string())?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(&nonce_bytes).map_err(|_| "nonce".to_string())?;
    let mut buf = plain.to_vec();
    key.seal_in_place_append_tag(nonce, Aad::from(aad(PROTOCOL, salt, k)), &mut buf)
        .map_err(|_| "шифрование".to_string())?;
    Ok((nonce_bytes, buf))
}

/// Opens a blob; `None` when the code is wrong or anything in the blob or the header was changed.
#[must_use]
pub fn open(
    code_digits: &str,
    salt: &[u8],
    k: Kdf,
    nonce: &[u8],
    ct: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let key = derive(code_digits, salt, k).ok()?;
    let unbound = UnboundKey::new(&AES_256_GCM, &*key).ok()?;
    let key = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = Zeroizing::new(ct.to_vec());
    let n = key
        .open_in_place(nonce, Aad::from(aad(PROTOCOL, salt, k)), &mut buf)
        .ok()?
        .len();
    buf.truncate(n);
    Some(buf)
}

/// The digits of a code the person typed (spaces and dashes are allowed); `None` unless there are 8.
#[must_use]
pub fn code_digits(typed: &str) -> Option<String> {
    let d: String = typed.chars().filter(char::is_ascii_digit).collect();
    let others = typed
        .chars()
        .any(|c| !c.is_ascii_digit() && c != ' ' && c != '-' && c != '\t');
    (d.len() == CODE_DIGITS && !others).then_some(d)
}

/// A fresh code: 8 digits, drawn without bias.
fn new_code() -> Result<String, String> {
    let mut digits = String::new();
    while digits.len() < CODE_DIGITS {
        let b = daemon::fsutil::random_bytes(16).map_err(|_| "случайные числа".to_string())?;
        for x in b {
            // 250 is the largest multiple of 10 below 256
            if x < 250 && digits.len() < CODE_DIGITS {
                digits.push(char::from(b'0' + x % 10));
            }
        }
    }
    Ok(digits)
}

/// "1234 5678".
#[must_use]
pub fn show_code(digits: &str) -> String {
    format!("{} {}", &digits[..4], &digits[4..])
}

fn frame(v: &Value) -> Vec<u8> {
    let mut s = String::from(PREFIX);
    s.push_str(&v.to_string());
    s.push('\n');
    s.into_bytes()
}

/// Reads the next protocol line: other lines before the first one are skipped.
async fn read_frame<R: AsyncBufRead + Unpin>(r: &mut R) -> Result<Value, String> {
    let mut noise = 0usize;
    loop {
        let mut line = String::new();
        let n = tokio::time::timeout(STEP_TIMEOUT, r.take(MAX_FRAME as u64).read_line(&mut line))
            .await
            .map_err(|_| "ответа нет слишком долго".to_string())?
            .map_err(|_| "обрыв связи".to_string())?;
        if n == 0 {
            return Err("связь закрыта".into());
        }
        if let Some(rest) = line.trim_end().strip_prefix(PREFIX) {
            return serde_json::from_str(rest).map_err(|_| "ответ не распознан".to_string());
        }
        noise += 1;
        if noise > MAX_NOISE {
            return Err("на другом конце запущено не то, что нужно".into());
        }
    }
}

fn b64(v: &Value, k: &str) -> Option<Vec<u8>> {
    STANDARD.decode(v.get(k)?.as_str()?).ok()
}

/// Options of `receive`.
#[derive(Clone, Debug)]
pub struct ReceiveOpts {
    /// `--days`: the receiver's own cap on how long the key is kept.
    pub days: Option<u32>,
    /// The cost of the derivation (tests lower it).
    pub kdf: Kdf,
}

impl Default for ReceiveOpts {
    fn default() -> Self {
        ReceiveOpts {
            days: None,
            kdf: KDF,
        }
    }
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

async fn send_frame<W: AsyncWrite + Unpin>(w: &mut W, v: &Value) -> Result<(), String> {
    w.write_all(&frame(v))
        .await
        .map_err(|_| "обрыв связи".to_string())?;
    w.flush().await.map_err(|_| "обрыв связи".to_string())
}

/// `vaultwarden-mcp-broker receive`, on the machine that gets the key. `input` and `output` are the standard input and
/// output of the process (the pipes of ssh); the person's messages go to `term`'s standard error.
pub async fn receive<R, W>(
    client: &Arc<DaemonClient>,
    term: &mut dyn Term,
    input: &mut R,
    output: &mut W,
    opts: &ReceiveOpts,
) -> i32
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let st = Style::new(term.color());
    let w = term.width();
    // is a person at this end allowed to do this at all: before any code is shown
    if let Err(f) = call(client, term, "cli_receive_begin", json!({})).await {
        return report(term, &f);
    }
    let code = match new_code() {
        Ok(c) => c,
        Err(e) => {
            term.err(&para(&format!("Не удалось подготовить передачу: {e}"), w));
            return EXIT_FAIL;
        }
    };
    let Ok(salt) = daemon::fsutil::random_bytes(16) else {
        return EXIT_FAIL;
    };
    let k = opts.kdf;
    let hello = json!({
        "t": "hello", "v": PROTOCOL,
        "salt": STANDARD.encode(&salt),
        "m": k.m_kib, "it": k.t, "p": k.p,
    });
    if send_frame(output, &hello).await.is_err() {
        return EXIT_FAIL;
    }
    term.err(&format!(
        "{}{}",
        styled(&format!("Код подтверждения: {}", show_code(&code)), w, |l| st.bold(l)),
        para(
            "Введите его на машине, с которой передаёте вход: команда `vaultwarden-mcp-broker send` спросит код. Код действует один раз.",
            w
        )
    ));
    let msg = match read_frame(input).await {
        Ok(m) => m,
        Err(e) => {
            term.err(&para(&format!("Вход не получен: {e}."), w));
            return EXIT_FAIL;
        }
    };
    let (Some(nonce), Some(ct)) = (b64(&msg, "nonce"), b64(&msg, "ct")) else {
        let _ = send_frame(
            output,
            &json!({"t": "result", "ok": false, "message": "Передача повреждена"}),
        )
        .await;
        term.err(&para("Передача повреждена.", w));
        return EXIT_FAIL;
    };
    if s_of(&msg, "t") != "blob"
        || msg.get("v").and_then(Value::as_u64) != Some(u64::from(PROTOCOL))
    {
        let _ = send_frame(
            output,
            &json!({"t": "result", "ok": false, "message": "Версия передачи не поддерживается"}),
        )
        .await;
        term.err(&para(
            "Версия передачи не поддерживается: обновите брокер на обеих машинах.",
            w,
        ));
        return EXIT_FAIL;
    }
    let Some(plain) = open(&code, &salt, k, &nonce, &ct) else {
        let _ = send_frame(
            output,
            &json!({"t": "result", "ok": false, "message": "Код не подошёл"}),
        )
        .await;
        term.err(&styled(
            "Код не подошёл или передача изменена по дороге: вход не принят. Запустите передачу заново.",
            w,
            |l| st.alarm(l),
        ));
        return EXIT_FAIL;
    };
    let blob_b64 = Zeroizing::new(STANDARD.encode(&*plain));
    drop(plain);
    // the call wipes the strings of its parameters when it is done
    let r = call(
        client,
        term,
        "cli_import",
        json!({"blob": (*blob_b64).clone(), "days": opts.days}),
    )
    .await;
    match r {
        Ok(r) => {
            let until = match r.get("expires_at").and_then(Value::as_str) {
                Some(t) => format!("до {}", human_time(t)),
                None => "до перезапуска брокера".to_string(),
            };
            let _ = send_frame(
                output,
                &json!({"t": "result", "ok": true, "expires_at": r.get("expires_at"), "message": format!("Хранилище разблокировано {until}")}),
            )
            .await;
            term.err(&styled(
                &format!("Разблокировано {until}"),
                w,
                |l| st.good(l),
            ));
            if let Some(wn) = r.get("warning").and_then(Value::as_str) {
                term.err(&styled(wn, w, |l| st.warn(l)));
            }
            EXIT_OK
        }
        Err(f) => {
            let text = match &f {
                Fail::Refused { message, .. } if !message.is_empty() => message.clone(),
                Fail::Human => {
                    "Это действие выполняет человек: запустите команду в своём терминале"
                        .to_string()
                }
                _ => "Брокер не принял вход".to_string(),
            };
            let _ = send_frame(
                output,
                &json!({"t": "result", "ok": false, "message": text}),
            )
            .await;
            report(term, &f)
        }
    }
}

/// Options of `send`.
#[derive(Clone, Debug)]
pub struct SendOpts {
    /// `--days`: how long the key may be kept at the other end (at most what this machine keeps it).
    pub days: Option<u32>,
}

/// `vaultwarden-mcp-broker send`, on the laptop. `input` and `output` are the standard output and input of the ssh process
/// that runs `receive` over there.
pub async fn send<R, W>(
    client: &Arc<DaemonClient>,
    term: &mut dyn Term,
    input: &mut R,
    output: &mut W,
    opts: &SendOpts,
) -> i32
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let st = Style::new(term.color());
    let w = term.width();
    let hello = match read_frame(input).await {
        Ok(m) => m,
        Err(e) => {
            term.err(&para(&format!("Удалённая сторона не ответила: {e}. Проверьте, что на ней установлен брокер и команда `vaultwarden-mcp-broker` находится в PATH."), w));
            return EXIT_FAIL;
        }
    };
    let (Some(salt), true) = (
        b64(&hello, "salt"),
        s_of(&hello, "t") == "hello"
            && hello.get("v").and_then(Value::as_u64) == Some(u64::from(PROTOCOL)),
    ) else {
        term.err(&para(
            "Удалённая сторона ответила не так, как ожидалось: версии брокера не совпадают.",
            w,
        ));
        return EXIT_FAIL;
    };
    let get = |k: &str| {
        hello
            .get(k)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    let (Some(m), Some(it), Some(p)) = (get("m"), get("it"), get("p")) else {
        term.err(&para("Удалённая сторона прислала неполные параметры.", w));
        return EXIT_FAIL;
    };
    let k = Kdf { m_kib: m, t: it, p };
    // a hostile or broken remote must not make the laptop derive the key cheaply (it would make the code easy to
    // guess) or burn its memory; a development build takes the cheap parameters of the tests
    let cost_ok = daemon::DEV_ENV
        || (k.m_kib >= KDF_FLOOR.m_kib
            && k.t >= KDF_FLOOR.t
            && k.m_kib <= KDF_CEIL_MEM
            && (1..=4).contains(&k.p)
            && k.t <= 10);
    if salt.len() != 16 || !cost_ok {
        term.err(&para(
            "Удалённая сторона прислала недопустимые параметры шифрования: передача остановлена.",
            w,
        ));
        return EXIT_FAIL;
    }
    // the code is on the screen: ssh brings the standard error of `receive` to this terminal
    term.out(&para(
        "На удалённой машине показан код подтверждения (8 цифр, строка «Код подтверждения» выше).",
        w,
    ));
    let mut tries = 0;
    let digits = loop {
        term.out("Введите код: ");
        match term.read_line(None) {
            Line::Text(t) => match code_digits(&t) {
                Some(d) => break d,
                None => {
                    tries += 1;
                    if tries >= 3 {
                        term.err(&para("Код — 8 цифр. Передача остановлена.", w));
                        return EXIT_USAGE;
                    }
                    term.out("Код — 8 цифр, например 1234 5678.\n");
                }
            },
            _ => return EXIT_FAIL,
        }
    };
    let mut r = match call(client, term, "cli_export", json!({"days": opts.days})).await {
        Ok(r) => r,
        Err(f) => return report(term, &f),
    };
    let Some(blob_b64) = r
        .get("blob")
        .and_then(Value::as_str)
        .map(|s| Zeroizing::new(s.to_string()))
    else {
        term.err(&para("Брокер не отдал вход.", w));
        return EXIT_FAIL;
    };
    crate::wipe(&mut r);
    let Ok(plain) = STANDARD.decode(blob_b64.as_bytes()).map(Zeroizing::new) else {
        return EXIT_FAIL;
    };
    let (nonce, ct) = match seal(&digits, &salt, k, &plain) {
        Ok(x) => x,
        Err(e) => {
            term.err(&para(&format!("Не удалось зашифровать: {e}."), w));
            return EXIT_FAIL;
        }
    };
    drop(plain);
    let msg = json!({"t": "blob", "v": PROTOCOL, "nonce": STANDARD.encode(&nonce), "ct": STANDARD.encode(&ct)});
    if send_frame(output, &msg).await.is_err() {
        term.err(&para("Связь оборвалась до передачи.", w));
        return EXIT_FAIL;
    }
    match read_frame(input).await {
        Ok(res) if res.get("ok").and_then(Value::as_bool) == Some(true) => {
            term.out(&styled(s_of(&res, "message"), w, |l| st.good(l)));
            EXIT_OK
        }
        Ok(res) => {
            term.err(&para(
                &format!(
                    "Удалённая сторона не приняла вход: {}.",
                    s_of(&res, "message")
                ),
                w,
            ));
            EXIT_FAIL
        }
        Err(e) => {
            term.err(&para(&format!("Ответа удалённой стороны нет: {e}. Проверьте состояние командой `vaultwarden-mcp-broker status` на ней."), w));
            EXIT_FAIL
        }
    }
}

/// How `send` starts ssh: the program (`ssh`, or the debug override), the arguments of the person, the target and
/// the command on the other side.
#[derive(Clone, Debug)]
pub struct SshSpec {
    /// The ssh program.
    pub program: String,
    /// The target (`user@host`).
    pub target: String,
    /// Arguments for ssh typed after `--`.
    pub ssh_args: Vec<String>,
    /// The broker on the other side.
    pub remote_bin: String,
    /// `--days` for `receive` over there.
    pub days: Option<u32>,
}

/// The arguments of the ssh process: no terminal (the pipes must stay binary clean), the arguments of the person,
/// the target and the command.
#[must_use]
pub fn ssh_args(spec: &SshSpec) -> Vec<String> {
    let mut a = vec!["-T".to_string()];
    a.extend(spec.ssh_args.iter().cloned());
    a.push(spec.target.clone());
    a.push(spec.remote_bin.clone());
    a.push("receive".into());
    if let Some(d) = spec.days {
        a.push("--days".into());
        a.push(d.to_string());
    }
    a
}

/// `vaultwarden-mcp-broker send <target>`: checks, starts ssh and runs [`send`] over its pipes.
pub async fn send_over_ssh(
    client: &Arc<DaemonClient>,
    term: &mut dyn Term,
    spec: &SshSpec,
    opts: &SendOpts,
) -> i32 {
    let w = term.width();
    if let Err(f) = require_terminal(term) {
        return report(term, &f);
    }
    // a person at a terminal, and the key must be there, before anything is started
    match call(client, term, "cli_send_begin", json!({})).await {
        Ok(s) if s_of(&s, "state") == "unlocked" => {}
        Ok(_) => {
            term.err(&para("На этом компьютере хранилище заблокировано: передавать нечего. Сначала `vaultwarden-mcp-broker unlock`.", w));
            return EXIT_FAIL;
        }
        Err(f) => return report(term, &f),
    }
    let mut cmd = tokio::process::Command::new(&spec.program);
    cmd.args(ssh_args(spec))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            term.err(&para(
                &format!(
                    "Не удалось запустить {}: {}. Установите клиент OpenSSH.",
                    spec.program,
                    io_text(&e)
                ),
                w,
            ));
            return EXIT_FAIL;
        }
    };
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return EXIT_FAIL;
    };
    let mut reader = tokio::io::BufReader::new(stdout);
    let code = send(client, term, &mut reader, &mut stdin, opts).await;
    drop(stdin);
    // ssh ends by itself once `receive` has answered; do not wait for it forever
    if tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
    code
}

fn io_text(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => "программа не найдена".to_string(),
        _ => "запуск не удался".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: Kdf = Kdf {
        m_kib: 64,
        t: 1,
        p: 1,
    };

    #[test]
    fn seal_and_open_round_trip_and_a_wrong_code_fails() {
        let salt = [7u8; 16];
        let (nonce, ct) = seal("12345678", &salt, FAST, b"session").unwrap();
        assert_eq!(
            &**open("12345678", &salt, FAST, &nonce, &ct).unwrap(),
            b"session"
        );
        assert!(open("12345679", &salt, FAST, &nonce, &ct).is_none());
        // the salt and the cost belong to the header: a swap breaks the blob
        assert!(open("12345678", &[8u8; 16], FAST, &nonce, &ct).is_none());
        assert!(open("12345678", &salt, Kdf { t: 2, ..FAST }, &nonce, &ct).is_none());
        let mut bad = ct.clone();
        bad[0] ^= 1;
        assert!(open("12345678", &salt, FAST, &nonce, &bad).is_none());
    }

    #[test]
    fn the_code_is_eight_digits_in_any_spacing() {
        assert_eq!(code_digits("1234 5678").as_deref(), Some("12345678"));
        assert_eq!(code_digits(" 1234-5678 ").as_deref(), Some("12345678"));
        assert_eq!(code_digits("1234567"), None);
        assert_eq!(code_digits("123456789"), None);
        assert_eq!(code_digits("1234 567a"), None);
        let c = new_code().unwrap();
        assert_eq!(c.len(), CODE_DIGITS);
        assert!(c.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(show_code("12345678"), "1234 5678");
    }

    #[test]
    fn ssh_gets_no_terminal_the_arguments_of_the_person_and_the_command() {
        let spec = SshSpec {
            program: "ssh".into(),
            target: "me@host".into(),
            ssh_args: vec!["-p".into(), "2222".into()],
            remote_bin: "vaultwarden-mcp-broker".into(),
            days: Some(3),
        };
        assert_eq!(
            ssh_args(&spec),
            [
                "-T",
                "-p",
                "2222",
                "me@host",
                "vaultwarden-mcp-broker",
                "receive",
                "--days",
                "3"
            ]
        );
    }
}
