// Типы ответов API окна. Контракт: docs/daemon-api.md.

export type LockReason =
  | 'not_unlocked'
  | 'manual'
  | 'expired'
  | 'auth_failed'
  | 'idle'
  | 'tampered'
  | 'server_unreachable';

export interface AgentInfo {
  id: string;
  name: string;
  found: boolean;
}

export type ClientState = 'connected' | 'not_connected' | 'repair' | 'not_installed' | 'manual' | 'unavailable';

/** Агент в списке подключения (GET /api/clients, этап R3c). */
export interface ClientView {
  id: string;
  name: string;
  installed: boolean;
  connected: boolean;
  version: string | null;
  /** Почему нельзя подключить, по-русски. */
  reason: string | null;
  state: ClientState;
  /** Текст для ручного подключения (для агента, который автоматически не подключается). */
  manual: { title: string; text: string } | null;
}

export interface WrapServer {
  id: string;
  agent: string;
  agent_name: string;
  name: string;
  label: string;
  command: string;
  wrapped: boolean;
  supported: boolean;
  reason: string | null;
}

export interface ClientAction {
  result: string;
  message: string;
  client: ClientView;
}

export interface Policy {
  max_retention_days: number;
  choices: number[];
  invalid: boolean;
  /** Адрес хранилища, который администратор предлагает в форме подключения (пусто — не задан). */
  default_server?: string;
}

/** Состояние защиты из настроек: `false` — защита ослаблена. */
export interface Protection {
  ask_on_first_use: boolean;
  bind_host: boolean;
}

export interface Status {
  state: 'unlocked' | 'locked';
  lock_reason: LockReason | null;
  expires_at: string | null;
  retention_days: number | null;
  memory_only: boolean;
  restore_pending: boolean;
  server: string;
  email: string;
  configured: boolean;
  version: string;
  pending_approvals: number;
  clients: number;
  agents: AgentInfo[];
  policy: Policy;
  window: { port: number };
  /** Возможности сборки демона: `clients` — подключение агентов (этап R3c), `wrap` — обёртка чужих MCP. */
  capabilities?: { clients?: boolean; wrap?: boolean; updates?: boolean };
  /** Агент, открывший окно этой сессии; `null`, если окно открыл человек. Не `null` — показать предупреждение. */
  window_opened_by_agent?: string | null;
  /** Файлы настроек или решений были изменены не через демон: сброшены; текст для пользователя. */
  tamper_notice?: string | null;
  protection?: Protection;
}

export interface Approval {
  id: string;
  client: string;
  /** Агент, найденный демоном по процессам; `null`, если не узнан. */
  agent: string | null;
  item: string;
  fields: string[];
  host?: string;
  action: 'http_request' | 'exec' | 'write_file' | 'mcp_tool' | string;
  scope: string;
  /** http_request: метод. */
  method?: string | null;
  /** http_request: путь как набран агентом (плейсхолдеры нераскрыты), без query. */
  path?: string | null;
  /** exec: команда как набрана (до 300 символов); mcp_tool: инструмент и аргументы. */
  command_preview?: string | null;
  /** write_file: файл. */
  file_path?: string | null;
  /** write_file: начало шаблона (до 300 символов). */
  template_preview?: string | null;
  /** «Всегда» можно ответить только для http_request к хосту. */
  always_allowed?: boolean;
  /** http_request: у записи есть адреса, и ни один не совпал с адресом запроса. */
  host_mismatch?: boolean;
  /** Хосты из адресов записи (до трёх). */
  record_hosts?: string[];
  created: string;
  expires_at: string;
  seconds_left: number;
  /** Сколько запрос ждёт всего (300 с). */
  total_seconds?: number;
}

/** Ответ POST /api/server/check. */
export interface ServerCheck {
  result: string;
  reachable: boolean;
  kind: 'vaultwarden' | 'bitwarden' | 'unknown' | null;
  version: string | null;
  message: string;
}

export type DecisionChoice = 'allow_once' | 'allow_always' | 'deny';

export interface AuditEvent {
  t: string;
  tool: string;
  client?: string;
  agent?: string | null;
  method?: string;
  host?: string;
  path?: string;
  placeholders?: string[];
  decision?: string;
  status?: string;
  http_status?: number;
  error?: string;
  /** Запись и поле, как их написал агент (у отказов «хранилище заблокировано»). */
  ref?: string;
  action?: string;
  note?: string;
  ms?: number;
}

export interface Settings {
  server: string;
  email: string;
  retention_days: number;
  ask_on_first_use: boolean;
  bind_host: boolean;
  idle_lock_minutes: number;
  /** Как брокер обновляется: `auto` — сам, `notify` — только сообщает, `off` — не проверяет. */
  update_policy?: UpdatePolicy;
}

/** Служебные поля `PUT /api/settings` (docs/daemon-api.md): код подтверждения ослабления защиты и подтверждение смены сервера. */
export interface SettingsConfirm {
  confirm_code?: string;
  confirm_server_change?: boolean;
}

export interface SettingsResponse {
  settings: Settings;
  policy: Policy;
  retention_choices: number[];
}

export interface StoredDecision {
  id: string;
  client: string;
  item: string;
  scope: string;
  decision: string;
  created: string;
}

export type UnlockResponse =
  | { result: 'unlocked'; warning: string | null; status: Status }
  | { result: 'twofactor_required'; providers: string[]; attempt: number; retry: boolean; message: string };

export type TwoFactorProvider = 'authenticator' | 'email';

export type UpdatePolicy = 'auto' | 'notify' | 'off';

export type UpdateState = 'unchecked' | 'up_to_date' | 'available' | 'applying' | 'error';

/** Итог последнего обновления: `applied` — готово, `rolled_back` — не удалось, возвращена прежняя версия. */
export interface UpdateResult {
  at: string;
  from: string;
  to: string;
  outcome: 'applied' | 'rolled_back' | 'failed';
  detail: string;
}

/** Ответ GET /api/update (docs/daemon-api.md). */
export interface UpdateInfo {
  enabled: boolean;
  current: string;
  policy: UpdatePolicy;
  state: UpdateState;
  latest: string | null;
  /** Версия обязательна: старая больше не поддерживается. */
  forced: boolean;
  notes: string | null;
  checked_at: string | null;
  error: string | null;
  /** Почему нельзя обновить сейчас: есть неотвеченные запросы агентов или нужно согласие на блокировку хранилища. */
  blocked: null | 'approvals_pending' | 'consent_required';
  blocked_text: string | null;
  last_apply: UpdateResult | null;
  can_rollback: boolean;
}
