//! The implementation of [`daemon::integrations::Integrations`]: what the window may do with agents. CLI calls
//! are started only from here, on a request of the window, one at a time, with fixed arguments.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use daemon::integrations::{ActionResult, ClientView, Fail, FailKind, Integrations, WrapItem};

use crate::agents::{self, AgentError, AgentId, Link, Outcome};
use crate::config::Config;
use crate::wrap;

const VERSION_TTL: Duration = Duration::from_secs(120);

struct Inner {
    cfg: Config,
    exe: PathBuf,
    versions: Mutex<HashMap<AgentId, (Instant, Option<String>)>>,
    busy: tokio::sync::Mutex<()>,
}

fn fail_of(e: &AgentError) -> Fail {
    let kind = match e {
        AgentError::NotInstalled | AgentError::NameTaken | AgentError::Unsupported(_) => {
            FailKind::Conflict
        }
        AgentError::Unreadable(_) | AgentError::CliFailed(_) | AgentError::NotRegistered => {
            FailKind::Failed
        }
        AgentError::CliTimeout => FailKind::Timeout,
        AgentError::Invalid(_) => FailKind::Invalid,
        AgentError::NotFound => FailKind::NotFound,
    };
    Fail {
        kind,
        code: e.code(),
        message: e.to_string(),
    }
}

/// Agents and wrapping for the window.
pub struct Manager(Arc<Inner>);

impl Manager {
    /// A manager for this installation; `exe` is the program that agents are pointed at (the daemon's own).
    #[must_use]
    pub fn new(cfg: Config, exe: PathBuf) -> Arc<Manager> {
        Arc::new(Manager(Arc::new(Inner {
            cfg,
            exe,
            versions: Mutex::new(HashMap::new()),
            busy: tokio::sync::Mutex::new(()),
        })))
    }
}

impl Inner {
    fn version_of(&self, id: AgentId, cli: &std::path::Path) -> Option<String> {
        {
            let m = self.versions.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((t, v)) = m.get(&id)
                && t.elapsed() < VERSION_TTL
            {
                return v.clone();
            }
        }
        let v = agents::cli_version(&self.cfg, cli);
        self.versions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, (Instant::now(), v.clone()));
        v
    }

    fn view(&self, id: AgentId) -> ClientView {
        let s = agents::status(&self.cfg, id, &self.exe);
        let name = id.display().to_string();
        let (installed, connected, state, reason) = match (&s.cli, &s.link) {
            (None, _) => (
                false,
                false,
                "not_installed",
                Some("Программа не найдена на этом компьютере".to_string()),
            ),
            (Some(_), Ok(Link::Connected)) => (true, true, "connected", None),
            (Some(_), Ok(Link::NotConnected)) => (true, false, "not_connected", None),
            (Some(_), Ok(Link::Stale)) => (
                true,
                false,
                "repair",
                Some(
                    "Запись брокера указывает на другой файл. Кнопка «Подключить» обновит её"
                        .into(),
                ),
            ),
            (Some(_), Ok(Link::Foreign)) => (
                true,
                false,
                "unavailable",
                Some(AgentError::NameTaken.to_string()),
            ),
            (Some(_), Err(e)) => (true, false, "unavailable", Some(e.to_string())),
        };
        let version = s.cli.as_deref().and_then(|c| self.version_of(id, c));
        ClientView {
            id: id.as_str().into(),
            name,
            installed,
            connected,
            version,
            reason,
            state: state.into(),
            manual: None,
        }
    }
}

#[async_trait]
impl Integrations for Manager {
    async fn clients(&self) -> Vec<ClientView> {
        let me = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || AgentId::ALL.into_iter().map(|a| me.view(a)).collect())
            .await
            .unwrap_or_default()
    }

    async fn connect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail> {
        let agent = AgentId::parse(id).ok_or(Fail {
            kind: FailKind::NotFound,
            code: "unknown_client",
            message: "Такого агента нет".into(),
        })?;
        let _g = self.0.busy.lock().await;
        let me = Arc::clone(&self.0);
        let r = tokio::task::spawn_blocking(move || {
            agents::connect(&me.cfg, agent, &me.exe, false).map(|d| (d.outcome, me.view(agent)))
        })
        .await
        .map_err(|_| internal())?
        .map_err(|e| fail_of(&e))?;
        let (result, message) = match r.0 {
            Outcome::Changed => (
                "connected",
                format!(
                    "{} подключён к брокеру. Перезапустите {}, чтобы он увидел брокера",
                    agent.display(),
                    agent.display()
                ),
            ),
            Outcome::Already => (
                "already_connected",
                format!("{} уже подключён", agent.display()),
            ),
            Outcome::Repaired => (
                "repaired",
                format!(
                    "Запись брокера в {} обновлена. Перезапустите агент",
                    agent.display()
                ),
            ),
        };
        Ok((
            ActionResult {
                result: result.into(),
                message,
            },
            r.1,
        ))
    }

    async fn disconnect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail> {
        let agent = AgentId::parse(id).ok_or(Fail {
            kind: FailKind::NotFound,
            code: "unknown_client",
            message: "Такого агента нет".into(),
        })?;
        let _g = self.0.busy.lock().await;
        let me = Arc::clone(&self.0);
        let r = tokio::task::spawn_blocking(move || {
            agents::disconnect(&me.cfg, agent, false).map(|d| (d.outcome, me.view(agent)))
        })
        .await
        .map_err(|_| internal())?
        .map_err(|e| fail_of(&e))?;
        let (result, message) = if r.0 == Outcome::Already {
            (
                "not_connected",
                format!("{} не был подключён", agent.display()),
            )
        } else {
            (
                "disconnected",
                format!("{} отключён от брокера", agent.display()),
            )
        };
        Ok((
            ActionResult {
                result: result.into(),
                message,
            },
            r.1,
        ))
    }

    async fn wrap_list(&self) -> Result<Vec<WrapItem>, Fail> {
        let me = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || {
            wrap::candidates(&me.cfg)
                .into_iter()
                .map(|c| WrapItem {
                    id: c.id,
                    agent: c.agent.as_str().into(),
                    agent_name: c.agent.display().into(),
                    name: c.name,
                    label: c.label,
                    command: c.preview,
                    wrapped: c.wrapped,
                    supported: c.unsupported.is_none(),
                    reason: c.unsupported,
                })
                .collect()
        })
        .await
        .map_err(|_| internal())
    }

    async fn wrap_set(&self, id: &str, enabled: bool) -> Result<ActionResult, Fail> {
        let _g = self.0.busy.lock().await;
        let me = Arc::clone(&self.0);
        let id = id.to_string();
        let out = tokio::task::spawn_blocking(move || {
            if enabled {
                wrap::wrap(&me.cfg, &id, &me.exe, false)
            } else {
                wrap::unwrap(&me.cfg, &id, &me.exe, false)
            }
        })
        .await
        .map_err(|_| internal())?
        .map_err(|e| fail_of(&e))?;
        let (result, message) = match (enabled, out.outcome) {
            (true, Outcome::Already) => ("already_wrapped", "Сервер уже под защитой брокера"),
            (true, _) => (
                "wrapped",
                "Сервер под защитой брокера. Перезапустите агент, чтобы изменение вступило в силу",
            ),
            (false, Outcome::Already) => ("already_unwrapped", "Сервер уже в исходном виде"),
            (false, _) => (
                "unwrapped",
                "Исходная запись возвращена. Перезапустите агент",
            ),
        };
        Ok(ActionResult {
            result: result.into(),
            message: message.into(),
        })
    }
}

fn internal() -> Fail {
    Fail {
        kind: FailKind::Failed,
        code: "internal",
        message: "Внутренняя ошибка брокера. Повторите действие".into(),
    }
}
