//! Ready-made implementations of the engine contracts: in-memory ones for tests, a JSON-file secret source for
//! debugging, a JSONL audit file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use crate::lookup::{self, Candidate, ItemMeta, LookupDetail, Resolution};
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

// ---------- items in a table (the fake and the file source) ----------

/// An item of a table source: the values of its fields and its metadata.
#[derive(Clone, Debug, Default)]
pub(crate) struct Row {
    pub name: String,
    pub id: String,
    pub kind: String,
    pub folder: Option<String>,
    /// Field name and value, in the order they were given.
    pub fields: Vec<(String, String)>,
    pub uris: Vec<String>,
}

impl Row {
    fn meta(&self) -> ItemMeta {
        ItemMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: if self.kind.is_empty() {
                "login".into()
            } else {
                self.kind.clone()
            },
            folder: self.folder.clone(),
            org: None,
            fields: self
                .fields
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, _)| k.clone())
                .collect(),
            uris: self.uris.clone(),
        }
    }
}

/// The error for a reference that did not resolve to one item.
fn item_error(metas: &[ItemMeta], res: Resolution) -> SecretError {
    match res {
        Resolution::NotFound(d) => SecretError::with_detail(ErrorKind::ItemNotFound, d),
        Resolution::Ambiguous(ix) => SecretError::with_detail(
            ErrorKind::ItemAmbiguous,
            lookup::ambiguous_detail(metas, &ix),
        ),
        Resolution::Found(..) => SecretError::new(ErrorKind::Unavailable),
    }
}

/// The row a reference names.
pub(crate) fn find_row(rows: &[Row], reference: &str) -> Result<usize, SecretError> {
    let metas: Vec<ItemMeta> = rows.iter().map(Row::meta).collect();
    match lookup::resolve(&metas, reference) {
        Resolution::Found(i, _) => Ok(i),
        other => Err(item_error(&metas, other)),
    }
}

/// The value of a field of a row, or the reason there is none.
pub(crate) fn row_secret(row: &Row, field: &str) -> Result<Secret, SecretError> {
    let want = field.trim();
    let want = want.strip_prefix("field:").unwrap_or(want);
    let found = row.fields.iter().find(|(k, _)| k == want);
    let meta = row.meta();
    let detail = || LookupDetail {
        item: Some(Candidate::from(&meta)),
        fields: meta.fields.clone(),
        ..LookupDetail::default()
    };
    match found {
        None => Err(SecretError::with_detail(ErrorKind::FieldNotFound, detail())),
        Some((_, v)) if v.is_empty() => {
            Err(SecretError::with_detail(ErrorKind::FieldEmpty, detail()))
        }
        Some((_, v)) => Ok(Secret {
            value: SecretBytes::new(v.clone().into_bytes()),
            uris: row.uris.clone(),
        }),
    }
}

/// `find_items` over rows.
pub(crate) fn find_in_rows(rows: &[Row], query: &str, limit: usize) -> (Vec<ItemMeta>, usize) {
    let metas: Vec<ItemMeta> = rows.iter().map(Row::meta).collect();
    let (ix, total) = lookup::search(&metas, query, limit);
    (ix.into_iter().map(|i| metas[i].clone()).collect(), total)
}

// ---------- test doubles ----------

/// Values in memory: record to field to value.
#[derive(Default)]
pub struct FakeResolver {
    rows: Mutex<Vec<Row>>,
    ids: AtomicUsize,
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

    /// Defines a record. Its id is `00000000-0000-4000-8000-` and the number of the record (1, 2, ...).
    #[must_use]
    pub fn with_item(self, item: &str, fields: &[(&str, &str)]) -> Self {
        self.add_item(item, fields);
        self
    }

    /// Defines a record on a resolver that is already in use.
    pub fn add_item(&self, item: &str, fields: &[(&str, &str)]) {
        let mut rows = lock(&self.rows);
        let n = self.ids.fetch_add(1, Ordering::SeqCst) + 1;
        // the fields keep the order they were given in; a name given twice keeps its last value
        let mut fs: Vec<(String, String)> = Vec::new();
        for (k, v) in fields {
            match fs.iter_mut().find(|(n, _)| n == k) {
                Some(f) => f.1 = (*v).to_string(),
                None => fs.push(((*k).to_string(), (*v).to_string())),
            }
        }
        rows.retain(|r| r.name != item);
        rows.push(Row {
            name: item.to_string(),
            id: format!("00000000-0000-4000-8000-{n:012}"),
            kind: "login".into(),
            folder: None,
            fields: fs,
            uris: Vec::new(),
        });
    }

    /// Sets the id of a record.
    #[must_use]
    pub fn with_id(self, item: &str, id: &str) -> Self {
        self.set_id(item, id);
        self
    }

    /// Sets the id of a record on a resolver that is already in use.
    pub fn set_id(&self, item: &str, id: &str) {
        if let Some(r) = lock(&self.rows).iter_mut().find(|r| r.name == item) {
            r.id = id.to_string();
        }
    }

    /// Puts a record into a folder.
    #[must_use]
    pub fn with_folder(self, item: &str, folder: &str) -> Self {
        if let Some(r) = lock(&self.rows).iter_mut().find(|r| r.name == item) {
            r.folder = Some(folder.to_string());
        }
        self
    }

    /// The id of a record (empty for an unknown one).
    #[must_use]
    pub fn id_of(&self, item: &str) -> String {
        lock(&self.rows)
            .iter()
            .find(|r| r.name == item)
            .map(|r| r.id.clone())
            .unwrap_or_default()
    }

    /// Sets the URIs of a record.
    #[must_use]
    pub fn with_uris(self, item: &str, uris: &[&str]) -> Self {
        self.set_uris(item, uris);
        self
    }

    /// Replaces the URIs of a record on a resolver that is already in use.
    pub fn set_uris(&self, item: &str, uris: &[&str]) {
        if let Some(r) = lock(&self.rows).iter_mut().find(|r| r.name == item) {
            r.uris = uris.iter().map(|s| (*s).to_string()).collect();
        }
    }

    /// Drops all URIs.
    pub fn clear_uris(&self) {
        for r in lock(&self.rows).iter_mut() {
            r.uris.clear();
        }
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
            return Err(SecretError::new(k));
        }
        if lock(&self.ambiguous).contains(&r.item) {
            return Err(SecretError::new(ErrorKind::ItemAmbiguous));
        }
        let rows = lock(&self.rows).clone();
        let i = find_row(&rows, &r.item)?;
        row_secret(&rows[i], &r.field)
    }

    async fn destination_uris(
        &self,
        item: &str,
        _ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        self.dest_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(k) = *lock(&self.err) {
            return Err(SecretError::new(k));
        }
        if lock(&self.ambiguous).contains(item) {
            return Err(SecretError::new(ErrorKind::ItemAmbiguous));
        }
        let rows = lock(&self.rows).clone();
        let i = find_row(&rows, item)?;
        Ok(rows[i].uris.clone())
    }

    async fn find_items(
        &self,
        query: &str,
        limit: usize,
        _ctx: &CallContext,
    ) -> Result<(Vec<ItemMeta>, usize), SecretError> {
        if let Some(k) = *lock(&self.err) {
            return Err(SecretError::new(k));
        }
        let rows = lock(&self.rows).clone();
        Ok(find_in_rows(&rows, query, limit))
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

/// Reads `{"record": {"field": "value", "_uris": [...] | "_hosts": [...], "_id": "...", "_folder": "..."}}` from a
/// file on every request. For debugging only: the agent could read that file itself.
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

    async fn rows(&self) -> Result<Vec<Row>, SecretError> {
        let raw = tokio::fs::read(&self.path)
            .await
            .map_err(|_| SecretError::new(ErrorKind::Unavailable))?;
        let table: BTreeMap<String, serde_json::Map<String, serde_json::Value>> =
            serde_json::from_slice(&raw).map_err(|_| SecretError::new(ErrorKind::BadResponse))?;
        let mut rows = Vec::new();
        for (i, (name, rec)) in table.into_iter().enumerate() {
            let mut uris = Vec::new();
            for key in ["_uris", "_hosts"] {
                if let Some(arr) = rec.get(key).and_then(serde_json::Value::as_array) {
                    uris.extend(arr.iter().filter_map(|x| x.as_str().map(str::to_string)));
                }
            }
            let text = |k: &str| {
                rec.get(k)
                    .and_then(serde_json::Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let fields = rec
                .iter()
                .filter(|(k, _)| !k.starts_with('_'))
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect();
            rows.push(Row {
                id: text("_id").unwrap_or_else(|| format!("00000000-0000-4000-8000-{:012}", i + 1)),
                kind: "login".into(),
                folder: text("_folder"),
                name,
                fields,
                uris,
            });
        }
        Ok(rows)
    }
}

#[async_trait]
impl Resolver for FileResolver {
    async fn resolve(&self, r: &Ref) -> Result<Secret, SecretError> {
        let rows = self.rows().await?;
        let i = find_row(&rows, &r.item)?;
        row_secret(&rows[i], &r.field)
    }

    async fn destination_uris(
        &self,
        item: &str,
        _ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        let rows = self.rows().await?;
        let i = find_row(&rows, item)?;
        Ok(rows[i].uris.clone())
    }

    async fn find_items(
        &self,
        query: &str,
        limit: usize,
        _ctx: &CallContext,
    ) -> Result<(Vec<ItemMeta>, usize), SecretError> {
        let rows = self.rows().await?;
        Ok(find_in_rows(&rows, query, limit))
    }
}
