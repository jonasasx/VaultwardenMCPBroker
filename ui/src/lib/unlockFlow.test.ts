import { describe, expect, it } from 'vitest';
import { ApiError } from './api';
import {
  backToPassword,
  initialFlow,
  codeLimitMessage,
  knownProviders,
  markEmailSent,
  normalizeCode,
  onEmailError,
  onUnlockError,
  onUnlockResponse,
  selectProvider,
  validateCode,
  validatePassword,
} from './unlockFlow';
import type { Status, UnlockResponse } from './types';

const tf = (over: Partial<Extract<UnlockResponse, { result: 'twofactor_required' }>> = {}): UnlockResponse => ({
  result: 'twofactor_required',
  providers: ['authenticator', 'email'],
  attempt: 1,
  retry: false,
  message: 'Enter the verification code',
  ...over,
});
const err = (status: number, code: string, message = 'm', field: string | null = null, retry: number | null = null) =>
  new ApiError(status, code, message, field, retry);

describe('unlocking', () => {
  it('without two-factor: the password, then done with the daemon warning', () => {
    const s = onUnlockResponse(initialFlow(), { result: 'unlocked', warning: 'Could not save the sign-in to disk', status: {} as Status });
    expect(s).toEqual({ phase: 'done', warning: 'Could not save the sign-in to disk' });
  });
  it('two-factor: second step, choice of method, repeat with the attempt number', () => {
    let s = onUnlockResponse(initialFlow(), tf());
    expect(s).toMatchObject({ phase: 'twofactor', provider: 'authenticator', attempt: 1, retry: false, emailSent: false });
    s = selectProvider(s, 'email');
    s = markEmailSent(s);
    expect(s).toMatchObject({ provider: 'email', emailSent: true });
    s = onUnlockResponse(s, tf({ attempt: 2, retry: true, message: 'The code was wrong. Enter it again' }));
    expect(s).toMatchObject({ phase: 'twofactor', provider: 'email', attempt: 2, retry: true, emailSent: true });
  });
  it('unsupported methods are filtered out; empty means the authenticator', () => {
    expect(knownProviders(['webauthn', 'email', 'email'])).toEqual(['email']);
    expect(knownProviders(['duo'])).toEqual(['authenticator']);
  });
  it('choosing a method that is not offered is ignored', () => {
    const s = onUnlockResponse(initialFlow(), tf({ providers: ['authenticator'] }));
    expect(selectProvider(s, 'email')).toBe(s);
  });
  it('errors on the second step return to the password; the limit and the network stay in place', () => {
    const s = onUnlockResponse(initialFlow(), tf());
    for (const code of ['invalid_credentials', 'no_pending_unlock', 'new_device', 'twofactor_unsupported']) {
      expect(onUnlockError(s, err(422, code))).toMatchObject({ phase: 'password', error: { code } });
    }
    expect(onUnlockError(s, err(502, 'server_unreachable'))).toMatchObject({ phase: 'twofactor', error: { code: 'server_unreachable' } });
    expect(onUnlockError(s, err(429, 'rate_limited', 'm', null, 7))).toMatchObject({ phase: 'twofactor', error: { retryAfter: 7 } });
  });
  it('an error on the first step stays on the password and carries the field', () => {
    expect(onUnlockError(initialFlow(), err(400, 'invalid_field', 'The server address is not valid', 'server'))).toMatchObject({
      phase: 'password',
      error: { code: 'invalid_field', message: 'The server address is not valid', field: 'server', retryAfter: null, status: 400 },
    });
  });
  it('an error sending the code by email', () => {
    const s = onUnlockResponse(initialFlow(), tf());
    expect(onEmailError(s, err(502, 'server_unreachable'))).toMatchObject({ phase: 'twofactor', error: { code: 'server_unreachable' } });
    expect(onEmailError(s, err(409, 'no_pending_unlock'))).toMatchObject({ phase: 'password' });
  });
  it('field checks before sending', () => {
    expect(validatePassword('')).toBe('Enter the vault password');
    expect(validatePassword(' ')).toBeNull();
    expect(validateCode('')).toBe('Enter the verification code');
    expect(validateCode('12 34 56')).toBeNull();
    expect(validateCode('12ab')).toBe('The code contains digits only');
    expect(normalizeCode(' 123 456 ')).toBe('123456');
  });
  it('three wrong codes in a row: back to the password with a clear message (U-19)', () => {
    const s = onUnlockResponse(initialFlow(), tf({ attempt: 3, retry: true }));
    expect(onUnlockError(s, err(422, 'invalid_credentials', 'Wrong vault password or verification code'))).toMatchObject({
      phase: 'password',
      error: { message: codeLimitMessage() },
    });
  });
  it('"Back to password" resets the started sign-in', () => {
    expect(backToPassword()).toEqual({ phase: 'password', error: null });
  });
});
