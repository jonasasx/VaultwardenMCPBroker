//! The implementation of [`daemon::integrations::Integrations`]: what the window may do with agents. CLI calls
//! are started only from here, on a request of the window, one at a time, with fixed arguments.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use daemon::integrations::{
    ActionResult, ClientView, Fail, FailKind, Integrations, ManualEntry, WrapItem,
};

use crate::agents::{self, AgentError, AgentId, Link, Outcome};
use crate::config::Config;
use crate::hub::{self, HUB_ID, HUB_NAME};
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

impl Inner {
    /// Agent Hub: only read (its registry cache); adding the broker needs a person in the hub.
    fn hub_view(&self) -> ClientView {
        let s = hub::status(&self.cfg, &self.exe);
        let view = s.view();
        let manual = s.wants_entry().then(|| ManualEntry {
            title: "Запись для подключения в Agent Hub".into(),
            text: hub::entry(&self.exe),
        });
        ClientView {
            id: HUB_ID.into(),
            name: HUB_NAME.into(),
            installed: view != hub::View::NotFound,
            connected: view == hub::View::Connected,
            version: None,
            reason: s.reason(),
            state: match view {
                hub::View::NotFound => "not_installed",
                hub::View::Manual => "manual",
                hub::View::Connected => "connected",
            }
            .into(),
            manual,
        }
    }
}

impl Manager {
    /// Agent Hub cannot be connected or disconnected from here: the answer says so, or that nothing is left to do.
    async fn hub_action(&self, connect: bool) -> Result<(ActionResult, ClientView), Fail> {
        let me = Arc::clone(&self.0);
        let (s, view) =
            tokio::task::spawn_blocking(move || (hub::status(&me.cfg, &me.exe), me.hub_view()))
                .await
                .map_err(|_| internal())?;
        let listed = matches!(s.link, hub::HubLink::Connected);
        let ok = |result: &str, message: &str| {
            Ok((
                ActionResult {
                    result: result.into(),
                    message: message.into(),
                },
                view.clone(),
            ))
        };
        if !s.installed {
            return Err(Fail {
                kind: FailKind::Conflict,
                code: "not_installed",
                message: "Agent Hub не найден на этом компьютере".into(),
            });
        }
        match (connect, listed) {
            (true, true) => ok("already_connected", "Брокер уже есть в реестре Agent Hub"),
            (true, false) => Err(Fail {
                kind: FailKind::Conflict,
                code: "manual_required",
                message: format!("{}.", hub::MANUAL_STEP),
            }),
            (false, false) if s.link == hub::HubLink::NotListed => {
                ok("not_connected", "Брокера нет в реестре Agent Hub")
            }
            (false, _) if s.link == hub::HubLink::Foreign => Err(Fail {
                kind: FailKind::Conflict,
                code: "name_taken",
                message: AgentError::NameTaken.to_string(),
            }),
            (false, _) => Err(Fail {
                kind: FailKind::Conflict,
                code: "manual_required",
                message:
                    "Запись брокера удаляется в самом Agent Hub. Брокер чужие настройки не меняет"
                        .into(),
            }),
        }
    }
}

#[async_trait]
impl Integrations for Manager {
    async fn clients(&self) -> Vec<ClientView> {
        let me = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || {
            let mut v: Vec<ClientView> = AgentId::ALL.into_iter().map(|a| me.view(a)).collect();
            v.push(me.hub_view());
            v
        })
        .await
        .unwrap_or_default()
    }

    async fn connect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail> {
        if id == HUB_ID {
            return self.hub_action(true).await;
        }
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
        if id == HUB_ID {
            return self.hub_action(false).await;
        }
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
