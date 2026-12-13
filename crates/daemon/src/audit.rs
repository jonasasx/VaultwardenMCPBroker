//! The audit journal: `audit/YYYY-MM-DD.jsonl`, one JSON object per line, kept for 90 days. Events of the engine
//! (the same fields) and events of the daemon itself (`tool` = `approval` or `vault`). No values, no bodies.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value, json};

use crate::clock::{Clock, date_string, parse_date, parse_rfc3339, rfc3339};
use crate::fsutil;

/// How long journal files are kept.
pub const RETENTION_DAYS: u64 = 90;
/// Longest accepted line (bytes); longer events are cut to a stub.
pub const MAX_LINE: usize = 16 * 1024;

/// The journal directory.
pub struct AuditLog {
    dir: PathBuf,
    clock: Arc<dyn Clock>,
    mu: Mutex<()>,
}

impl AuditLog {
    /// A journal in `dir` (created on the first event).
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>, clock: Arc<dyn Clock>) -> Self {
        AuditLog {
            dir: dir.into(),
            clock,
            mu: Mutex::new(()),
        }
    }

    /// Appends an event (a JSON object). `t` is set when missing.
    pub fn append(&self, mut v: Value) {
        let Some(obj) = v.as_object_mut() else { return };
        obj.entry("t")
            .or_insert_with(|| json!(rfc3339(self.clock.now())));
        let t = obj.get("t").cloned().unwrap_or(Value::Null);
        let tool = obj.get("tool").cloned().unwrap_or(Value::Null);
        let mut line = serde_json::to_vec(&v).unwrap_or_default();
        if line.len() > MAX_LINE {
            line = serde_json::to_vec(&json!({
                "t": t,
                "tool": tool,
                "note": "event too large, cut",
            }))
            .unwrap_or_default();
        }
        line.push(b'\n');
        let _g = self.mu.lock().unwrap_or_else(PoisonError::into_inner);
        if fsutil::ensure_private_dir(&self.dir).is_err() {
            return;
        }
        let path = self
            .dir
            .join(format!("{}.jsonl", date_string(self.clock.now())));
        let new = !path.exists();
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
        {
            if new {
                let _ = crate::sys::restrict_to_owner(&path, false);
            }
            let _ = f.write_all(&line);
        }
    }

    /// An event of the daemon.
    pub fn daemon_event(&self, tool: &str, fields: &[(&str, Value)]) {
        let mut m = Map::new();
        m.insert("tool".into(), json!(tool));
        for (k, v) in fields {
            m.insert((*k).into(), v.clone());
        }
        self.append(Value::Object(m));
    }

    /// Deletes journal files older than [`RETENTION_DAYS`]; returns how many.
    pub fn prune(&self) -> usize {
        let cutoff = self.clock.now() - Duration::from_secs(RETENTION_DAYS * 86_400);
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut n = 0;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(day) = name.strip_suffix(".jsonl").and_then(parse_date) else {
                continue;
            };
            if day < cutoff && std::fs::remove_file(e.path()).is_ok() {
                n += 1;
            }
        }
        n
    }

    /// Events newer than `since` (exclusive), newest first, at most `limit`.
    #[must_use]
    pub fn read(&self, since: Option<SystemTime>, limit: usize) -> Vec<Value> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut files: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.strip_suffix(".jsonl")
                    .filter(|d| parse_date(d).is_some())
                    .map(|d| (d.to_string(), e.path()))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out = Vec::new();
        'outer: for (day, path) in files {
            // a file of a day entirely before `since` holds nothing newer
            if let (Some(s), Some(d)) = (since, parse_date(&day))
                && d + Duration::from_secs(86_400) <= s
            {
                break;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            for line in text.lines().rev() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                if let Some(s) = since {
                    let t = v.get("t").and_then(Value::as_str).and_then(parse_rfc3339);
                    if t.is_none_or(|t| t <= s) {
                        continue;
                    }
                }
                out.push(v);
                if out.len() >= limit {
                    break 'outer;
                }
            }
        }
        out
    }
}

impl engine::Auditor for AuditLog {
    fn audit(&self, ev: engine::Event) {
        if let Ok(v) = serde_json::to_value(&ev) {
            self.append(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    #[test]
    fn append_read_prune() {
        let dir = engine::testkit::tmp_dir();
        let clock = Arc::new(ManualClock::new());
        let log = AuditLog::new(dir.join("audit"), clock.clone());
        log.append(json!({"tool":"a","t":"2020-01-01T00:00:00Z"}));
        log.daemon_event("vault", &[("note", json!("unlock"))]);
        clock.advance(Duration::from_secs(2 * 86_400));
        log.daemon_event("vault", &[("note", json!("lock"))]);
        let all = log.read(None, 100);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0]["note"], "lock");
        assert_eq!(log.read(None, 1).len(), 1);
        let since = parse_rfc3339(all[1]["t"].as_str().unwrap()).unwrap();
        assert_eq!(log.read(Some(since), 100).len(), 1);
        assert_eq!(std::fs::read_dir(dir.join("audit")).unwrap().count(), 2);
        clock.advance(Duration::from_secs(89 * 86_400));
        assert_eq!(log.prune(), 1); // the first day is now 91 days old, the second 89
        assert_eq!(std::fs::read_dir(dir.join("audit")).unwrap().count(), 1);
    }
}
