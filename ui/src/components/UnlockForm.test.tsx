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

  it('the default period is fitted to the policy', () => {
    expect(pickRetention([0, 1, 3, 7, 14, 30], 7)).toBe(7);
    expect(pickRetention([0, 1, 3], 7)).toBe(3);
    expect(pickRetention([0], 7)).toBe(0);
    expect(pickRetention([14, 30], 7)).toBe(14);
  });

  it('an empty password is not sent to the server', async () => {
    const spy = vi.spyOn(api, 'unlock');
    const { user } = setup();
    await user.click(screen.getByRole('button', { name: 'Unlock' }));
    expect(screen.getByText('Enter the vault password', { selector: 'p' })).toBeInTheDocument();
    expect(spy).not.toHaveBeenCalled();
  });

  it('the password goes with the address, email and period; the field is cleared after any answer', async () => {
    const spy = vi.spyOn(api, 'unlock').mockRejectedValue(new ApiError(422, 'invalid_credentials', 'Wrong vault password or verification code'));
    const { user } = setup();
    const field = screen.getByLabelText('Vault password');
    expect(field).toHaveAttribute('type', 'password');
    expect(field).toHaveAttribute('autocomplete', 'new-password');
    await user.type(field, 'hunter2{Enter}');
    await waitFor(() => expect(screen.getByText('Wrong vault password or verification code')).toBeInTheDocument());
    expect(spy).toHaveBeenCalledWith({ server: 'https://vault.example.com', email: 'user@example.com', password: 'hunter2', retention_days: 7 });
    expect(field).toHaveValue('');
    // the password is not in the markup or in the text nodes
    expect(document.body.innerHTML).not.toContain('hunter2');
  });

  it('a double Enter sends one request', async () => {
    let release: (v: unknown) => void = () => {};
    const spy = vi.spyOn(api, 'unlock').mockImplementation(() => new Promise((r) => (release = r)) as never);
    const { user } = setup();
    await user.type(screen.getByLabelText('Vault password'), 'pw{Enter}');
    await user.keyboard('{Enter}');
    await user.click(screen.getByRole('button', { name: /Unlock/ }));
    expect(spy).toHaveBeenCalledTimes(1);
    expect(screen.getByRole('button', { name: /Unlock/ })).toBeDisabled();
    release({ result: 'unlocked', warning: null, status: STATUS });
  });

  it('two-factor: the password is not asked again, the code goes without it, success is reported with the warning', async () => {
    const spy = vi
      .spyOn(api, 'unlock')
      .mockResolvedValueOnce({ result: 'twofactor_required', providers: ['authenticator'], attempt: 1, retry: false, message: 'Enter the verification code' })
      .mockResolvedValueOnce({ result: 'unlocked', warning: 'Could not save the sign-in to disk', status: STATUS });
    const { user, onUnlocked } = setup();
    await user.type(screen.getByLabelText('Vault password'), 'pw{Enter}');
    expect(await screen.findByRole('heading', { name: 'Verification code' })).toBeInTheDocument();
    expect(screen.queryByLabelText('Vault password')).toBeNull();
    await user.type(screen.getByLabelText('Code', { exact: true }), '123 456{Enter}');
    await waitFor(() => expect(onUnlocked).toHaveBeenCalledWith({ status: STATUS, warning: 'Could not save the sign-in to disk' }));
    expect(spy).toHaveBeenNthCalledWith(2, { twofactor: { provider: 'authenticator', code: '123456' } });
  });

  it('two-factor by email: the code is sent first', async () => {
    vi.spyOn(api, 'unlock').mockResolvedValueOnce({ result: 'twofactor_required', providers: ['email'], attempt: 1, retry: false, message: 'Enter the verification code' });
    const send = vi.spyOn(api, 'sendEmailCode').mockResolvedValue({ result: 'sent' });
    const { user } = setup();
    await user.type(screen.getByLabelText('Vault password'), 'pw{Enter}');
    await user.click(await screen.findByRole('button', { name: 'Send code by email' }));
    expect(send).toHaveBeenCalledTimes(1);
    expect(await screen.findByText('Code sent. Check your email.')).toBeInTheDocument();
  });

  it('a server field error is shown as a general message', async () => {
    vi.spyOn(api, 'unlock').mockRejectedValue(new ApiError(400, 'invalid_field', 'The server address is not valid', 'server'));
    const { user } = setup();
    await user.type(screen.getByLabelText('Vault password'), 'pw{Enter}');
    expect(await screen.findByText('The server address is not valid')).toBeInTheDocument();
  });
});
