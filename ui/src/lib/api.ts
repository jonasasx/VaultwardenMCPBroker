// The API client of the window: one axios instance, typed functions. Components do not call axios directly.
import axios, { AxiosError } from 'axios';
import { t } from '@/i18n/runtime';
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
  VerifyChallenge,
  VerifyProof,
} from './types';

/** A request error. `message` is the text for the user: from the daemon (already in its language) or ours for a lost connection. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly field: string | null = null,
    readonly retryAfter: number | null = null,
    /** "POST /unlock": for the details given to support (no request bodies and no values). */
    readonly request: string | null = null,
    /** A refused verification that a code answers: what the page sends back with the repeated request. */
    readonly verify: VerifyChallenge | null = null,
  ) {
    super(message);
  }
}

// The fixed client-side messages are built when the error is created, in the language of that moment.
export const msgNoConnection = (): string => t('errors.noConnection');
export const msgTimeout = (): string => t('errors.timeout');
export const msgUnauthorized = (): string => t('errors.unauthorized');
export const msgBadToken = (): string => t('errors.badToken');
export const msgGeneric = (): string => t('errors.generic');

type ErrorBody = { error?: { code?: string; message?: string; field?: string | null; verify?: Partial<VerifyChallenge> } };

/** A request that waits for the person to answer the question of the operating system (up to 75 s in the daemon). */
const VERIFY_TIMEOUT = 90_000;

export const http = axios.create({ baseURL: '/api', timeout: 20_000 });

// The window session lives only in the memory of this tab (SB-07): not a cookie (the browser would send it to any port
// of 127.0.0.1), not localStorage and not the address. Closing or refreshing the tab loses it: the window is opened again from the Start menu.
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

/** Subscribers to "the window session is not valid" (401): they show the "Open the window again" screen. */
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
      return Promise.reject(new ApiError(0, timeout ? 'timeout' : 'network', timeout ? msgTimeout() : msgNoConnection(), null, null, request));
    }
    const e = err.response.data?.error;
    if (status === 401 && e?.code === 'bad_token') {
      return Promise.reject(new ApiError(401, 'bad_token', msgBadToken()));
    }
    if (status === 401) {
      unauthorizedListeners.forEach((fn) => fn());
      return Promise.reject(new ApiError(401, 'unauthorized', msgUnauthorized()));
    }
    const retryHeader = Number(err.response.headers?.['retry-after']);
    return Promise.reject(
      new ApiError(
        status,
        e?.code ?? 'internal',
        e?.message ?? msgGeneric(),
        e?.field ?? null,
        Number.isFinite(retryHeader) && retryHeader > 0 ? retryHeader : null,
        request,
        e?.verify?.id ? { id: e.verify.id, mode: 'challenge', left: e.verify.left } : null,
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
  /** The server address differs from the saved one, and the user confirmed it. */
  confirm_server_change?: boolean;
}

export const api = {
  /** Exchanges the one-time token from the window address for a session. */
  session: (token: string) =>
    http.post<{ result: string; session: string }>('/session', { token }).then((r) => {
      setSession(r.data.session);
      return r.data.result;
    }),
  logout: () => http.delete('/session').then((r) => r.data),
  /** Checks the vault address before the password is sent: the password is not passed. */
  checkServer: (server: string) => http.post<ServerCheck>('/server/check', { server }).then((r) => r.data),
  status: () => http.get<Status>('/status').then((r) => r.data),
  unlock: (body: UnlockRequest) => http.post<UnlockResponse>('/unlock', body).then((r) => r.data),
  sendEmailCode: () => http.post<{ result: string }>('/unlock/email', {}).then((r) => r.data),
  lock: () => http.post<{ result: string; status: Status }>('/lock', {}).then((r) => r.data),
  setRetention: (days: number) => http.put<{ result: string; status: Status }>('/retention', { days }).then((r) => r.data),
  approvals: () => http.get<{ approvals: Approval[] }>('/approvals').then((r) => r.data.approvals),
  /** An answer that lets an agent in waits for the person's verification when the machine can ask for one. */
  decide: (id: string, decision: DecisionChoice, verify?: VerifyProof) =>
    http.post<{ result: string }>(`/approvals/${encodeURIComponent(id)}`, verify ? { decision, verify } : { decision }, { timeout: VERIFY_TIMEOUT }).then((r) => r.data),
  audit: (opts: { since?: string; limit?: number } = {}) => {
    const q = new URLSearchParams();
    if (opts.since) q.set('since', opts.since);
    if (opts.limit) q.set('limit', String(opts.limit));
    const qs = q.toString();
    return http.get<{ events: AuditEvent[] }>(`/audit${qs ? `?${qs}` : ''}`).then((r) => r.data.events);
  },
  settings: () => http.get<SettingsResponse>('/settings').then((r) => r.data),
  saveSettings: (patch: Partial<Settings> & SettingsConfirm) => http.put<SettingsResponse>('/settings', patch, { timeout: VERIFY_TIMEOUT }).then((r) => r.data),
  update: () => http.get<UpdateInfo>('/update').then((r) => r.data),
  checkUpdate: () => http.post<UpdateInfo>('/update/check', {}).then((r) => r.data),
  applyUpdate: (allowLock: boolean) => http.post<{ result: string; update: UpdateInfo }>('/update/apply', { allow_lock: allowLock }).then((r) => r.data),
  decisions: () => http.get<{ decisions: StoredDecision[] }>('/decisions').then((r) => r.data.decisions),
  revokeDecision: (id: string) => http.delete(`/decisions/${encodeURIComponent(id)}`).then((r) => r.data),
  /** Connecting agents: stage R3c (flag `capabilities.clients` in the status). */
  clients: () => http.get<{ clients: ClientView[] }>('/clients').then((r) => r.data.clients),
  connectClient: (id: string) => http.post<ClientAction>(`/clients/${encodeURIComponent(id)}/connect`, {}).then((r) => r.data),
  wrapList: () => http.get<{ servers: WrapServer[] }>('/wrap').then((r) => r.data.servers),
  wrapSet: (id: string, enabled: boolean) => http.post<{ result: string; message: string }>('/wrap', { id, enabled }).then((r) => r.data),
  disconnectClient: (id: string) => http.post<ClientAction>(`/clients/${encodeURIComponent(id)}/disconnect`, {}).then((r) => r.data),
};

export function asApiError(e: unknown): ApiError {
  if (e instanceof ApiError) return e;
  return new ApiError(0, 'internal', msgGeneric());
}
