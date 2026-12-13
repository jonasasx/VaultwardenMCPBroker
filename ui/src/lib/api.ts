// Клиент API окна: один экземпляр axios, типизированные функции. Компоненты axios напрямую не зовут.
import axios, { AxiosError } from 'axios';
import type {
  Approval,
  AuditEvent,
  ClientAction,
  ClientView,
  ServerCheck,
  WrapServer,
  DecisionChoice,
  Settings,
  SettingsConfirm,
  SettingsResponse,
  Status,
  StoredDecision,
  TwoFactorProvider,
  UnlockResponse,
  UpdateInfo,
} from './types';

/** Ошибка запроса. `message` — русский текст для пользователя (от демона или наш для обрыва связи). */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly field: string | null = null,
    readonly retryAfter: number | null = null,
    /** «POST /unlock»: для сведений поддержке (без тел запросов и значений). */
    readonly request: string | null = null,
  ) {
    super(message);
  }
}

export const MSG_NO_CONNECTION =
  'Нет связи с брокером на этом компьютере. Возможно, он остановлен. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»';
export const MSG_TIMEOUT = 'Брокер не ответил вовремя. Попробуйте ещё раз';
export const MSG_UNAUTHORIZED = 'Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»';
export const MSG_BAD_TOKEN = 'Ссылка для входа устарела: она действует полминуты и только один раз. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»';
export const MSG_GENERIC = 'Не получилось. Повторите действие, а если ошибка останется, скопируйте сведения для поддержки ниже';

type ErrorBody = { error?: { code?: string; message?: string; field?: string | null } };

export const http = axios.create({ baseURL: '/api', timeout: 20_000 });

// Сессия окна живёт только в памяти этой вкладки (SB-07): не cookie (её браузер отправил бы на любой порт
// 127.0.0.1), не localStorage и не адрес. Закрытие или обновление вкладки её теряет: окно открывается заново из меню «Пуск».
let sessionId: string | null = null;
export function setSession(id: string | null): void {
  sessionId = id;
}
export function hasSession(): boolean {
  return sessionId !== null;
}
http.interceptors.request.use((cfg) => {
  if (sessionId) cfg.headers.set('X-Broker-Session', sessionId);
  return cfg;
});

/** Подписчики на «сессия окна недействительна» (401): показывают экран «Откройте окно заново». */
const unauthorizedListeners = new Set<() => void>();
export function onUnauthorized(fn: () => void): () => void {
  unauthorizedListeners.add(fn);
  return () => unauthorizedListeners.delete(fn);
}

http.interceptors.response.use(
  (res) => res,
  (err: AxiosError<ErrorBody>) => {
    const status = err.response?.status ?? 0;
    const request = `${(err.config?.method ?? 'get').toUpperCase()} ${err.config?.url ?? ''}`.trim();
    if (!err.response) {
      const timeout = err.code === 'ECONNABORTED' || err.code === 'ETIMEDOUT';
      return Promise.reject(new ApiError(0, timeout ? 'timeout' : 'network', timeout ? MSG_TIMEOUT : MSG_NO_CONNECTION, null, null, request));
    }
    const e = err.response.data?.error;
    if (status === 401 && e?.code === 'bad_token') {
      return Promise.reject(new ApiError(401, 'bad_token', MSG_BAD_TOKEN));
    }
    if (status === 401) {
      unauthorizedListeners.forEach((fn) => fn());
      return Promise.reject(new ApiError(401, 'unauthorized', MSG_UNAUTHORIZED));
    }
    const retryHeader = Number(err.response.headers?.['retry-after']);
    return Promise.reject(
      new ApiError(
        status,
        e?.code ?? 'internal',
        e?.message ?? MSG_GENERIC,
        e?.field ?? null,
        Number.isFinite(retryHeader) && retryHeader > 0 ? retryHeader : null,
        request,
      ),
    );
  },
);

export interface UnlockRequest {
  server?: string;
  email?: string;
  password?: string;
  retention_days?: number;
  twofactor?: { provider: TwoFactorProvider; code: string };
  /** Адрес сервера отличается от сохранённого, и пользователь это подтвердил. */
  confirm_server_change?: boolean;
}

export const api = {
  /** Обмен одноразового токена из адреса окна на сессию. */
  session: (token: string) =>
    http.post<{ result: string; session: string }>('/session', { token }).then((r) => {
      setSession(r.data.session);
      return r.data.result;
    }),
  logout: () => http.delete('/session').then((r) => r.data),
  /** Проверка адреса хранилища до отправки пароля: пароль не передаётся. */
  checkServer: (server: string) => http.post<ServerCheck>('/server/check', { server }).then((r) => r.data),
  status: () => http.get<Status>('/status').then((r) => r.data),
  unlock: (body: UnlockRequest) => http.post<UnlockResponse>('/unlock', body).then((r) => r.data),
  /** Одноразовый код для ослабления защиты (показывается в диалоге подтверждения). */
  settingsConfirm: () => http.post<{ code: string; expires_in: number }>('/settings/confirm', {}).then((r) => r.data),
  sendEmailCode: () => http.post<{ result: string }>('/unlock/email', {}).then((r) => r.data),
  lock: () => http.post<{ result: string; status: Status }>('/lock', {}).then((r) => r.data),
  setRetention: (days: number) => http.put<{ result: string; status: Status }>('/retention', { days }).then((r) => r.data),
  approvals: () => http.get<{ approvals: Approval[] }>('/approvals').then((r) => r.data.approvals),
  decide: (id: string, decision: DecisionChoice) =>
    http.post<{ result: string }>(`/approvals/${encodeURIComponent(id)}`, { decision }).then((r) => r.data),
  audit: (opts: { since?: string; limit?: number } = {}) => {
    const q = new URLSearchParams();
    if (opts.since) q.set('since', opts.since);
    if (opts.limit) q.set('limit', String(opts.limit));
    const qs = q.toString();
    return http.get<{ events: AuditEvent[] }>(`/audit${qs ? `?${qs}` : ''}`).then((r) => r.data.events);
  },
  settings: () => http.get<SettingsResponse>('/settings').then((r) => r.data),
  saveSettings: (patch: Partial<Settings> & SettingsConfirm) => http.put<SettingsResponse>('/settings', patch).then((r) => r.data),
  update: () => http.get<UpdateInfo>('/update').then((r) => r.data),
  checkUpdate: () => http.post<UpdateInfo>('/update/check', {}).then((r) => r.data),
  applyUpdate: (allowLock: boolean) => http.post<{ result: string; update: UpdateInfo }>('/update/apply', { allow_lock: allowLock }).then((r) => r.data),
  decisions: () => http.get<{ decisions: StoredDecision[] }>('/decisions').then((r) => r.data.decisions),
  revokeDecision: (id: string) => http.delete(`/decisions/${encodeURIComponent(id)}`).then((r) => r.data),
  /** Подключение агентов — этап R3c (флаг `capabilities.clients` в статусе). */
  clients: () => http.get<{ clients: ClientView[] }>('/clients').then((r) => r.data.clients),
  connectClient: (id: string) => http.post<ClientAction>(`/clients/${encodeURIComponent(id)}/connect`, {}).then((r) => r.data),
  wrapList: () => http.get<{ servers: WrapServer[] }>('/wrap').then((r) => r.data.servers),
  wrapSet: (id: string, enabled: boolean) => http.post<{ result: string; message: string }>('/wrap', { id, enabled }).then((r) => r.data),
  disconnectClient: (id: string) => http.post<ClientAction>(`/clients/${encodeURIComponent(id)}/disconnect`, {}).then((r) => r.data),
};

export function asApiError(e: unknown): ApiError {
  if (e instanceof ApiError) return e;
  return new ApiError(0, 'internal', MSG_GENERIC);
}
