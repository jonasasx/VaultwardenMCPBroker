import { expect, test, type Page } from '@playwright/test';
import type { Stack } from './global-setup';

// The real daemon: the window opens with a one-time token, like `vaultwarden-mcp-broker open` does; the agent is played by
// the dev_stack control server (POST /resolve waits for the user's answer in the window). The daemon sees
// "Claude Code" in the process chain (dev_stack substitutes it), so cards of the `claude-code` client are confirmed and cards of another name are not.
// The window session lives only in the memory of the tab and is sent in the X-Broker-Session header: API calls from the test take it
// from the requests of the page itself. The tests run in order and depend on each other: wizard, approvals, permissions,
// log, retention period, lock, settings, serving.
test.describe.configure({ mode: 'serial' });

const stack = (): Stack => JSON.parse(process.env.DEV_STACK ?? '{}') as Stack;

async function ctl<T = Record<string, unknown>>(path: string, body: unknown = {}): Promise<T> {
  const r = await fetch(`${stack().control}${path}`, path === '/state' ? { method: 'GET' } : { method: 'POST', body: JSON.stringify(body) });
  return (await r.json()) as T;
}

const sessions = new WeakMap<Page, string>();

async function openWindow(page: Page, view = 'status', route = '') {
  const { url } = await ctl<{ url: string }>('/login', { view });
  await page.goto(route ? url.replace('/#', `${route}#`) : url);
}

/** An API request on behalf of the page: the session is taken from the header that the page itself sends. */
async function api<T = unknown>(page: Page, path: string, init: { method?: string; body?: unknown } = {}): Promise<{ status: number; body: T }> {
  await expect.poll(() => sessions.get(page) ?? '', { message: 'the page has not sent a session yet' }).not.toBe('');
  const sid = sessions.get(page) as string;
  return page.evaluate(
    async ({ path: p, sid: s, init: i }) => {
      const r = await fetch(`/api${p}`, {
        method: i.method ?? 'GET',
        headers: { 'X-Broker-Session': s, ...(i.body ? { 'Content-Type': 'application/json' } : {}) },
        body: i.body ? JSON.stringify(i.body) : undefined,
      });
      return { status: r.status, body: (await r.json()) as never };
    },
    { path, sid, init },
  );
}

let callId = 100;

/** The agent asks for a value: the request goes to the daemon until the user answers in the window. Every call has its own number: "allow once" covers one call. */
function agentAsks(item: string, over: Record<string, unknown> = {}) {
  return ctl<{ ok: boolean; value?: string; error?: string }>('/resolve', { client: 'claude-code', item, field: 'password', action: 'exec', call_id: callId++, ...over });
}

const consoleErrors: string[] = [];
test.beforeEach(({ page }) => {
  page.on('request', (r) => {
    const s = r.headers()['x-broker-session'];
    if (s) sessions.set(page, s);
  });
  page.on('console', (m) => {
    // expected 4xx answers (wrong password, outdated window) are written by the browser as "Failed to load resource": this is not a page error
    if (/failed to load resource/i.test(m.text())) return;
    if (m.type() === 'error' || /content security policy/i.test(m.text())) consoleErrors.push(`${m.type()}: ${m.text()}`);
  });
  page.on('pageerror', (e) => consoleErrors.push(String(e)));
});

async function unlockWith2fa(page: Page, code = stack().totp ?? '') {
  await page.getByLabel('Vault password').fill(stack().password);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Verification code' })).toBeVisible();
  await page.getByLabel('Code', { exact: true }).fill(code);
  await page.keyboard.press('Enter');
}

interface Status {
  state: string;
  expires_at: string | null;
  retention_days: number | null;
  memory_only: boolean;
  policy: { default_server?: string };
  protection: { ask_on_first_use: boolean; bind_host: boolean };
  verification: { mode: string; strict: boolean; setting: string; pinned: boolean };
}
const apiStatus = async (page: Page) => (await api<Status>(page, '/status')).body;

test('first-run wizard: one form, address check, password with 2FA and a 14-day period', async ({ page }) => {
  await openWindow(page);
  // the daemon embeds the interface: the token is removed from the address, the wizard opened by itself
  await expect(page.getByRole('heading', { name: 'Connect the broker', level: 1 })).toBeVisible();
  expect(await page.evaluate(() => location.hash)).toBe('');
  // the default address from the administrator policy is not set in this run
  await expect(page.getByLabel('Vault address')).toHaveValue('');
  await page.getByLabel('Vault address').fill(stack().vault_url);
  await page.getByLabel('Account email').fill(stack().email);
  await page.getByLabel('How long not to ask for the password on this computer').click();
  await page.getByRole('option', { name: '14 days' }).click();
  // wrong password: the address is checked, a clear daemon error, the field is cleared
  await page.getByLabel('Vault password').fill('not-the-password');
  const check = page.waitForResponse((r) => r.url().endsWith('/api/server/check'));
  await page.keyboard.press('Enter');
  const checked = (await (await check).json()) as { reachable: boolean; kind: string };
  expect(checked).toMatchObject({ reachable: true, kind: 'vaultwarden' });
  await expect(page.getByText('Wrong vault password or verification code')).toBeVisible();
  await expect(page.getByLabel('Vault password')).toHaveValue('');

  await page.getByLabel('Vault password').fill(stack().password);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Verification code' })).toBeVisible();
  await expect(page.getByText('The vault asks you to confirm a second time that it is you.')).toBeVisible();
  // wrong code, then the right one
  await page.getByLabel('Code', { exact: true }).fill('000000');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The code was not accepted. Enter the code again. Attempt 2 of 3.')).toBeVisible();
  await page.getByLabel('Code', { exact: true }).fill(stack().totp ?? '');
  await page.keyboard.press('Enter');

  // step 2: the daemon has no installer, agents are shown without errors and without "soon"
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
  await expect(page.getByTestId('agents-found')).toBeVisible();
  await expect(page.getByText('Soon')).toHaveCount(0);
  await expect(page.getByTestId('wizard-check')).toContainText('Check that everything works');
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('radio', { name: 'Ask me for every request' })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Continue' }).click();
  // step 4: updates, "Only notify" is the default
  await expect(page.getByRole('radio', { name: 'Only notify' })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('button', { name: 'Go to the home page' }).click();
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  await expect(page.getByText(/Done: the vault is unlocked until/)).toBeVisible();

  const st = await apiStatus(page);
  expect(st).toMatchObject({ state: 'unlocked', retention_days: 14, memory_only: false });
  const exp = new Date(st.expires_at as string);
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toContainText(String(exp.getUTCDate()));
  await expect(page.getByTestId('status-card')).toContainText(stack().email);
});

test('address check: the password is not sent, an unreachable and a wrong address get clear answers', async ({ page }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  const ok = await api<{ reachable: boolean; kind: string; message: string }>(page, '/server/check', { method: 'POST', body: { server: stack().vault_url } });
  expect(ok.body).toMatchObject({ reachable: true, kind: 'vaultwarden', message: 'Server found: it is a Vaultwarden vault' });
  const down = await api<{ reachable: boolean; message: string }>(page, '/server/check', { method: 'POST', body: { server: 'https://127.0.0.1:1' } });
  expect(down.body.reachable).toBe(false);
  expect(down.body.message).toContain('The server does not answer');
  const bad = await api<{ error: { code: string; field: string } }>(page, '/server/check', { method: 'POST', body: { server: 'http://example.com' } });
  expect(bad).toMatchObject({ status: 400, body: { error: { code: 'invalid_field', field: 'server' } } });
});

test('approval: what exactly, "allow once", "deny", "always" only for a site and reuse without a question', async ({ page }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();

  // command: once, there is no "Always allow"
  const once = agentAsks('test-item', { details: { command_preview: 'echo {{vw:test-item}} | tee /tmp/x' } });
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible({ timeout: 10_000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code asks to run a command with your password "test-item"');
  await expect(card.getByRole('group', { name: 'Command' })).toContainText('echo {{vw:test-item}} | tee /tmp/x');
  await expect(card.getByTestId('countdown')).toContainText('left');
  await expect(card.getByTestId('trust-note')).toHaveCount(0);
  await expect(card.getByRole('button', { name: /Always allow/ })).toHaveCount(0);
  await card.getByRole('button', { name: 'Allow once' }).click();
  expect(await once).toMatchObject({ ok: true, value: 'pw-VALUE-1' });
  await expect(card).toHaveCount(0, { timeout: 10_000 });

  // deny; another agent name while Claude Code is found gives a note
  const denied = agentAsks('with-item-key', { client: 'codex' });
  await expect(card).toContainText('Codex asks to run a command', { timeout: 10_000 });
  await expect(card.getByTestId('trust-note')).toContainText('found "Claude Code" running');
  await card.getByRole('button', { name: 'Deny' }).click();
  expect(await denied).toMatchObject({ ok: false });
  await expect(card).toHaveCount(0, { timeout: 10_000 });

  // site: "always" is offered for the address, the second time there is no question
  const http = { action: 'http_request', host: 'api.example.test', details: { scheme: 'https', method: 'GET', path: '/v1/{{vw:with-item-key}}/x' } };
  const always = agentAsks('with-item-key', http);
  await expect(card).toBeVisible({ timeout: 10_000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code asks to send a request to api.example.test with your password "with-item-key"');
  await expect(card.getByRole('group', { name: 'Request' })).toHaveText('GET api.example.test/v1/{{vw:with-item-key}}/x');
  const alwaysButton = card.getByRole('button', { name: /Always allow/ });
  await expect(alwaysButton).toContainText('for api.example.test');
  await alwaysButton.click();
  expect(await always).toMatchObject({ ok: true, value: 'pw-ik' });
  expect(await agentAsks('with-item-key', http)).toMatchObject({ ok: true, value: 'pw-ik' });
  await expect(card).toHaveCount(0);

  // the "always" decision is not accepted for a command, even if it is requested bypassing the window
  const exec = agentAsks('with-item-key');
  await expect(card).toBeVisible({ timeout: 10_000 });
  const id = (await api<{ approvals: { id: string; always_allowed: boolean }[] }>(page, '/approvals')).body.approvals[0];
  expect(id?.always_allowed).toBe(false);
  const forced = await api<{ error: { code: string; field: string } }>(page, `/approvals/${id?.id}`, { method: 'POST', body: { decision: 'allow_always' } });
  expect(forced).toMatchObject({ status: 400, body: { error: { code: 'invalid_field', field: 'decision' } } });
  await card.getByRole('button', { name: 'Deny' }).click();
  expect(await exec).toMatchObject({ ok: false });
});

test('permissions: the "always" decision is visible with the last use, is revoked, after the revocation the agent is asked again', async ({ page }) => {
  await openWindow(page, 'status', '/permissions');
  const rows = page.getByTestId('decision-rows').getByRole('row');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Claude Code');
  await expect(rows.first()).toContainText('with-item-key');
  await expect(rows.first()).toContainText('api.example.test');
  // the use of "always" is written by the broker engine, and this stand has no engine: the log is empty, the column says so honestly
  await expect(rows.first().getByTestId('last-used')).toHaveText('Not found in the log', { timeout: 10_000 });
  await rows.first().getByRole('button', { name: /Revoke/ }).click();
  await expect(page.getByText('You have not allowed anything "always" yet')).toBeVisible();

  // it will ask again
  const ask = agentAsks('with-item-key', { action: 'http_request', host: 'api.example.test', details: { scheme: 'https', method: 'GET', path: '/v1/x' } });
  await page.getByRole('link', { name: 'Home' }).click();
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible({ timeout: 10_000 });
  await card.getByRole('button', { name: 'Allow once' }).click();
  expect(await ask).toMatchObject({ ok: true });
});

test('time to answer is up: red countdown, the agent is refused, the card disappears', async ({ page }) => {
  await openWindow(page);
  const ask = agentAsks('test-item', { client: 'qwen-code' });
  const card = page.getByTestId('approval-card');
  const early = await Promise.race([ask, page.waitForTimeout(2500).then(() => null)]);
  expect(early, `the agent got an answer before the question: ${JSON.stringify(early)}`).toBeNull();
  await expect(card).toContainText('Qwen Code', { timeout: 10_000 });
  // in this run the daemon waits 15 seconds: the last 30 seconds are already red
  await expect(card.locator('[data-urgent="true"]')).toBeVisible();
  const res = await ask;
  expect(res.ok).toBe(false);
  expect(res.error ?? '').toContain('approval_timeout');
  await expect(card).toHaveCount(0, { timeout: 10_000 });
});

test('log: decisions, unlocks and refusals without secret values; filter and search', async ({ page }) => {
  await openWindow(page, 'status', '/log');
  const body = page.getByTestId('journal-rows');
  await expect(body.getByRole('row').first()).toBeVisible();
  await expect(body).toContainText('Answer to an agent request');
  await expect(body).toContainText('Vault unlocked');
  await expect(body).toContainText('Claude Code');
  await expect(body).toContainText('Codex');
  await expect(body).toContainText('Denied');
  await expect(body).toContainText('The user did not respond');
  await expect(body).toContainText('test-item (password)');
  // the password values of the fake vault are absent from the log and the page
  const text = await page.locator('body').innerText();
  for (const secret of ['pw-VALUE-1', 'pw-ik', stack().password]) expect(text).not.toContain(secret);
  const log = JSON.stringify((await api(page, '/audit')).body);
  for (const secret of ['pw-VALUE-1', 'pw-ik', stack().password]) expect(log).not.toContain(secret);

  // filter by agent, by result, and search
  await page.getByLabel('Agent', { exact: true }).click();
  await page.getByRole('option', { name: 'Codex' }).click();
  await expect(body.getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Reset filters' }).first().click();
  await page.getByLabel('Result').click();
  await page.getByRole('option', { name: 'The user did not respond' }).click();
  await expect(body.getByRole('row')).not.toHaveCount(0);
  await expect(body).not.toContainText('Denied');
  await page.getByRole('button', { name: 'Reset filters' }).first().click();
  await page.getByLabel('Search').fill('qwen');
  await expect(body).toContainText('Qwen Code');
  await expect(body.getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);
});

test('retention period: shorten from 14 to 3 days, then until restart', async ({ page }) => {
  await openWindow(page);
  await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
  await page.getByLabel(/Remember the password for no longer than/).click();
  await expect(page.getByRole('option', { name: '30 days' })).toHaveCount(0);
  await page.getByRole('option', { name: '3 days' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect.poll(async () => (await apiStatus(page)).retention_days).toBe(3);

  await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
  await page.getByLabel(/Remember the password for no longer than/).click();
  await page.getByRole('option', { name: 'Until I restart the computer' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByRole('heading', { name: 'Vault unlocked until the broker restarts' })).toBeVisible();
  expect(await apiStatus(page)).toMatchObject({ memory_only: true, expires_at: null });
});

test('lock: indicator in the header, the agent is refused, unlocking with 2FA restores access', async ({ page }) => {
  await openWindow(page);
  await page.getByRole('button', { name: 'Lock now' }).click();
  await expect(page.getByRole('heading', { name: 'Vault password needed' })).toBeVisible();
  await expect(page.getByTestId('lock-reason')).toContainText('You locked the vault');
  await expect(page.getByTestId('locked-indicator')).toBeVisible();
  expect((await ctl<{ unlocked: boolean }>('/state')).unlocked).toBe(false);
  const refused = await agentAsks('test-item');
  expect(refused.ok).toBe(false);

  // three actions: enter the password, Enter, the code, Enter
  await unlockWith2fa(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  expect((await ctl<{ unlocked: boolean }>('/state')).unlocked).toBe(true);
  await expect(page.getByTestId('locked-indicator')).toHaveCount(0);
  // the default period from the settings is chosen (the wizard saved it: 14 days)
  expect(await apiStatus(page)).toMatchObject({ retention_days: 14 });
});

test('settings: turning off the question is confirmed by the system (here: yes), takes effect, the "Protection weakened" label', async ({ page }) => {
  await openWindow(page, 'status', '/settings');
  const ask = page.getByRole('switch', { name: 'Ask on first use of an item' });
  await expect(ask).toBeChecked();
  await ask.click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('without your knowledge');
  // the default is the trusted same-user model: no question of the system and no note about one; the window shows no code of its own
  await expect(dlg.getByTestId('risk-verify-note')).toHaveCount(0);
  await expect(dlg.getByTestId('risk-code')).toHaveCount(0);
  expect((await apiStatus(page)).verification).toEqual({ mode: 'off', strict: false, setting: 'off', pinned: false });
  const gone = await api<{ error: { code: string } }>(page, '/settings/confirm', { method: 'POST', body: {} });
  expect(gone.status).toBe(404);
  await dlg.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(ask).not.toBeChecked();
  expect((await apiStatus(page)).protection.ask_on_first_use).toBe(false);

  // there is no question any more: the value is issued at once
  const res = await agentAsks('with-item-key', { client: 'codex' });
  expect(res).toMatchObject({ ok: true, value: 'pw-ik' });

  await page.getByRole('link', { name: 'Home' }).click();
  await expect(page.getByTestId('weakened')).toContainText('Protection weakened');
  await page.getByRole('link', { name: 'Settings' }).click();
  await ask.click();
  await expect(ask).toBeChecked();
  await page.getByRole('link', { name: 'Activity log' }).click();
  await expect(page.getByTestId('journal-rows')).toContainText('Settings changed');
  await expect(page.getByTestId('weakened')).toHaveCount(0);
});

test('serving the interface and the session: SPA routes, headers, closed API, X-Broker-Session header instead of a cookie', async ({ page, request }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  const base = stack().window;
  // a client route by a direct address returns the page
  const r = await request.get(`${base}/settings`);
  expect(r.status()).toBe(200);
  expect(r.headers()['content-type']).toContain('text/html');
  expect(await r.text()).toContain('<div id="root">');
  for (const [k, v] of Object.entries({ 'x-frame-options': 'DENY', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer' })) {
    expect(r.headers()[k]).toBe(v);
  }
  const csp = r.headers()['content-security-policy'];
  expect(csp).toContain("script-src 'self'");
  expect(csp).toContain("style-src 'self'");
  expect(csp).not.toContain('unsafe-inline');
  const html = await (await request.get(`${base}/`)).text();
  expect(html).not.toMatch(/<script(?![^>]*\bsrc=)[^>]*>\s*\S/);
  expect(html).not.toMatch(/(src|href)="https?:\/\//);
  expect((await request.get(`${base}/assets/no-such-file.js`)).status()).toBe(404);
  expect((await request.get(`${base}/../Cargo.toml`)).status()).toBeGreaterThanOrEqual(400);

  // the API without a session is closed, the text is clear and has no terminal
  const a = await request.get(`${base}/api/status`);
  expect(a.status()).toBe(401);
  const msg = ((await a.json()) as { error: { message: string } }).error.message;
  expect(msg).toContain('"Vaultwarden MCP Broker"');
  expect(msg).not.toMatch(/vaultwarden-mcp-broker|terminal/i);

  // the same identifier in a cookie is not accepted, in the header it is accepted; the CORS preflight request is rejected
  const sid = sessions.get(page) as string;
  expect(sid).toMatch(/^[0-9a-f]{64}$/);
  expect((await request.get(`${base}/api/status`, { headers: { cookie: `sb_session=${sid}; sb_session_${new URL(base).port}=${sid}` } })).status()).toBe(401);
  expect((await request.get(`${base}/api/status`, { headers: { 'x-broker-session': sid } })).status()).toBe(200);
  const pre = await request.fetch(`${base}/api/status`, {
    method: 'OPTIONS',
    headers: { origin: 'http://evil.example', 'access-control-request-method': 'GET', 'access-control-request-headers': 'x-broker-session' },
  });
  expect(pre.status()).toBe(403);
  expect(pre.headers()['access-control-allow-origin']).toBeUndefined();
  // in the browser the session is neither in a cookie nor in the storages
  expect(await page.context().cookies()).toHaveLength(0);
  expect(await page.evaluate(() => JSON.stringify({ c: document.cookie, l: { ...localStorage }, s: { ...sessionStorage } }))).not.toContain(sid);

  // refreshing the page loses the tab session: "The window is out of date", no terminal
  await page.reload();
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('session-problem')).toContainText('Close the window and open "Vaultwarden MCP Broker" from the Start menu');
});

test('session sign-out: the session stops working, the page asks to open the window again', async ({ page, request }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  const sid = sessions.get(page) as string;
  await api(page, '/session', { method: 'DELETE' });
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible({ timeout: 10_000 });
  expect((await request.get(`${stack().window}/api/status`, { headers: { 'x-broker-session': sid } })).status()).toBe(401);
});

test('no CSP violations or console errors during the whole run', () => {
  expect(consoleErrors).toEqual([]);
});
