// Состояние разблокировки: пароль, затем (если сервер требует) код подтверждения.
// Чистые функции без React, чтобы логику можно было проверить юнит-тестами.
import type { ApiError } from './api';
import type { TwoFactorProvider, UnlockResponse } from './types';

export interface FlowError {
  message: string;
  field: string | null;
  code: string;
  /** Через сколько секунд можно повторить (ответ 429). */
  retryAfter: number | null;
  /** HTTP-статус и запрос: для сведений поддержке (U-34). */
  status: number;
  request: string | null;
}

export type FlowState =
  | { phase: 'password'; error: FlowError | null }
  | {
      phase: 'twofactor';
      providers: TwoFactorProvider[];
      provider: TwoFactorProvider;
      attempt: number;
      retry: boolean;
      message: string;
      emailSent: boolean;
      error: FlowError | null;
    }
  | { phase: 'done'; warning: string | null };

export const MAX_TWOFACTOR_ATTEMPTS = 3;

export function initialFlow(): FlowState {
  return { phase: 'password', error: null };
}

export function toFlowError(e: ApiError): FlowError {
  return { message: e.message, field: e.field, code: e.code, retryAfter: e.retryAfter, status: e.status, request: e.request };
}

/** Способы подтверждения, которые окно умеет: приложение и почта. Остальное отфильтровано. */
export function knownProviders(list: string[]): TwoFactorProvider[] {
  const out: TwoFactorProvider[] = [];
  for (const p of list) if ((p === 'authenticator' || p === 'email') && !out.includes(p)) out.push(p);
  return out.length > 0 ? out : ['authenticator'];
}

export function onUnlockResponse(prev: FlowState, r: UnlockResponse): FlowState {
  if (r.result === 'unlocked') return { phase: 'done', warning: r.warning };
  const providers = knownProviders(r.providers);
  const keep = prev.phase === 'twofactor' && providers.includes(prev.provider) ? prev.provider : (providers[0] ?? 'authenticator');
  return {
    phase: 'twofactor',
    providers,
    provider: keep,
    attempt: r.attempt,
    retry: r.retry,
    message: r.message,
    emailSent: prev.phase === 'twofactor' ? prev.emailSent : false,
    error: null,
  };
}

/** Коды, после которых второй шаг бессмысленен: вернуть пользователя к паролю. */
const BACK_TO_PASSWORD = new Set(['invalid_credentials', 'no_pending_unlock', 'new_device', 'twofactor_unsupported']);

/** Сообщение после трёх неверных кодов: вход начинается сначала (U-19). */
export const MSG_CODE_LIMIT = 'Код не подошёл три раза. Введите пароль от хранилища заново, брокер запросит новый код.';

export function onUnlockError(prev: FlowState, e: ApiError): FlowState {
  const error = toFlowError(e);
  if (prev.phase === 'twofactor') {
    if (e.code === 'invalid_credentials') return { phase: 'password', error: { ...error, message: MSG_CODE_LIMIT } };
    if (BACK_TO_PASSWORD.has(e.code)) return { phase: 'password', error };
    return { ...prev, error };
  }
  return { phase: 'password', error };
}

export function selectProvider(prev: FlowState, provider: TwoFactorProvider): FlowState {
  if (prev.phase !== 'twofactor' || !prev.providers.includes(provider)) return prev;
  return { ...prev, provider, error: null };
}

/** «Назад» со второго шага: к вводу пароля, начатый вход забывается (демон держит его 2 минуты). */
export function backToPassword(): FlowState {
  return initialFlow();
}

export function markEmailSent(prev: FlowState): FlowState {
  return prev.phase === 'twofactor' ? { ...prev, emailSent: true, error: null } : prev;
}

export function onEmailError(prev: FlowState, e: ApiError): FlowState {
  if (prev.phase !== 'twofactor') return prev;
  if (e.code === 'no_pending_unlock') return { phase: 'password', error: toFlowError(e) };
  return { ...prev, error: toFlowError(e) };
}

/** Проверка поля перед отправкой: пустой пароль или код не уходят на сервер. */
export function validatePassword(password: string): string | null {
  return password.length === 0 ? 'Введите пароль от хранилища' : null;
}

export function validateCode(code: string): string | null {
  const c = code.replace(/\s+/g, '');
  if (c.length === 0) return 'Введите код подтверждения';
  if (!/^\d{4,10}$/.test(c)) return 'Код состоит только из цифр';
  return null;
}

export function normalizeCode(code: string): string {
  return code.replace(/\s+/g, '');
}
