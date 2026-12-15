import { afterEach, describe, expect, it, vi } from 'vitest';
import { chooseLocale } from '@/i18n/runtime';
import { ApiError, api, hasSession, http, msgBadToken, msgGeneric, msgNoConnection, msgUnauthorized, onUnauthorized, setSession } from './api';

type Adapter = NonNullable<typeof http.defaults.adapter>;

function respond(status: number, data: unknown, headers: Record<string, string> = {}): Adapter {
  return (async (config: never) => {
    const res = { data, status, statusText: '', headers, config, request: {} };
    if (status >= 400) throw Object.assign(new Error('x'), { isAxiosError: true, response: res, config });
    return res;
  }) as unknown as Adapter;
}

describe('API client', () => {
  const orig = http.defaults.adapter;
  afterEach(() => {
    http.defaults.adapter = orig;
  });

  it('the error text comes from the daemon answer, the field is kept', async () => {
    http.defaults.adapter = respond(400, { error: { code: 'invalid_field', message: 'The email address is not valid', field: 'email' } });
    const e = await api.saveSettings({ email: 'x' }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ApiError);
    expect(e).toMatchObject({ status: 400, code: 'invalid_field', message: 'The email address is not valid', field: 'email' });
  });

  it('429: Retry-After is available', async () => {
    http.defaults.adapter = respond(429, { error: { code: 'rate_limited', message: 'Too many attempts' } }, { 'retry-after': '12' });
    const e = await api.unlock({ password: 'x' }).catch((x: unknown) => x);
    expect(e).toMatchObject({ code: 'rate_limited', retryAfter: 12 });
  });

  it('401 notifies the window and gives the next step', async () => {
    http.defaults.adapter = respond(401, { error: { code: 'unauthorized', message: 'Sign-in required' } });
    const seen = vi.fn();
    const off = onUnauthorized(seen);
    const e = await api.status().catch((x: unknown) => x);
    off();
    expect(seen).toHaveBeenCalledTimes(1);
    expect(e).toMatchObject({ status: 401, code: 'unauthorized', message: msgUnauthorized() });
  });

  it('401 on the token exchange (bad_token) is not an expired session', async () => {
    http.defaults.adapter = respond(401, { error: { code: 'bad_token', message: 'The sign-in link is not valid' } });
    const seen = vi.fn();
    const off = onUnauthorized(seen);
    const e = await api.session('x').catch((x: unknown) => x);
    off();
    expect(seen).not.toHaveBeenCalled();
    expect(e).toMatchObject({ code: 'bad_token', message: msgBadToken() });
  });

  it('no answer: a clear message without technical details', async () => {
    http.defaults.adapter = (async () => {
      throw Object.assign(new Error('connect ECONNREFUSED 127.0.0.1:47821'), { isAxiosError: true, code: 'ERR_NETWORK' });
    }) as unknown as Adapter;
    const e = (await api.status().catch((x: unknown) => x)) as ApiError;
    expect(e.code).toBe('network');
    expect(e.message).toBe(msgNoConnection());
    expect(e.message).not.toContain('ECONNREFUSED');
  });

  it('an answer without an error body: the generic text, not "Error 500"', async () => {
    http.defaults.adapter = respond(500, '<html>boom</html>');
    const e = (await api.status().catch((x: unknown) => x)) as ApiError;
    expect(e.message).toBe(msgGeneric());
    expect(e.message).not.toContain('boom');
    expect(e.request).toBe('GET /status');
  });

  it('the connection and sign-in texts do not point to the terminal', () => {
    for (const t of [msgNoConnection(), msgUnauthorized(), msgBadToken()]) expect(t).not.toMatch(/terminal|vaultwarden-mcp-broker|command/i);
    expect(msgUnauthorized()).toBe('Close the window and open "Vaultwarden MCP Broker" from the Start menu.');
  });

  it('the fixed messages follow the language at the moment of the error', async () => {
    await chooseLocale('ru');
    try {
      http.defaults.adapter = (async () => {
        throw Object.assign(new Error('x'), { isAxiosError: true, code: 'ERR_NETWORK' });
      }) as unknown as Adapter;
      const e = (await api.status().catch((x: unknown) => x)) as ApiError;
      expect(e.message).toBe(msgNoConnection());
      expect(e.message).toMatch(/Нет связи с брокером/);
    } finally {
      await chooseLocale(null);
    }
    expect(msgNoConnection()).toMatch(/^No connection to the broker/);
  });

  it('the session comes in the body, stays in memory and travels in the X-Broker-Session header, not a cookie', async () => {
    const seen: Record<string, unknown>[] = [];
    http.defaults.adapter = (async (config: { headers: { get?: (k: string) => unknown; toJSON?: () => Record<string, unknown> }; url?: string; withCredentials?: boolean }) => {
      seen.push({ url: config.url, header: config.headers.get?.('X-Broker-Session'), withCredentials: config.withCredentials });
      const data = config.url === '/session' ? { result: 'ok', session: 'a'.repeat(64) } : { state: 'unlocked' };
      return { data, status: 200, statusText: '', headers: {}, config, request: {} };
    }) as unknown as Adapter;
    setSession(null);
    expect(hasSession()).toBe(false);
    expect(await api.session('tok')).toBe('ok');
    expect(hasSession()).toBe(true);
    await api.status();
    expect(seen[0]).toMatchObject({ url: '/session', header: undefined });
    expect(seen[1]).toMatchObject({ url: '/status', header: 'a'.repeat(64) });
    expect(seen.some((x) => x.withCredentials)).toBe(false);
    // the value is stored nowhere: not in the browser storages, not in the address, not in a cookie
    for (const store of [localStorage, sessionStorage]) {
      for (let i = 0; i < store.length; i += 1) expect(store.getItem(store.key(i) as string)).not.toContain('a'.repeat(64));
    }
    expect(document.cookie).not.toContain('a'.repeat(64));
    expect(window.location.href).not.toContain('a'.repeat(64));
    setSession(null);
    await api.status();
    expect(seen[2]).toMatchObject({ url: '/status', header: undefined });
  });

  it('the vault address check does not send a password', async () => {
    let sent: unknown;
    http.defaults.adapter = (async (config: { data?: string; url?: string }) => {
      sent = config.data;
      return { data: { result: 'ok', reachable: true, kind: 'vaultwarden', version: '1.0', message: 'm' }, status: 200, statusText: '', headers: {}, config, request: {} };
    }) as unknown as Adapter;
    const r = await api.checkServer('https://vault.example.com');
    expect(r.kind).toBe('vaultwarden');
    expect(JSON.parse(sent as string)).toEqual({ server: 'https://vault.example.com' });
  });
});
