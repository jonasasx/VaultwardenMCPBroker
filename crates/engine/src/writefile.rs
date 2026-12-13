//! The `write_file` tool: a template with placeholders becomes a file (`.env`, netrc, JSON). The answer holds the
//! path and size, and the SHA-256 only when the template has no placeholders (the hash of a file that is one
//! secret is a hash of that secret). Dangerous destinations are refused.
//!
//! The file is created without following links: a new file is created exclusively (`create_new`), an existing one
//! is replaced by renaming a freshly created temporary file over it. The target folder is checked again after it
//! was created, so a folder that turned out to be a junction into a forbidden place is not written to. On Windows
//! the file gets a DACL for the current user only (on Unix the mode is 0600).

use std::ffi::OsString;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use zeroize::Zeroizing;

use crate::encode::hex;
use crate::engine::{Engine, RenderMode, ToolErr, decode_args, fail};
use crate::json::Json;
use crate::placeholder::has_placeholder;
use crate::types::{ACTION_WRITE, CallDetails, Event, preview_text};

/// File names that are never written (shell profiles, agent settings, ssh, tool configuration that runs code).
const NAMES_DENY: [&str; 14] = [
    "authorized_keys",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".envrc",
    ".gitconfig",
    "profile.ps1",
    "microsoft.powershell_profile.ps1",
    ".mcp.json",
    "claude.md",
    "agents.md",
    "config.toml",
];

/// Runs of folder names that are never written into (matched against consecutive path components, lower case).
const RUNS_DENY: [&[&str]; 10] = [
    &[".git", "hooks"],
    &[".claude"],
    &[".codex"],
    &[".qwen"],
    &[".cursor"],
    &[".ssh"],
    &[".vscode", "tasks.json"],
    &[".github", "workflows"],
    &["start menu", "programs", "startup"],
    &["appdata", "roaming", "microsoft", "windows"],
];

/// Windows device names (a file called like this is a device, whatever the extension).
const DEVICE_NAMES: [&str; 28] = [
    "con", "prn", "aux", "nul", "conin$", "conout$", "com1", "com2", "com3", "com4", "com5",
    "com6", "com7", "com8", "com9", "com¹", "com²", "com³", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5",
    "lpt6", "lpt7", "lpt8", "lpt9", "clock$",
];

/// Lexical normalisation like Go's `filepath.Clean`: no `.`, `..` resolved without touching the file system.
#[must_use]
pub fn clean_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Prefix(_) | Component::RootDir => out.push(c.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::Prefix(_) | Component::RootDir) => {}
                _ => out.push(".."),
            },
            Component::Normal(n) => out.push(n),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// The real path of the deepest existing ancestor (symlinks and junctions resolved) plus the rest of the path.
fn realish(p: &Path) -> PathBuf {
    let mut cur = clean_path(p);
    let mut rest: Vec<OsString> = Vec::new();
    while std::fs::symlink_metadata(&cur).is_err() {
        let (Some(up), Some(name)) = (
            cur.parent().map(Path::to_path_buf),
            cur.file_name().map(OsString::from),
        ) else {
            break;
        };
        rest.push(name);
        cur = up;
    }
    if let Ok(r) = dunce::canonicalize(&cur) {
        cur = r;
    }
    for r in rest.iter().rev() {
        cur.push(r);
    }
    cur
}

fn norm_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// The components of a path, lower case. On Windows the name is what the file system will see: trailing dots
/// and spaces are dropped.
fn components_of(p: &Path) -> Vec<String> {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(n) => {
                let s = n.to_string_lossy().to_lowercase();
                Some(if cfg!(windows) {
                    s.trim_end_matches(['.', ' ']).to_string()
                } else {
                    s
                })
            }
            _ => None,
        })
        .collect()
}

/// `:` followed by anything but a separator: an NTFS alternate data stream.
fn has_stream(rest: &str) -> bool {
    let b = rest.as_bytes();
    (0..b.len()).any(|i| b[i] == b':' && i + 1 < b.len() && b[i + 1] != b'\\' && b[i + 1] != b'/')
}

/// A short (8.3) name such as `CLAUDE~1.MD`: it can stand for a long name that is on the deny list.
fn is_short_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("");
    stem.rfind('~').is_some_and(|i| {
        i > 0 && i + 1 < stem.len() && stem[i + 1..].bytes().all(|b| b.is_ascii_digit())
    })
}

/// A Windows file name the system would read differently from how it is spelled, or that is a device.
fn windows_name_problem(name: &str) -> Option<&'static str> {
    if name.ends_with('.') || name.ends_with(' ') {
        return Some(
            "имя заканчивается точкой или пробелом (Windows отбросит их и запишет другой файл)",
        );
    }
    if name
        .chars()
        .any(|c| c.is_control() || "<>\"|?*".contains(c))
    {
        return Some("недопустимый символ в имени");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_lowercase();
    if DEVICE_NAMES.contains(&stem.as_str()) {
        return Some("имя зарезервировано Windows (устройство CON, NUL, COM1 и подобные)");
    }
    if is_short_name(name) {
        return Some("короткие имена 8.3 не допускаются: назови файл полным именем");
    }
    None
}

/// Everything about a destination that can be decided without the file system changing under it: the deny lists
/// and the folders of the broker itself.
struct PathPolicy {
    own: Vec<String>,
    sync_roots: Vec<String>,
}

impl PathPolicy {
    fn new(own_paths: Vec<PathBuf>) -> Self {
        let mut own = own_paths;
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            own.push(dir.to_path_buf());
        }
        if let Some(la) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let la = PathBuf::from(la);
            own.push(la.join("vaultwarden-mcp-broker"));
            own.push(la.join("Programs").join("vaultwarden-mcp-broker"));
        }
        let own = own
            .into_iter()
            .filter(|o| !o.as_os_str().is_empty())
            .map(|o| norm_path(&realish(&o)))
            .collect();
        let sync_roots = std::env::vars_os()
            .filter(|(k, v)| {
                k.to_string_lossy().to_lowercase().starts_with("onedrive") && !v.is_empty()
            })
            .map(|(_, v)| norm_path(&realish(Path::new(&v))))
            .collect();
        PathPolicy { own, sync_roots }
    }

    /// Why `real` (an absolute path with links resolved) must not be written, or `None`.
    fn deny_reason(&self, real: &Path) -> Option<String> {
        let comps = components_of(real);
        if let Some(base) = comps.last()
            && NAMES_DENY.contains(&base.as_str())
        {
            return Some(
                "имя файла в списке запрета (профиль оболочки, настройка агента или ssh)".into(),
            );
        }
        for run in RUNS_DENY {
            if comps
                .windows(run.len())
                .any(|w| w.iter().zip(run.iter()).all(|(a, b)| a == b))
            {
                return Some(format!("каталог в списке запрета ({})", run.join("/")));
            }
        }
        if comps
            .iter()
            .any(|c| c == "windows" || c == "programdata" || c.starts_with("program files"))
        {
            return Some("системный каталог (Windows, Program Files, ProgramData)".into());
        }
        let norm = format!("{}/", norm_path(real));
        for o in &self.own {
            if norm.starts_with(&format!("{o}/")) {
                return Some("путь — собственные файлы или каталог брокера".into());
            }
        }
        for o in &self.sync_roots {
            if norm.starts_with(&format!("{o}/")) {
                return Some("путь внутри папки синхронизации (OneDrive)".into());
            }
        }
        None
    }
}

impl Engine {
    /// Why `p` must not be written, or `None` if it may. The second part of the answer is the policy to apply
    /// again after the folder was created.
    async fn guard_path(&self, p: &str) -> (Option<String>, PathPolicy) {
        let policy = PathPolicy::new(self.own_paths());
        let path = Path::new(p);
        if p.is_empty() || !path.is_absolute() {
            return (Some("путь должен быть абсолютным".into()), policy);
        }
        if p.starts_with(r"\\") || p.starts_with("//") {
            return (Some("UNC и служебные пути не допускаются".into()), policy);
        }
        let rest = if cfg!(windows) && p.len() >= 2 && p.as_bytes()[1] == b':' {
            &p[2..]
        } else {
            p
        };
        if has_stream(rest) {
            return (
                Some("альтернативные потоки данных не допускаются".into()),
                policy,
            );
        }
        let real = realish(path);
        if cfg!(windows) {
            // the resolved path has the long names of what exists, and the names as typed for the rest
            for c in real.components() {
                if let Component::Normal(n) = c
                    && let Some(why) = windows_name_problem(&n.to_string_lossy())
                {
                    return (Some(why.into()), policy);
                }
            }
        }
        if let Some(why) = policy.deny_reason(&real) {
            return (Some(why), policy);
        }
        // inside a git work tree the file must be ignored, otherwise a commit would publish the secret
        let mut d = real.parent().map(Path::to_path_buf);
        let mut repo = None;
        while let Some(dir) = d {
            if dir.join(".git").exists() {
                repo = Some(dir);
                break;
            }
            d = dir.parent().map(Path::to_path_buf);
        }
        if let Some(repo) = repo {
            let mut c = tokio::process::Command::new("git");
            c.arg("-C")
                .arg(&repo)
                .args(["check-ignore", "-q", "--"])
                .arg(&real);
            c.stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .stdin(std::process::Stdio::null());
            crate::proc::hide_window(&mut c);
            match c.status().await {
                Ok(s) if s.success() => {}
                Ok(s) if s.code() == Some(1) => {
                    return (Some("путь в рабочем дереве git и не закрыт .gitignore (коммит опубликует секрет)".into()), policy);
                }
                _ => {
                    return (
                        Some("не удалось проверить .gitignore (git недоступен)".into()),
                        policy,
                    );
                }
            }
        }
        (None, policy)
    }

    pub(crate) async fn write_file(&self, raw: &[u8]) -> Result<String, ToolErr> {
        let a = decode_args(raw)?;
        let Some(Json::Str(tpl)) = a.get("template") else {
            return Err(fail("template обязателен и должен быть строкой"));
        };
        let path = match a.get("path") {
            None | Some(Json::Null) => String::new(),
            Some(Json::Str(s)) => s.clone(),
            Some(_) => return Err(fail("некорректные аргументы: path должен быть строкой")),
        };
        let overwrite = match a.get("overwrite") {
            None | Some(Json::Null) => false,
            Some(Json::Bool(b)) => *b,
            Some(_) => {
                return Err(fail(
                    "некорректные аргументы: overwrite должен быть булевым",
                ));
            }
        };
        let (bad, policy) = self.guard_path(&path).await;
        if let Some(bad) = bad {
            return Err(fail(format!("путь отклонён: {bad}")));
        }
        let mut l = self.lease();
        l.set_context(ACTION_WRITE, "", "");
        l.set_details(CallDetails {
            file_path: path.clone(),
            template_preview: preview_text(tpl),
            ..CallDetails::default()
        });
        let content = l.render_bytes(tpl, RenderMode::Raw, "template").await?;
        let decision = match l.authorize(ACTION_WRITE, "", "").await {
            Ok(d) => d,
            Err(err) => {
                if let ToolErr::Denied(reason) = &err {
                    self.audit(Event {
                        tool: ACTION_WRITE.into(),
                        path: path.clone(),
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
        let existed = std::fs::symlink_metadata(&path).is_ok();
        if existed && !overwrite {
            return Err(fail("файл существует; передай overwrite: true"));
        }
        if existed && std::fs::metadata(&path).is_ok_and(|m| m.is_dir()) {
            return Err(fail("путь — каталог"));
        }
        let size = content.len();
        // the hash of a file that consists of a secret is the hash of the secret: not given out
        let sum = if has_placeholder(tpl) {
            String::new()
        } else {
            hex(&crate::sha256(&content))
        };
        let target = PathBuf::from(&path);
        let res = tokio::task::spawn_blocking(move || {
            write_blocking(&target, &content, overwrite, &policy)
        })
        .await;
        match res {
            Ok(Ok(())) => {}
            Ok(Err(msg)) => return Err(fail(msg)),
            Err(_) => return Err(fail("не удалось записать файл")),
        }
        self.audit(Event {
            tool: ACTION_WRITE.into(),
            path: path.clone(),
            bytes: size,
            sha256: sum.clone(),
            placeholders: l.used(),
            decision,
            status: "ok".into(),
            overwritten: existed,
            ..Event::default()
        });
        let mut out = serde_json::json!({ "path": path, "bytes": size, "overwritten": existed });
        if !sum.is_empty() {
            out["sha256"] = serde_json::Value::String(sum);
        }
        Ok(out.to_string())
    }
}

fn temp_name() -> String {
    let mut b = [0u8; 8];
    let _ = std::fs::File::open(if cfg!(windows) { "NUL" } else { "/dev/urandom" })
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut b));
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(".sb-{:x}-{}.tmp", t, hex(&b))
}

/// Creates the folders (0700), then checks them again, then creates the file with owner-only rights and writes
/// `content`. A new file is created exclusively; an existing one is replaced by a renamed temporary file.
fn write_blocking(
    target: &Path,
    content: &Zeroizing<Vec<u8>>,
    overwrite: bool,
    policy: &PathPolicy,
) -> Result<(), &'static str> {
    let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else {
        return Err("путь не годится для записи");
    };
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir).map_err(|_| "не удалось создать каталог")?;
    // the folder exists now: a junction or a link in the path shows up in its real path
    let real_dir = dunce::canonicalize(dir).map_err(|_| "не удалось проверить каталог")?;
    let final_path = real_dir.join(name);
    if policy.deny_reason(&final_path).is_some() {
        return Err("путь отклонён: каталог оказался ссылкой на запрещённое место");
    }
    let open_new = |p: &Path| -> std::io::Result<std::fs::File> {
        let mut oo = std::fs::OpenOptions::new();
        oo.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            oo.mode(0o600);
        }
        let f = oo.open(p)?;
        if let Err(e) = crate::ownacl::restrict_to_owner(p) {
            drop(f);
            let _ = std::fs::remove_file(p);
            return Err(e);
        }
        Ok(f)
    };
    if overwrite && std::fs::symlink_metadata(&final_path).is_ok() {
        let tmp = real_dir.join(temp_name());
        let mut f = open_new(&tmp).map_err(|_| "не удалось открыть файл для записи")?;
        let done = f
            .write_all(content)
            .and_then(|()| f.flush())
            .map_err(|_| "не удалось записать файл");
        drop(f);
        if let Err(e) = done {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if std::fs::rename(&tmp, &final_path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err("не удалось заменить файл");
        }
        return Ok(());
    }
    let mut f = open_new(&final_path).map_err(|_| "не удалось открыть файл для записи")?;
    f.write_all(content)
        .map_err(|_| "не удалось записать файл")?;
    f.flush().map_err(|_| "не удалось записать файл")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_like_go() {
        let c = |s: &str| {
            clean_path(Path::new(s))
                .to_string_lossy()
                .replace('\\', "/")
        };
        assert_eq!(c("a/b/../c/./d"), "a/c/d");
        assert_eq!(c("a/../.."), "..");
        assert_eq!(c(""), ".");
        if cfg!(windows) {
            assert_eq!(c(r"C:\a\..\..\b"), "C:/b");
        }
    }

    #[test]
    fn streams() {
        assert!(has_stream(r"\dir\f.txt:stream"));
        assert!(!has_stream(r"\dir\f.txt"));
        assert!(!has_stream(r"\dir\f.txt:"));
    }

    #[test]
    fn windows_names() {
        for bad in [
            "CLAUDE.md.",
            ".mcp.json ",
            "nul",
            "NUL.txt",
            "Com1",
            "lpt9.log",
            "CON",
            "CLAUDE~1.MD",
            "PROGRA~1",
            "a|b",
            "x?",
        ] {
            assert!(windows_name_problem(bad).is_some(), "{bad}");
        }
        for ok in [
            "notes.txt",
            ".env",
            "console.log",
            "my~file.txt",
            "a~b",
            "com10.txt",
        ] {
            assert!(windows_name_problem(ok).is_none(), "{ok}");
        }
    }

    #[test]
    fn deny_lists_on_components() {
        let p = PathPolicy {
            own: vec![],
            sync_roots: vec![],
        };
        let d = |s: &str| p.deny_reason(Path::new(s)).is_some();
        assert!(d("/home/u/.ssh/config"));
        assert!(d("/home/u/proj/.git/hooks/pre-commit"));
        assert!(d("/home/u/.claude/settings.json"));
        assert!(d("/home/u/.codex/x"));
        assert!(d("/home/u/.qwen/x"));
        assert!(d("/home/u/.cursor/mcp.json"));
        assert!(d("/home/u/proj/.vscode/tasks.json"));
        assert!(d("/home/u/proj/.github/workflows/ci.yml"));
        assert!(d("/home/u/.zshenv"));
        assert!(d("/home/u/proj/.envrc"));
        assert!(d("/home/u/.gitconfig"));
        assert!(d("/home/u/proj/CLAUDE.md"));
        assert!(d(
            "C:/Users/u/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/x.bat"
        ));
        assert!(d("C:/Program Files (x86)/x/y.txt"));
        assert!(d("C:/Windows/System32/x.txt"));
        assert!(!d("/home/u/proj/.env"));
        assert!(!d("/home/u/proj/.vscode/settings.json"));
        assert!(!d("/home/u/.claudette/x"));
        assert!(!d("/home/u/proj/.gitignore"));
    }

    #[test]
    fn own_folders_are_denied() {
        let p = PathPolicy {
            own: vec!["c:/users/u/appdata/local/vaultwarden-mcp-broker".into()],
            sync_roots: vec![],
        };
        assert!(
            p.deny_reason(Path::new(
                "C:/Users/u/AppData/Local/vaultwarden-mcp-broker/settings.json"
            ))
            .is_some()
        );
        assert!(
            p.deny_reason(Path::new(
                "C:/Users/u/AppData/Local/vaultwarden-mcp-broker2/x"
            ))
            .is_none()
        );
    }

    fn policy() -> PathPolicy {
        PathPolicy {
            own: vec![],
            sync_roots: vec![],
        }
    }

    #[test]
    fn a_new_file_is_created_exclusively() {
        let dir = crate::testkit::tmp_dir();
        let f = dir.join("a.env");
        let c = Zeroizing::new(b"one".to_vec());
        write_blocking(&f, &c, false, &policy()).unwrap();
        let err =
            write_blocking(&f, &Zeroizing::new(b"two".to_vec()), false, &policy()).unwrap_err();
        assert!(err.contains("открыть"), "{err}");
        assert_eq!(std::fs::read(&f).unwrap(), b"one");
        // an overwrite goes through a temporary file that does not stay
        write_blocking(&f, &Zeroizing::new(b"three".to_vec()), true, &policy()).unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"three");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// The folder was checked before it was created; a junction put in its place meanwhile is seen after.
    #[cfg(windows)]
    #[test]
    fn a_junction_to_a_forbidden_folder_is_caught_after_the_folder_exists() {
        let dir = crate::testkit::tmp_dir();
        let target = dir.join("real").join(".claude");
        std::fs::create_dir_all(&target).unwrap();
        let link = dir.join("link");
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(made, "mklink /J failed");
        let p = PathPolicy {
            own: vec![],
            sync_roots: vec![],
        };
        let err = write_blocking(
            &link.join("settings.json"),
            &Zeroizing::new(b"x".to_vec()),
            false,
            &p,
        )
        .unwrap_err();
        assert!(err.contains("путь отклонён"), "{err}");
        assert!(
            !target.join("settings.json").exists(),
            "nothing may be written through the junction"
        );
        let _ = std::process::Command::new("cmd")
            .args(["/c", "rmdir"])
            .arg(&link)
            .output();
    }
}
