// Unlock state: the password, then (if the server asks for it) the verification code.
// Pure functions without React, so that the logic can be unit-tested.
import { t } from '@/i18n/runtime';
import type { ApiError } from './api';
import type { TwoFactorProvider, UnlockResponse } from './types';

export interface FlowError {
  message: string;
  field: string | null;
  code: string;
  /** In how many seconds the request can be repeated (answer 429). */
  retryAfter: number | null;
  /** HTTP status and request: details for support (U-34). */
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

/** The verification methods the window supports: the app and email. Everything else is filtered out. */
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

/** Codes after which the second step makes no sense: send the user back to the password. */
const BACK_TO_PASSWORD = new Set(['invalid_credentials', 'no_pending_unlock', 'new_device', 'twofactor_unsupported']);

/** The message after three wrong codes: the sign-in starts over (U-19). */
export function codeLimitMessage(): string {
  return t('unlock.codeLimit');
}

export function onUnlockError(prev: FlowState, e: ApiError): FlowState {
  const error = toFlowError(e);
  if (prev.phase === 'twofactor') {
    if (e.code === 'invalid_credentials') return { phase: 'password', error: { ...error, message: codeLimitMessage() } };
    if (BACK_TO_PASSWORD.has(e.code)) return { phase: 'password', error };
    return { ...prev, error };
  }
  return { phase: 'password', error };
}

export function selectProvider(prev: FlowState, provider: TwoFactorProvider): FlowState {
  if (prev.phase !== 'twofactor' || !prev.providers.includes(provider)) return prev;
  return { ...prev, provider, error: null };
}

/** "Back" from the second step: to the password; the started sign-in is forgotten (the daemon keeps it for 2 minutes). */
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

/** Field check before sending: an empty password or code never goes to the server. */
export function validatePassword(password: string): string | null {
  return password.length === 0 ? t('unlock.validate.passwordEmpty') : null;
}

export function validateCode(code: string): string | null {
  const c = code.replace(/\s+/g, '');
  if (c.length === 0) return t('unlock.validate.codeEmpty');
  if (!/^\d{4,10}$/.test(c)) return t('unlock.validate.codeDigits');
  return null;
}

export function normalizeCode(code: string): string {
  return code.replace(/\s+/g, '');
}
