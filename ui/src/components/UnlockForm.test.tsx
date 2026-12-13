import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api } from '@/lib/api';
import type { Status } from '@/lib/types';
import { pickRetention, UnlockForm } from './UnlockForm';

const STATUS = { state: 'unlocked' } as Status;

function setup(over: Partial<Parameters<typeof UnlockForm>[0]> = {}) {
  const onUnlocked = vi.fn();
  render(
    <UnlockForm server="https://vault.example.com" email="user@example.com" choices={[0, 1, 3, 7, 14, 30]} defaultRetention={7} onUnlocked={onUnlocked} {...over} />,
  );
  return { onUnlocked, user: userEvent.setup() };
}

describe('UnlockForm', () => {
  afterEach(() => vi.restoreAllMocks());

  it('срок по умолчанию подгоняется под политику', () => {
    expect(pickRetention([0, 1, 3, 7, 14, 30], 7)).toBe(7);
    expect(pickRetention([0, 1, 3], 7)).toBe(3);
    expect(pickRetention([0], 7)).toBe(0);
    expect(pickRetention([14, 30], 7)).toBe(14);
  });

  it('пустой пароль не уходит на сервер', async () => {
    const spy = vi.spyOn(api, 'unlock');
    const { user } = setup();
    await user.click(screen.getByRole('button', { name: 'Разблокировать' }));
    expect(screen.getByText('Введите пароль от хранилища', { selector: 'p' })).toBeInTheDocument();
    expect(spy).not.toHaveBeenCalled();
  });

  it('пароль уходит с адресом, почтой и сроком, поле очищается после ответа в любом случае', async () => {
    const spy = vi.spyOn(api, 'unlock').mockRejectedValue(new ApiError(422, 'invalid_credentials', 'Неверный мастер-пароль или код подтверждения'));
    const { user } = setup();
    const field = screen.getByLabelText('Пароль от хранилища');
    expect(field).toHaveAttribute('type', 'password');
    expect(field).toHaveAttribute('autocomplete', 'new-password');
    await user.type(field, 'hunter2{Enter}');
    await waitFor(() => expect(screen.getByText('Неверный мастер-пароль или код подтверждения')).toBeInTheDocument());
    expect(spy).toHaveBeenCalledWith({ server: 'https://vault.example.com', email: 'user@example.com', password: 'hunter2', retention_days: 7 });
    expect(field).toHaveValue('');
    // пароля нет в разметке и в текстовых узлах
    expect(document.body.innerHTML).not.toContain('hunter2');
  });

  it('двойной Enter отправляет один запрос', async () => {
    let release: (v: unknown) => void = () => {};
    const spy = vi.spyOn(api, 'unlock').mockImplementation(() => new Promise((r) => (release = r)) as never);
    const { user } = setup();
    await user.type(screen.getByLabelText('Пароль от хранилища'), 'pw{Enter}');
    await user.keyboard('{Enter}');
    await user.click(screen.getByRole('button', { name: /Разблокировать/ }));
    expect(spy).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: /Разблокировать/ })).toBeDisabled();
    release({ result: 'unlocked', warning: null, status: STATUS });
  });

  it('2FA: пароль не спрашивают повторно, код уходит без пароля, успех сообщается наружу с предупреждением', async () => {
    const spy = vi
      .spyOn(api, 'unlock')
      .mockResolvedValueOnce({ result: 'twofactor_required', providers: ['authenticator'], attempt: 1, retry: false, message: 'Введите код подтверждения' })
      .mockResolvedValueOnce({ result: 'unlocked', warning: 'Не удалось сохранить ключ на диск', status: STATUS });
    const { user, onUnlocked } = setup();
    await user.type(screen.getByLabelText('Пароль от хранилища'), 'pw{Enter}');
    expect(await screen.findByRole('heading', { name: 'Код подтверждения' })).toBeInTheDocument();
    expect(screen.queryByLabelText('Пароль от хранилища')).toBeNull();
    await user.type(screen.getByLabelText('Код', { exact: true }), '123 456{Enter}');
    await waitFor(() => expect(onUnlocked).toHaveBeenCalledWith({ status: STATUS, warning: 'Не удалось сохранить ключ на диск' }));
    expect(spy).toHaveBeenNthCalledWith(2, { twofactor: { provider: 'authenticator', code: '123456' } });
  });

  it('2FA по почте: сначала отправка кода', async () => {
    vi.spyOn(api, 'unlock').mockResolvedValueOnce({ result: 'twofactor_required', providers: ['email'], attempt: 1, retry: false, message: 'Введите код подтверждения' });
    const send = vi.spyOn(api, 'sendEmailCode').mockResolvedValue({ result: 'sent' });
    const { user } = setup();
    await user.type(screen.getByLabelText('Пароль от хранилища'), 'pw{Enter}');
    await user.click(await screen.findByRole('button', { name: 'Отправить код на почту' }));
    expect(send).toHaveBeenCalledTimes(1);
    expect(await screen.findByText('Код отправлен. Проверьте почту.')).toBeInTheDocument();
  });

  it('ошибка поля сервера показывается общим сообщением', async () => {
    vi.spyOn(api, 'unlock').mockRejectedValue(new ApiError(400, 'invalid_field', 'Адрес сервера записан неверно', 'server'));
    const { user } = setup();
    await user.type(screen.getByLabelText('Пароль от хранилища'), 'pw{Enter}');
    expect(await screen.findByText('Адрес сервера записан неверно')).toBeInTheDocument();
  });
});
