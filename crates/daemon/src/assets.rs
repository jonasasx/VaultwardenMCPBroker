//! Static files of the management window.
//!
//! Three sources, in this order:
//! 1. a directory named by `VW_MCP_BROKER_UI_DIR` (development builds only: the files are read from disk on every
//!    request, so a rebuild of the interface shows without rebuilding the daemon; a release build ignores the
//!    variable, because a script of the agent's choosing would run on the origin of the window);
//! 2. the bundle embedded at build time from `ui/dist` (see `build.rs`);
//! 3. the small stub page from `web/`, when there is no bundle.
//!
//! Client-side routes (`/log`, `/settings`, …) answer with `index.html`; a missing file with an extension is a 404.

use std::path::{Component, Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/ui_bundle.rs"));

const STUB: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../web/index.html")),
    ("app.js", include_bytes!("../web/app.js")),
    ("style.css", include_bytes!("../web/style.css")),
];

/// Variable that switches the daemon to serving the interface from a directory.
pub const DIR_VAR: &str = "VW_MCP_BROKER_UI_DIR";

/// A file ready to be sent.
#[derive(Debug, PartialEq, Eq)]
pub struct Asset {
    /// `Content-Type`.
    pub content_type: &'static str,
    /// Body.
    pub body: Vec<u8>,
}

/// Is the real interface built into this binary?
#[must_use]
pub fn has_bundle() -> bool {
    !BUNDLE.is_empty()
}

/// `Content-Type` by file extension.
#[must_use]
pub fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
        Some(e) => match e.as_str() {
            "html" => "text/html; charset=utf-8",
            "js" | "mjs" => "text/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "json" | "webmanifest" => "application/json; charset=utf-8",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "ico" => "image/x-icon",
            "woff2" => "font/woff2",
            "txt" => "text/plain; charset=utf-8",
            _ => "application/octet-stream",
        },
        None => "application/octet-stream",
    }
}

/// Turns a request path into a safe relative name (`""` for the root), or `None` for anything suspicious.
fn clean(path: &str) -> Option<String> {
    let rel = path.trim_start_matches('/');
    if rel.contains('\\') || rel.contains('\0') || rel.contains('%') {
        return None;
    }
    let mut parts = Vec::new();
    for c in Path::new(rel).components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

fn is_page_route(name: &str) -> bool {
    !name.rsplit('/').next().unwrap_or("").contains('.')
}

fn pick(
    name: &str,
    lookup: &dyn Fn(&str) -> Option<Vec<u8>>,
    spa: bool,
) -> Option<(&'static str, Vec<u8>)> {
    let name = if name.is_empty() { "index.html" } else { name };
    if let Some(b) = lookup(name) {
        return Some((content_type(name), b));
    }
    if spa && is_page_route(name) {
        return lookup("index.html").map(|b| (content_type("index.html"), b));
    }
    None
}

/// Finds `path` in a directory (development mode). Page routes fall back to `index.html`.
#[must_use]
pub fn from_dir(dir: &Path, path: &str) -> Option<Asset> {
    let name = clean(path)?;
    let lookup = |n: &str| {
        let f: PathBuf = dir.join(n);
        // the joined path stays inside `dir`: `clean` removed `..` and absolute parts
        std::fs::read(f).ok()
    };
    pick(&name, &lookup, true).map(|(content_type, body)| Asset { content_type, body })
}

/// Finds `path` in the embedded bundle, or in the stub page when there is no bundle.
#[must_use]
pub fn embedded(path: &str) -> Option<Asset> {
    let name = clean(path)?;
    let (table, spa) = if has_bundle() {
        (BUNDLE, true)
    } else {
        (STUB, name.is_empty() || name == "index.html")
    };
    let lookup = |n: &str| table.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_vec());
    pick(&name, &lookup, spa).map(|(content_type, body)| Asset { content_type, body })
}

/// The file for `path` from the first source that has one.
#[must_use]
pub fn serve(path: &str) -> Option<Asset> {
    #[cfg(any(test, feature = "dev-env"))]
    if let Some(dir) = std::env::var_os(DIR_VAR).filter(|d| !d.is_empty()) {
        return from_dir(Path::new(&dir), path);
    }
    embedded(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sb-assets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("assets")).unwrap();
        d
    }

    #[test]
    fn clean_rejects_traversal_and_odd_paths() {
        assert_eq!(clean("/").as_deref(), Some(""));
        assert_eq!(clean("/assets/a.js").as_deref(), Some("assets/a.js"));
        for bad in ["/../x", "/assets/../../x", "/a\\b", "/%2e%2e/x"] {
            assert_eq!(clean(bad), None, "{bad}");
        }
    }

    #[test]
    fn dir_serves_files_routes_and_404() {
        let d = tmp("dir");
        std::fs::write(d.join("index.html"), b"<div id=\"root\"></div>").unwrap();
        std::fs::write(d.join("assets/a.js"), b"let a=1").unwrap();
        std::fs::write(d.join("secret.txt"), b"outside").unwrap();
        let root = from_dir(&d, "/").unwrap();
        assert_eq!(root.content_type, "text/html; charset=utf-8");
        let js = from_dir(&d, "/assets/a.js").unwrap();
        assert_eq!(js.content_type, "text/javascript; charset=utf-8");
        assert_eq!(js.body, b"let a=1");
        // a client route gets the page
        assert_eq!(from_dir(&d, "/settings").unwrap(), root);
        assert_eq!(from_dir(&d, "/log").unwrap(), root);
        // a missing file with an extension does not
        assert!(from_dir(&d, "/assets/missing.js").is_none());
        // nothing outside the directory
        let inner = d.join("assets");
        assert!(from_dir(&inner, "/../secret.txt").is_none());
        assert!(from_dir(&inner, "/%2e%2e/secret.txt").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_dir_has_no_index() {
        let d = tmp("empty");
        assert!(from_dir(&d, "/").is_none());
        assert!(from_dir(&d, "/log").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn embedded_always_has_a_page() {
        let root = embedded("/").expect("a page");
        assert_eq!(root.content_type, "text/html; charset=utf-8");
        assert_eq!(embedded("/index.html").unwrap(), root);
        assert!(embedded("/no/such/file.js").is_none());
        assert!(embedded("/../Cargo.toml").is_none());
        if has_bundle() {
            assert_eq!(embedded("/settings").unwrap(), root);
        } else {
            assert!(embedded("/app.js").is_some(), "the stub script");
            assert!(embedded("/settings").is_none(), "the stub has no routes");
        }
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type("a.svg"), "image/svg+xml");
        assert_eq!(content_type("a.WOFF2"), "font/woff2");
        assert_eq!(content_type("noext"), "application/octet-stream");
    }
}
