//! The `exec` tool: a shell command with secrets passed only through the environment of the child.
//!
//! A placeholder becomes a reference to an environment variable (`${BW_1}` in bash, `${env:BW_1}` in
//! PowerShell, `%BW_1%` or `!BW_1!` in cmd); the value never appears in the command line that other processes
//! can read.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
#[cfg(windows)]
use zeroize::Zeroize;
use zeroize::Zeroizing;

use crate::encode::{base64_std, hex};
use crate::engine::{
    Engine, Lease, RenderMode, ToolErr, clamp_int, cut_utf8, decode_args, fail, marshal_indent,
    str_of,
};
use crate::json::Json;
use crate::placeholder::parse_placeholders;
use crate::proc::spawn_in_group;
use crate::types::{ACTION_EXEC, CallDetails, Event, Ref, preview_text};

const CAPTURE_LIMIT: usize = 4 << 20;
const DRAIN_AFTER_EXIT: Duration = Duration::from_secs(2);

struct Limited {
    b: Zeroizing<Vec<u8>>,
    over: bool,
}

fn spawn_reader<R: AsyncRead + Unpin + Send + 'static>(
    mut r: R,
    buf: Arc<Mutex<Limited>>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tmp = Zeroizing::new(vec![0u8; 16 * 1024]);
        loop {
            match r.read(&mut tmp).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut g = buf.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = CAPTURE_LIMIT.saturating_sub(g.b.len());
                    if room == 0 {
                        g.over = true;
                    } else if n > room {
                        g.b.extend_from_slice(&tmp[..room]);
                        g.over = true;
                    } else {
                        g.b.extend_from_slice(&tmp[..n]);
                    }
                }
            }
        }
    })
}

/// True if byte `i` of `text` is inside single quotes, where bash and PowerShell expand no variables.
fn in_single_quotes(text: &str, i: usize, shell: &str) -> bool {
    let b = text.as_bytes();
    let (mut sq, mut dq) = (false, false);
    let mut k = 0;
    while k < i && k < b.len() {
        let c = b[k];
        if !sq && ((c == b'\\' && shell == "bash") || (c == b'`' && shell == "powershell")) {
            k += 2;
            continue;
        }
        if c == b'\'' && !dq {
            sq = !sq;
        } else if c == b'"' && !sq {
            dq = !dq;
        }
        k += 1;
    }
    sq
}

/// The command text with references to environment variables, and the variables themselves.
struct EnvCommand {
    text: String,
    env: Vec<(String, Zeroizing<String>)>,
    delayed: bool,
}

impl Lease<'_> {
    async fn render_env(&mut self, t: &str, shell: &str) -> Result<EnvCommand, ToolErr> {
        self.prefetch(t, "command").await?;
        let mut names: HashMap<Ref, String> = HashMap::new();
        let mut env: Vec<(String, Zeroizing<String>)> = Vec::new();
        let mut delayed = false;
        let mut text = String::new();
        let mut last = 0;
        for p in parse_placeholders(t) {
            let Some(s) = self.value(&p.reference) else {
                continue;
            };
            let name = match names.get(&p.reference) {
                Some(n) => n.clone(),
                None => {
                    let n = format!("BW_{}", names.len() + 1);
                    names.insert(p.reference.clone(), n.clone());
                    env.push((
                        n.clone(),
                        Zeroizing::new(String::from_utf8_lossy(s.value.expose()).into_owned()),
                    ));
                    n
                }
            };
            if shell == "cmd" && s.value.expose().iter().any(|c| b"&|<>^\"%!()".contains(c)) {
                delayed = true;
            }
            text.push_str(&t[last..p.start]);
            match shell {
                "powershell" => text.push_str(&format!("${{env:{name}}}")),
                "cmd" => text.push_str(&format!("\u{1}{name}\u{1}")),
                _ => text.push_str(&format!("${{{name}}}")),
            }
            last = p.end;
        }
        text.push_str(&t[last..]);
        if shell == "cmd" {
            for (n, _) in &env {
                let marker = format!("\u{1}{n}\u{1}");
                let repl = if delayed {
                    format!("!{n}!")
                } else {
                    format!("%{n}%")
                };
                text = text.replace(&marker, &repl);
            }
        }
        Ok(EnvCommand { text, env, delayed })
    }
}

fn utf16_base64(s: &str) -> String {
    let mut b = Zeroizing::new(Vec::with_capacity(s.len() * 2));
    for u in s.encode_utf16() {
        b.extend_from_slice(&u.to_le_bytes());
    }
    base64_std(&b)
}

/// Searches `name` in PATH (with PATHEXT on Windows). A name with a directory is checked as is.
pub(crate) fn look_path(name: &str) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_lowercase)
            .collect()
    } else {
        vec![String::new()]
    };
    let try_dir = |dir: &std::path::Path| -> Option<PathBuf> {
        let base = dir.join(name);
        let has_ext = cfg!(windows)
            && base.extension().is_some_and(|e| {
                exts.contains(&format!(".{}", e.to_string_lossy().to_lowercase()))
            });
        if has_ext && base.is_file() {
            return Some(base);
        }
        for e in &exts {
            let cand = if e.is_empty() {
                base.clone()
            } else {
                PathBuf::from(format!("{}{e}", base.display()))
            };
            if cand.is_file() {
                return Some(cand);
            }
        }
        None
    };
    if name.contains(['/', '\\']) {
        return try_dir(std::path::Path::new(""));
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|d| try_dir(&d))
}

/// The environment of the child: the parent's plus the variable of the values. MCP clients often start the
/// broker with a trimmed environment (no PATHEXT: PowerShell then cannot find curl.exe), so the system
/// variables of Windows that are missing get their defaults.
pub(crate) fn apply_child_env(cmd: &mut Command, extra: &[(String, Zeroizing<String>)]) {
    for (k, v) in extra {
        cmd.env(k, v.as_str());
    }
    if cfg!(windows) {
        let has =
            |k: &str| std::env::vars_os().any(|(n, _)| n.to_string_lossy().eq_ignore_ascii_case(k));
        let sr = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let defaults: [(&str, String); 5] = [
            (
                "PATHEXT",
                ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC".into(),
            ),
            ("ComSpec", format!(r"{sr}\System32\cmd.exe")),
            ("windir", sr.clone()),
            ("SystemRoot", sr),
            ("ProgramData", r"C:\ProgramData".into()),
        ];
        for (k, v) in defaults {
            if !has(k) {
                cmd.env(k, v);
            }
        }
    }
}

fn arg_str(a: &Json, key: &str) -> Result<String, ToolErr> {
    match a.get(key) {
        None | Some(Json::Null) => Ok(String::new()),
        Some(Json::Str(s)) => Ok(s.clone()),
        Some(_) => Err(fail(format!(
            "некорректные аргументы: {key} должен быть строкой"
        ))),
    }
}

#[derive(Serialize)]
struct Meta {
    exit_code: i32,
    timed_out: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stdout_truncated: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stderr_truncated: bool,
}

impl Engine {
    /// The bash used by `exec`: the configured one, `BROKER_BASH`, `bash` on Unix, Git Bash on Windows (WSL
    /// bash is deliberately not used).
    ///
    /// # Errors
    /// A message for the agent if no bash is found.
    pub fn find_bash(&self) -> Result<String, ToolErr> {
        if !self.bash.is_empty() {
            return Ok(self.bash.clone());
        }
        // a debug switch: in a release build the environment of the agent cannot choose the shell that gets the secrets
        #[cfg(any(test, feature = "dev-env"))]
        if let Some(p) = std::env::var_os("BROKER_BASH").filter(|p| !p.is_empty()) {
            return Ok(p.to_string_lossy().into_owned());
        }
        if !cfg!(windows) {
            return Ok("bash".to_string());
        }
        let mut cands = vec![
            r"C:\Program Files\Git\bin\bash.exe".to_string(),
            r"C:\Program Files (x86)\Git\bin\bash.exe".to_string(),
        ];
        if let Some(la) = std::env::var_os("LOCALAPPDATA") {
            cands.push(format!(
                r"{}\Programs\Git\bin\bash.exe",
                la.to_string_lossy()
            ));
        }
        cands
            .into_iter()
            .find(|c| std::path::Path::new(c).exists())
            .ok_or_else(|| fail("Git Bash не найден: попроси пользователя установить Git for Windows или задать путь флагом --bash"))
    }

    fn shell_command(&self, shell: &str, text: &str, delayed: bool) -> Result<Command, ToolErr> {
        match shell {
            "bash" => {
                let mut c = Command::new(self.find_bash()?);
                c.arg("-c").arg(text);
                Ok(c)
            }
            "powershell" => {
                let exe = if self.powershell.is_empty() {
                    if cfg!(windows) {
                        "powershell.exe".to_string()
                    } else {
                        "pwsh".to_string()
                    }
                } else {
                    self.powershell.clone()
                };
                let pre = "$ProgressPreference=\"SilentlyContinue\";[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;";
                let encoded = Zeroizing::new(utf16_base64(&format!("{pre}{text}")));
                let mut c = Command::new(exe);
                c.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-OutputFormat",
                    "Text",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-EncodedCommand",
                ]);
                c.arg(encoded.as_str());
                Ok(c)
            }
            _ => cmd_command(text, delayed),
        }
    }

    pub(crate) async fn exec_tool(&self, raw: &[u8]) -> Result<String, ToolErr> {
        let a = decode_args(raw)?;
        let command = arg_str(&a, "command")?;
        if command.is_empty() {
            return Err(fail("command обязателен"));
        }
        let shell = arg_str(&a, "shell")?;
        if !matches!(shell.as_str(), "bash" | "powershell" | "cmd") {
            return Err(fail("shell должен быть bash, powershell или cmd"));
        }
        if shell == "cmd" && !cfg!(windows) {
            return Err(fail("cmd доступен только в Windows"));
        }
        if shell == "powershell"
            && !cfg!(windows)
            && self.powershell.is_empty()
            && look_path("pwsh").is_none()
        {
            return Err(fail("powershell не найден"));
        }
        if shell != "cmd" {
            for p in parse_placeholders(&command) {
                if in_single_quotes(&command, p.start, &shell) {
                    return Err(fail(format!(
                        "плейсхолдер в позиции {} стоит в одинарных кавычках: оболочка не раскрывает там переменные; используй двойные",
                        p.start
                    )));
                }
            }
        }
        if shell == "cmd" && command.contains(['\r', '\n']) {
            return Err(fail(
                "cmd: многострочные команды не поддерживаются; используй bash или powershell",
            ));
        }
        let cwd = arg_str(&a, "cwd")?;
        if !cwd.is_empty() && !std::path::Path::new(&cwd).is_dir() {
            return Err(fail("cwd не существует"));
        }

        let mut l = self.lease();
        l.set_context(ACTION_EXEC, "", "");
        l.set_details(CallDetails {
            command_preview: preview_text(&command),
            ..CallDetails::default()
        });
        let ec = l.render_env(&command, &shell).await?;
        let stdin: Option<Zeroizing<String>> = match a.get("stdin").filter(|v| !v.is_null()) {
            Some(v) => Some(l.render(&str_of(v), RenderMode::Raw, "stdin").await?),
            None => None,
        };
        let decision = match l.authorize(ACTION_EXEC, "", "").await {
            Ok(d) => d,
            Err(err) => {
                if let ToolErr::Denied(reason) = &err {
                    self.audit(Event {
                        tool: ACTION_EXEC.into(),
                        shell: shell.clone(),
                        placeholders: l.used(),
                        status: "denied".into(),
                        decision: "deny".into(),
                        error: format!("denied {reason}"),
                        ..Event::default()
                    });
                }
                return Err(err);
            }
        };
        let timeout = Duration::from_millis(clamp_int(a.get("timeout_ms"), 60_000, 600_000));
        let max_bytes =
            usize::try_from(clamp_int(a.get("max_bytes"), 100_000, 1_000_000)).unwrap_or(100_000);

        let mut cmd = self.shell_command(&shell, &ec.text, ec.delayed)?;
        if !cwd.is_empty() {
            cmd.current_dir(&cwd);
        }
        apply_child_env(&mut cmd, &ec.env);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        let t0 = Instant::now();
        let started = spawn_in_group(cmd, false);
        let mut started = match started {
            Ok(s) => s,
            Err(_) => {
                self.audit(Event {
                    tool: ACTION_EXEC.into(),
                    shell,
                    status: "error".into(),
                    error: "start failed".into(),
                    ..Event::default()
                });
                return Err(fail("не удалось запустить оболочку"));
            }
        };
        // The environment is inherited by the child now; the local copies are wiped on drop of `ec`.
        drop(ec);

        let out_buf = Arc::new(Mutex::new(Limited {
            b: Zeroizing::new(Vec::new()),
            over: false,
        }));
        let err_buf = Arc::new(Mutex::new(Limited {
            b: Zeroizing::new(Vec::new()),
            over: false,
        }));
        let mut readers = Vec::new();
        if let Some(o) = started.child.stdout.take() {
            readers.push(spawn_reader(o, Arc::clone(&out_buf)));
        }
        if let Some(e) = started.child.stderr.take() {
            readers.push(spawn_reader(e, Arc::clone(&err_buf)));
        }
        if let (Some(mut pipe), Some(data)) = (started.child.stdin.take(), stdin) {
            tokio::spawn(async move {
                let _ = pipe.write_all(data.as_bytes()).await;
                let _ = pipe.shutdown().await;
            });
        }

        let mut timed_out = false;
        let status = tokio::select! {
            s = started.child.wait() => s,
            () = tokio::time::sleep(timeout) => {
                timed_out = true;
                started.group.kill();
                started.child.wait().await
            }
        };
        started.group.mark_done();
        // Grandchildren may keep the pipes open: give the readers a moment, then take what has been read.
        let drain = async {
            for r in &mut readers {
                let _ = r.await;
            }
        };
        if tokio::time::timeout(DRAIN_AFTER_EXIT, drain).await.is_err() {
            for r in &readers {
                r.abort();
            }
        }
        let exit = status.ok().and_then(|s| s.code()).unwrap_or(-1);

        let fin = |b: &Arc<Mutex<Limited>>| -> (String, bool) {
            let g = b.lock().unwrap_or_else(PoisonError::into_inner);
            let scrubbed = self.scrub.scrub(&g.b);
            let (s, tr) = cut_utf8(&String::from_utf8_lossy(&scrubbed), max_bytes);
            (s, tr || g.over)
        };
        let (s_out, t_out) = fin(&out_buf);
        let (s_err, t_err) = fin(&err_buf);

        let sum = crate::sha256(command.as_bytes());
        self.audit(Event {
            tool: ACTION_EXEC.into(),
            shell,
            command_sha: hex(&sum),
            command_len: command.len(),
            placeholders: l.used(),
            decision,
            status: if timed_out { "timeout" } else { "ok" }.into(),
            exit: Some(exit),
            timed_out,
            ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
            ..Event::default()
        });
        let meta = Meta {
            exit_code: exit,
            timed_out,
            stdout_truncated: t_out,
            stderr_truncated: t_err,
        };
        Ok(format!(
            "{}\n--- stdout ---\n{s_out}\n--- stderr ---\n{s_err}",
            marshal_indent(&meta)
        ))
    }
}

#[cfg(windows)]
fn cmd_command(text: &str, delayed: bool) -> Result<Command, ToolErr> {
    let comspec =
        std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
    let mut c = Command::new(&comspec);
    let flags = if delayed { "/d /s /v:on " } else { "/d /s " };
    // The command line goes to cmd.exe as is: `/s` strips the outer quotes, the rest is parsed by cmd itself.
    let mut line = Zeroizing::new(format!("{flags}/c \"chcp 65001>nul & {text}\""));
    c.raw_arg(OsString::from(line.as_str()));
    line.zeroize();
    Ok(c)
}

#[cfg(not(windows))]
fn cmd_command(_text: &str, _delayed: bool) -> Result<Command, ToolErr> {
    let _ = OsString::new();
    Err(fail("cmd доступен только в Windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_quotes() {
        let t = "echo 'a' \"{{vw:x}}\" 'b' '{{vw:y}}'";
        let p = parse_placeholders(t);
        assert!(!in_single_quotes(t, p[0].start, "bash"));
        assert!(in_single_quotes(t, p[1].start, "bash"));
        // an escaped quote does not open a string in bash
        let t = r"echo \'{{vw:x}}";
        assert!(!in_single_quotes(t, parse_placeholders(t)[0].start, "bash"));
    }

    #[test]
    fn utf16() {
        assert_eq!(utf16_base64("A"), "QQA=");
    }
}
