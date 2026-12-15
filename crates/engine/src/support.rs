//! Ready-made implementations of the engine contracts: in-memory ones for tests, a JSON-file secret source for
//! debugging, a JSONL audit file.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use crate::types::{
    ApprovalRequest, ApproveError, Approver, Auditor, CallContext, Decision, DecisionStore,
    ErrorKind, Event, Ref, Resolver, Secret, SecretBytes, SecretError,
};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------- audit ----------

/// Appends events to a JSONL file.
#[derive(Debug)]
pub struct FileAuditor {
    path: PathBuf,
    mu: Mutex<()>,
}

impl FileAuditor {
    /// Audit into `path` (created on first event).
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        FileAuditor {
            path: path.into(),
            mu: Mutex::new(()),
        }
    }

    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Auditor for FileAuditor {
    fn audit(&self, ev: Event) {
        let Ok(mut line) = serde_json::to_vec(&ev) else {
            return;
        };
        line.push(b'\n');
        let _g = lock(&self.mu);
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut oo = std::fs::OpenOptions::new();
        oo.append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            oo.mode(0o600);
        }
        if let Ok(mut f) = oo.open(&self.path) {
            let _ = f.write_all(&line);
        }
    }
}

/// Keeps events in memory.
#[derive(Debug, Default)]
pub struct MemAuditor {
    events: Mutex<Vec<Event>>,
}

impl MemAuditor {
    /// An empty journal.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A copy of the events so far.
    #[must_use]
    pub fn events(&self) -> Vec<Event> {
        lock(&self.events).clone()
    }
}

impl Auditor for MemAuditor {
    fn audit(&self, ev: Event) {
        lock(&self.events).push(ev);
    }
}

// ---------- decisions ----------

/// "Always" decisions in memory.
#[derive(Debug, Default)]
pub struct MemDecisions {
    m: Mutex<HashMap<(String, String, String), Decision>>,
}

impl MemDecisions {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl DecisionStore for MemDecisions {
    fn get(&self, client: &str, item: &str, scope: &str) -> Option<Decision> {
        lock(&self.m)
            .get(&(client.into(), item.into(), scope.into()))
            .copied()
    }

    fn put(&self, client: &str, item: &str, scope: &str, d: Decision) {
        lock(&self.m).insert((client.into(), item.into(), scope.into()), d);
    }
}

// ---------- test doubles ----------

/// Values in memory: record to field to value.
#[derive(Default)]
pub struct FakeResolver {
    items: Mutex<HashMap<String, HashMap<String, String>>>,
    uris: Mutex<HashMap<String, Vec<String>>>,
    ambiguous: Mutex<HashSet<String>>,
    err: Mutex<Option<ErrorKind>>,
    calls: AtomicUsize,
    dest_calls: AtomicUsize,
}

impl FakeResolver {
    /// An empty resolver.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Defines a record.
    #[must_use]
    pub fn with_item(self, item: &str, fields: &[(&str, &str)]) -> Self {
        lock(&self.items).insert(
            item.to_string(),
            fields
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        );
        self
    }

    /// Sets the URIs of a record.
    #[must_use]
    pub fn with_uris(self, item: &str, uris: &[&str]) -> Self {
        lock(&self.uris).insert(
            item.to_string(),
            uris.iter().map(|s| (*s).to_string()).collect(),
        );
        self
    }

    /// Replaces the URIs of a record on a resolver that is already in use.
    pub fn set_uris(&self, item: &str, uris: &[&str]) {
        lock(&self.uris).insert(
            item.to_string(),
            uris.iter().map(|s| (*s).to_string()).collect(),
        );
    }

    /// Drops all URIs.
    pub fn clear_uris(&self) {
        lock(&self.uris).clear();
    }

    /// Marks a record as ambiguous.
    pub fn set_ambiguous(&self, item: &str) {
        lock(&self.ambiguous).insert(item.to_string());
    }

    /// Every resolve fails with this kind (`None` to stop).
    pub fn set_error(&self, kind: Option<ErrorKind>) {
        *lock(&self.err) = kind;
    }

    /// Number of resolve calls so far.
    #[must_use]
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// Number of requests for the URIs of a record (`destination_item`) so far; they never read a value.
    #[must_use]
    pub fn destination_calls(&self) -> usize {
        self.dest_calls.load(Ordering::SeqCst)
    }
}

impl std::fmt::Debug for FakeResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FakeResolver([REDACTED])")
    }
}

#[async_trait]
impl Resolver for FakeResolver {
    async fn resolve(&self, r: &Ref) -> Result<Secret, SecretError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(k) = *lock(&self.err) {
            return Err(SecretError(k));
        }
        if lock(&self.ambiguous).contains(&r.item) {
            return Err(SecretError(ErrorKind::Ambiguous));
        }
        let v = lock(&self.items)
            .get(&r.item)
            .and_then(|m| m.get(&r.field))
            .cloned();
        match v {
            Some(v) if !v.is_empty() => Ok(Secret {
                value: SecretBytes::new(v.into_bytes()),
                uris: lock(&self.uris).get(&r.item).cloned().unwrap_or_default(),
            }),
            _ => Err(SecretError(ErrorKind::NotFound)),
        }
    }

    async fn destination_uris(
        &self,
        item: &str,
        _ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        self.dest_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(k) = *lock(&self.err) {
            return Err(SecretError(k));
        }
        if lock(&self.ambiguous).contains(item) {
            return Err(SecretError(ErrorKind::Ambiguous));
        }
        if !lock(&self.items).contains_key(item) {
            return Err(SecretError(ErrorKind::NotFound));
        }
        Ok(lock(&self.uris).get(item).cloned().unwrap_or_default())
    }
}

/// Answers with a fixed decision and remembers the requests.
#[derive(Debug)]
pub struct FakeApprover {
    decision: Mutex<Decision>,
    fail: AtomicBool,
    no_answer: AtomicBool,
    block: AtomicBool,
    requests: Mutex<Vec<ApprovalRequest>>,
}

impl FakeApprover {
    /// Starts with `decision`.
    #[must_use]
    pub fn new(decision: Decision) -> Self {
        FakeApprover {
            decision: Mutex::new(decision),
            fail: AtomicBool::new(false),
            no_answer: AtomicBool::new(false),
            block: AtomicBool::new(false),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// Changes the answer.
    pub fn set_decision(&self, d: Decision) {
        *lock(&self.decision) = d;
    }

    /// Makes `approve` return an error.
    pub fn set_fail(&self, v: bool) {
        self.fail.store(v, Ordering::SeqCst);
    }

    /// Makes the error of `approve` say that the user did not answer in time.
    pub fn set_no_answer(&self, v: bool) {
        self.no_answer.store(v, Ordering::SeqCst);
    }

    /// Makes `approve` wait forever (the engine's timeout ends it).
    pub fn set_block(&self, v: bool) {
        self.block.store(v, Ordering::SeqCst);
    }

    /// Number of questions asked.
    #[must_use]
    pub fn count(&self) -> usize {
        lock(&self.requests).len()
    }

    /// The questions asked.
    #[must_use]
    pub fn requests(&self) -> Vec<ApprovalRequest> {
        lock(&self.requests).clone()
    }

    /// Forgets the questions.
    pub fn clear(&self) {
        lock(&self.requests).clear();
    }
}

#[async_trait]
impl Approver for FakeApprover {
    async fn approve(&self, req: &ApprovalRequest) -> Result<Decision, ApproveError> {
        lock(&self.requests).push(req.clone());
        if self.block.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        if self.fail.load(Ordering::SeqCst) {
            return Err(ApproveError {
                no_answer: self.no_answer.load(Ordering::SeqCst),
            });
        }
        Ok(*lock(&self.decision))
    }
}

/// Always gives one decision (debugging without an approval window).
#[derive(Clone, Copy, Debug)]
pub struct StaticApprover(pub Decision);

#[async_trait]
impl Approver for StaticApprover {
    async fn approve(&self, _req: &ApprovalRequest) -> Result<Decision, ApproveError> {
        Ok(self.0)
    }
}

// ---------- secrets.json ----------

/// Reads `{"record": {"field": "value", "_uris": [...] | "_hosts": [...]}}` from a file on every request. For
/// debugging only: the agent could read that file itself.
#[derive(Clone, Debug)]
pub struct FileResolver {
    /// The JSON file.
    pub path: PathBuf,
}

impl FileResolver {
    /// A resolver over `path`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        FileResolver { path: path.into() }
    }
}

#[async_trait]
impl Resolver for FileResolver {
    async fn resolve(&self, r: &Ref) -> Result<Secret, SecretError> {
        let raw = tokio::fs::read(&self.path)
            .await
            .map_err(|_| SecretError(ErrorKind::Unavailable))?;
        let table: HashMap<String, HashMap<String, serde_json::Value>> =
            serde_json::from_slice(&raw).map_err(|_| SecretError(ErrorKind::BadResponse))?;
        let rec = table.get(&r.item).ok_or(SecretError(ErrorKind::NotFound))?;
        let v = rec
            .get(&r.field)
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or(SecretError(ErrorKind::NotFound))?;
        let mut uris = Vec::new();
        for key in ["_uris", "_hosts"] {
            if let Some(arr) = rec.get(key).and_then(serde_json::Value::as_array) {
                uris.extend(arr.iter().filter_map(|x| x.as_str().map(str::to_string)));
            }
        }
        Ok(Secret {
            value: SecretBytes::from_slice(v.as_bytes()),
            uris,
        })
    }

    async fn destination_uris(
        &self,
        item: &str,
        _ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        let raw = tokio::fs::read(&self.path)
            .await
            .map_err(|_| SecretError(ErrorKind::Unavailable))?;
        let table: HashMap<String, HashMap<String, serde_json::Value>> =
            serde_json::from_slice(&raw).map_err(|_| SecretError(ErrorKind::BadResponse))?;
        let rec = table.get(item).ok_or(SecretError(ErrorKind::NotFound))?;
        let mut uris = Vec::new();
        for key in ["_uris", "_hosts"] {
            if let Some(arr) = rec.get(key).and_then(serde_json::Value::as_array) {
                uris.extend(arr.iter().filter_map(|x| x.as_str().map(str::to_string)));
            }
        }
        Ok(uris)
    }
}
