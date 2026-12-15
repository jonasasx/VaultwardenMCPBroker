import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api } from './api';
import { bootstrapSession, parseHash, resetBootstrapForTests } from './session';

describe('sign-in by token', () => {
  beforeEach(() => {
    resetBootstrapForTests();
    window.history.replaceState(null, '', '/');
  });
  afterEach(() => vi.restoreAllMocks());

  it('parsing the fragment', () => {
    expect(parseHash('#token=abc&view=unlock')).toEqual({ token: 'abc', view: 'unlock' });
    expect(parseHash('#view=approvals')).toEqual({ token: null, view: 'approvals' });
    expect(parseHash('#token=abc&view=evil')).toEqual({ token: 'abc', view: 'status' });
    expect(parseHash('')).toEqual({ token: null, view: 'status' });
  });
  it('the token is erased from the address at once and exchanged exactly once', async () => {
    const spy = vi.spyOn(api, 'session').mockResolvedValue('ok');
    window.history.replaceState(null, '', '/log#token=secret-token&view=unlock');
    const boot = bootstrapSession();
    expect(window.location.hash).toBe('');
    expect(window.location.pathname).toBe('/log');
    bootstrapSession();
    bootstrapSession();
    expect(await boot.ready).toBeNull();
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenCalledWith('secret-token');
    expect(boot.view).toBe('unlock');
  });
  it('no token, no exchange', async () => {
    const spy = vi.spyOn(api, 'session').mockResolvedValue('ok');
    const boot = bootstrapSession();
    expect(await boot.ready).toBeNull();
    expect(spy).not.toHaveBeenCalled();
  });
  it('an exchange error is returned as the value', async () => {
    vi.spyOn(api, 'session').mockRejectedValue(new ApiError(401, 'bad_token', 'The sign-in link is not valid'));
    window.history.replaceState(null, '', '/#token=x');
    const err = await bootstrapSession().ready;
    expect(err).toMatchObject({ code: 'bad_token', message: 'The sign-in link is not valid' });
  });
});
