import { describe, expect, it } from 'vitest';
import { ApiError } from './api';
import {
  backToPassword,
  initialFlow,
  MSG_CODE_LIMIT,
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
  message: 'Введите код подтверждения',
  ...over,
});
const err = (status: number, code: string, message = 'm', field: string | null = null, retry: number | null = null) =>
  new ApiError(status, code, message, field, retry);

describe('разблокировка', () => {
  it('без 2FA: пароль, затем готово с предупреждением демона', () => {
    const s = onUnlockResponse(initialFlow(), { result: 'unlocked', warning: 'Не удалось сохранить ключ на диск', status: {} as Status });
    expect(s).toEqual({ phase: 'done', warning: 'Не удалось сохранить ключ на диск' });
  });
  it('2FA: второй шаг, выбор способа, повтор с номером попытки', () => {
    let s = onUnlockResponse(initialFlow(), tf());
    expect(s).toMatchObject({ phase: 'twofactor', provider: 'authenticator', attempt: 1, retry: false, emailSent: false });
    s = selectProvider(s, 'email');
    s = markEmailSent(s);
    expect(s).toMatchObject({ provider: 'email', emailSent: true });
    s = onUnlockResponse(s, tf({ attempt: 2, retry: true, message: 'Код не подошёл. Введите код ещё раз' }));
    expect(s).toMatchObject({ phase: 'twofactor', provider: 'email', attempt: 2, retry: true, emailSent: true });
  });
  it('неподдерживаемые способы отфильтрованы; пусто означает аутентификатор', () => {
    expect(knownProviders(['webauthn', 'email', 'email'])).toEqual(['email']);
    expect(knownProviders(['duo'])).toEqual(['authenticator']);
  });
  it('выбор способа, которого нет, игнорируется', () => {
    const s = onUnlockResponse(initialFlow(), tf({ providers: ['authenticator'] }));
    expect(selectProvider(s, 'email')).toBe(s);
  });
  it('ошибки на втором шаге возвращают к паролю, лимит и сеть оставляют на месте', () => {
    const s = onUnlockResponse(initialFlow(), tf());
    for (const code of ['invalid_credentials', 'no_pending_unlock', 'new_device', 'twofactor_unsupported']) {
      expect(onUnlockError(s, err(422, code))).toMatchObject({ phase: 'password', error: { code } });
    }
    expect(onUnlockError(s, err(502, 'server_unreachable'))).toMatchObject({ phase: 'twofactor', error: { code: 'server_unreachable' } });
    expect(onUnlockError(s, err(429, 'rate_limited', 'm', null, 7))).toMatchObject({ phase: 'twofactor', error: { retryAfter: 7 } });
  });
  it('ошибка на первом шаге остаётся на пароле и несёт поле', () => {
    expect(onUnlockError(initialFlow(), err(400, 'invalid_field', 'Адрес сервера записан неверно', 'server'))).toMatchObject({
      phase: 'password',
      error: { code: 'invalid_field', message: 'Адрес сервера записан неверно', field: 'server', retryAfter: null, status: 400 },
    });
  });
  it('ошибка отправки кода по почте', () => {
    const s = onUnlockResponse(initialFlow(), tf());
    expect(onEmailError(s, err(502, 'server_unreachable'))).toMatchObject({ phase: 'twofactor', error: { code: 'server_unreachable' } });
    expect(onEmailError(s, err(409, 'no_pending_unlock'))).toMatchObject({ phase: 'password' });
  });
  it('проверка полей до отправки', () => {
    expect(validatePassword('')).toBe('Введите пароль от хранилища');
    expect(validatePassword(' ')).toBeNull();
    expect(validateCode('')).toBe('Введите код подтверждения');
    expect(validateCode('12 34 56')).toBeNull();
    expect(validateCode('12ab')).toBe('Код состоит только из цифр');
    expect(normalizeCode(' 123 456 ')).toBe('123456');
  });
  it('три неверных кода подряд: к паролю с понятным сообщением (U-19)', () => {
    const s = onUnlockResponse(initialFlow(), tf({ attempt: 3, retry: true }));
    expect(onUnlockError(s, err(422, 'invalid_credentials', 'Неверный пароль от хранилища или код подтверждения'))).toMatchObject({
      phase: 'password',
      error: { message: MSG_CODE_LIMIT },
    });
  });
  it('«Назад к паролю» сбрасывает начатый вход', () => {
    expect(backToPassword()).toEqual({ phase: 'password', error: null });
  });
});
