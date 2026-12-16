//! Shared harness of the daemon tests: a fake Vaultwarden, a daemon in this process on a temporary data
//! directory with an injected clock, a browser that only records, and a client of the window API.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use daemon::app::App;
use daemon::clock::ManualClock;
use daemon::vault::RestoreTiming;
use daemon::verify::{Mode, Outcome, Scripted};
use daemon::window::{Notifier, Opener};
use daemon::{ClientConfig, Daemon, DaemonClient, DaemonConfig, Paths};
use engine::testkit::{TmpDir, tmp_dir};
use serde_json::{Value, json};
use vwclient::testkit::{Account, Fake, fake_with_data};

pub const PASSWORD: &str = "fake-master-pw";

/// Records the URLs the daemon would open in the browser.
#[derive(Default)]
pub struct RecOpener(pub Mutex<Vec<String>>);

impl Opener for RecOpener {
    fn open(&self, url: &str) {
        self.0.lock().unwrap().push(url.to_string());
    }
}

impl RecOpener {
    pub fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    pub fn urls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

/// Records the notifications the daemon would show; the click of each can be replayed.
#[derive(Default)]
pub struct RecNotifier {
    pub shown: Mutex<Vec<(String, String)>>,
    clicks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Notifier for RecNotifier {
    fn notify(&self, title: &str, text: &str, on_click: Box<dyn FnOnce() + Send>) {
        self.shown
            .lock()
            .unwrap()
            .push((title.to_string(), text.to_string()));
        self.clicks.lock().unwrap().push(on_click);
    }
}

impl RecNotifier {
    pub fn count(&self) -> usize {
        self.shown.lock().unwrap().len()
    }
    pub fn texts(&self) -> Vec<String> {
        self.shown
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.1.clone())
            .collect()
    }
    /// The user clicks the n-th notification.
    pub fn click(&self, n: usize) {
        let f = self.clicks.lock().unwrap().remove(n);
        f();
    }
}

#[derive(Clone)]
pub struct Opts {
    pub approval_timeout: Duration,
    pub allowed_image: Option<PathBuf>,
    pub policy_json: Option<String>,
    /// Serve the window also to a caller that has an agent among its parents (these tests run under an agent
    /// themselves). Tests of the refusal switch it off and give the chain of the caller.
    pub skip_agent_check: bool,
    /// Whether the session of the daemon is the one of the user at the console (the daemon opens a browser and
    /// shows notifications only then). `None`: yes, as for a screen.
    pub console: Option<bool>,
    /// The strict mode (`user_verification = ask`, pinned in the policy): the checks of the terminal and the window
    /// and the questions of the operating system. The default of the product is off, but most of these tests were
    /// written for the strict mode and keep it; the tests of the default mode say `Opts::trusted()`.
    pub strict: bool,
}

impl Opts {
    /// The default mode of the product: nothing is asked, nobody is refused for who they are.
    pub fn trusted() -> Opts {
        Opts {
            strict: false,
            ..Opts::default()
        }
    }
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            approval_timeout: Duration::from_secs(30),
            allowed_image: None,
            policy_json: None,
            skip_agent_check: true,
            console: None,
            strict: true,
        }
    }
}

pub struct Env {
    pub dir: TmpDir,
    pub fake: Fake,
    pub acct: Arc<Account>,
    pub clock: Arc<ManualClock>,
    pub opener: Arc<RecOpener>,
    pub notifier: Arc<RecNotifier>,
    /// What the person answers to the question of the operating system: yes, by default. Tests change the mode
    /// and the outcome as the case needs.
    pub verifier: Arc<Scripted>,
    pub opts: Opts,
    pub daemon: Option<Daemon>,
    /// How the stored key is restored at the next start. The default: one attempt (no quick retries) and the
    /// start waits for it, as before the quick retries existed; the tests of the retries set their own.
    pub restore_timing: RestoreTiming,
}

fn test_endpoint(dir: &std::path::Path) -> String {
    if cfg!(windows) {
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!(r"\\.\pipe\sb-test-{id}")
    } else {
        dir.join("t.sock").to_string_lossy().into_owned()
    }
}

impl Env {
    pub async fn new(opts: Opts) -> Env {
        let (fake, acct) = fake_with_data().await;
        let dir = tmp_dir();
        // the fake vault derives keys with 5000 passes: the administrator's policy allows that here
        let policy = match &opts.policy_json {
            Some(p) => match serde_json::from_str::<Value>(p) {
                Ok(mut v) => {
                    if v.get("allow_weak_kdf").is_none() {
                        v["allow_weak_kdf"] = json!(true);
                    }
                    if opts.strict && v.get("user_verification").is_none() {
                        v["user_verification"] = json!("ask");
                    }
                    v.to_string()
                }
                // a damaged file is a case of its own
                Err(_) => p.clone(),
            },
            None if opts.strict => {
                json!({"allow_weak_kdf": true, "user_verification": "ask"}).to_string()
            }
            None => json!({"allow_weak_kdf": true}).to_string(),
        };
        std::fs::write(dir.join("policy.json"), policy).unwrap();
        let mut e = Env {
            dir,
            fake,
            acct,
            clock: Arc::new(ManualClock::new()),
            opener: Arc::new(RecOpener::default()),
            notifier: Arc::new(RecNotifier::default()),
            verifier: Arc::new(Scripted::new(Some(Mode::System), Outcome::Granted)),
            opts,
            daemon: None,
            restore_timing: RestoreTiming {
                backoff: Vec::new(),
                start_wait: Duration::from_secs(10),
                ..RestoreTiming::default()
            },
        };
        e.start().await;
        e
    }

    pub fn clock_now(&self) -> std::time::SystemTime {
        use daemon::clock::Clock;
        self.clock.now()
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir.join("data")
    }

    pub fn endpoint(&self) -> String {
        test_endpoint(self.dir.path())
    }

    pub fn config(&self) -> DaemonConfig {
        let mut c = DaemonConfig::new(Paths::new(self.data_dir()));
        c.policy_path = self.dir.join("policy.json");
        c.endpoint = Some(self.endpoint());
        c.allowed_image = self.opts.allowed_image.clone();
        c.skip_agent_check = self.opts.skip_agent_check;
        c.console = Some(self.opts.console.unwrap_or(true));
        c.opener = self.opener.clone();
        c.notifier = self.notifier.clone();
        c.verifier = self.verifier.clone();
        c.clock = self.clock.clone();
        c.http_port = 0;
        c.approval_timeout = self.opts.approval_timeout;
        // a machine without a screen waits this long for somebody to watch the queue
        c.screen = Some(true);
        c.headless_grace = Duration::from_millis(300);
        c.tick_every = None;
        c.restore_timing = self.restore_timing.clone();
        c
    }

    /// A second daemon (own data directory, endpoint and clock) that talks to the same fake Vaultwarden: the
    /// other machine of a transfer. Its policy is `policy_json` (default: the weak KDF of the fake is allowed).
    pub async fn node(&self, policy_json: Option<&str>) -> Node {
        self.node_with(policy_json, true).await
    }

    /// Like [`Env::node`]; `skip_agent_check: false` makes the second daemon refuse callers that have an agent
    /// among their parents (the chain is then given with `set_chain_override`).
    pub async fn node_with(&self, policy_json: Option<&str>, skip_agent_check: bool) -> Node {
        let dir = tmp_dir();
        let policy = match policy_json {
            Some(p) => {
                let mut v: Value = serde_json::from_str(p).unwrap();
                if v.get("allow_weak_kdf").is_none() {
                    v["allow_weak_kdf"] = json!(true);
                }
                if self.opts.strict && v.get("user_verification").is_none() {
                    v["user_verification"] = json!("ask");
                }
                v.to_string()
            }
            None if self.opts.strict => {
                json!({"allow_weak_kdf": true, "user_verification": "ask"}).to_string()
            }
            None => json!({"allow_weak_kdf": true}).to_string(),
        };
        std::fs::write(dir.join("policy.json"), policy).unwrap();
        let clock = Arc::new(ManualClock::new());
        let opener = Arc::new(RecOpener::default());
        let verifier = Arc::new(Scripted::new(Some(Mode::System), Outcome::Granted));
        let endpoint = test_endpoint(dir.path());
        let mut c = DaemonConfig::new(Paths::new(dir.join("data")));
        c.policy_path = dir.join("policy.json");
        c.endpoint = Some(endpoint.clone());
        c.allowed_image = None;
        c.skip_agent_check = skip_agent_check;
        c.opener = opener.clone();
        c.notifier = Arc::new(RecNotifier::default());
        c.verifier = verifier.clone();
        c.clock = clock.clone();
        c.http_port = 0;
        c.approval_timeout = Duration::from_secs(30);
        c.screen = Some(true);
        c.headless_grace = Duration::from_millis(300);
        c.tick_every = None;
        let daemon = Daemon::start(c).await.expect("second daemon starts");
        Node {
            dir,
            daemon: Some(daemon),
            clock,
            opener,
            verifier,
            endpoint,
        }
    }

    pub async fn start(&mut self) {
        assert!(self.daemon.is_none());
        self.daemon = Some(Daemon::start(self.config()).await.expect("daemon starts"));
    }

    pub async fn stop(&mut self) {
        if let Some(d) = self.daemon.take() {
            d.stop().await;
        }
    }

    pub async fn crash(&mut self) {
        if let Some(d) = self.daemon.take() {
            d.crash().await;
        }
    }

    pub async fn restart(&mut self) {
        self.stop().await;
        self.start().await;
    }

    pub fn app(&self) -> &Arc<App> {
        &self.daemon.as_ref().expect("running").app
    }

    pub fn port(&self) -> u16 {
        self.daemon.as_ref().expect("running").http_port
    }

    /// A client of the IPC (this process counts as verified when `allowed_image` is `None`).
    pub fn client(&self) -> Arc<DaemonClient> {
        DaemonClient::new(ClientConfig {
            endpoint: self.endpoint(),
            client_hint: "test-agent".into(),
            args: vec!["mcp".into()],
            spawn: None,
            start_wait: Duration::ZERO,
        })
    }

    pub fn web(&self) -> Web {
        Web {
            port: self.port(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
            session: None,
        }
    }

    /// A logged-in window client (what `vaultwarden-mcp-broker open` plus the page do).
    pub async fn web_login(&self) -> Web {
        let mut w = self.web();
        w.login(self.app()).await;
        w
    }

    /// Unlocks through the window API.
    pub async fn unlock(&self, w: &Web, retention_days: u32) -> Value {
        let (st, v, _) = w
            .req(
                "POST",
                "/api/unlock",
                Some(json!({"server": self.fake.srv.url, "email": self.acct.email, "password": PASSWORD, "retention_days": retention_days, "confirm_server_change": true})),
            )
            .await;
        assert_eq!(st, 200, "{v}");
        v
    }
}

/// Another daemon of the same sandbox (a second machine).
pub struct Node {
    pub dir: TmpDir,
    pub daemon: Option<Daemon>,
    pub clock: Arc<ManualClock>,
    pub opener: Arc<RecOpener>,
    pub verifier: Arc<Scripted>,
    pub endpoint: String,
}

impl Node {
    pub fn app(&self) -> &Arc<App> {
        &self.daemon.as_ref().expect("running").app
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir.join("data")
    }

    pub async fn stop(&mut self) {
        if let Some(d) = self.daemon.take() {
            d.stop().await;
        }
    }
}

pub struct Web {
    pub port: u16,
    pub http: reqwest::Client,
    /// The session id the page keeps in memory and sends as `X-Broker-Session`.
    pub session: Option<String>,
}

impl Web {
    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub async fn login(&mut self, app: &App) {
        let url = app.window.login_url("status").unwrap();
        self.login_url(&url).await;
    }

    /// Logs in with the address the daemon gave (`#token=...`), as the page does.
    pub async fn login_url(&mut self, url: &str) {
        let token = url
            .split("token=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string();
        let r = self
            .http
            .post(format!("{}/api/session", self.origin()))
            .header("origin", self.origin())
            .json(&json!({"token": token}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert!(
            r.headers().get("set-cookie").is_none(),
            "the window sets no cookie"
        );
        let v: Value = r.json().await.unwrap();
        self.session = Some(v["session"].as_str().unwrap().to_string());
    }

    /// A request as the page would send it. (A change that weakens the protection is verified by the daemon itself:
    /// with the default fake of the harness the system says yes, so the page has nothing to add.)
    pub async fn req(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value, reqwest::header::HeaderMap) {
        self.req_raw(method, path, body).await
    }

    pub async fn req_raw(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value, reqwest::header::HeaderMap) {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let mut rb = self
            .http
            .request(m, format!("{}{path}", self.origin()))
            .header("origin", self.origin());
        if let Some(c) = &self.session {
            rb = rb.header("x-broker-session", c);
        }
        if let Some(b) = body {
            rb = rb.json(&b);
        }
        let r = rb.send().await.unwrap();
        let st = r.status().as_u16();
        let headers = r.headers().clone();
        let text = r.text().await.unwrap();
        (
            st,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
            headers,
        )
    }

    pub async fn status(&self) -> Value {
        let (st, v, _) = self.req("GET", "/api/status", None).await;
        assert_eq!(st, 200, "{v}");
        v
    }
}

/// Polls until `f` is true (up to 10 s).
pub async fn wait_until<F: FnMut() -> bool>(what: &str, mut f: F) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}
