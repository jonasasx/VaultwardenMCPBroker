import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, MOCK_SESSION, noHorizontalScroll, openWindow, scenario, visibleText, watchConsole, spaGo } from './helpers';

test('window session expired (401): "The window is out of date", the next step needs no terminal, the command only under "For advanced users" (U-33)', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  await request.post('/__mock/expire');
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible({ timeout: 8000 });
  const problem = page.getByTestId('session-problem');
  await expect(problem).toContainText('Close the window and open "Vaultwarden MCP Broker" from the Start menu');
  expect(await visibleText(page)).not.toMatch(/terminal|vaultwarden-mcp-broker/i);
  await expectVocabulary(page, 'window out of date');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  // the command is in the collapsible block
  const expert = problem.locator('[data-expert]');
  await expect(expert.locator('summary')).toHaveText('For advanced users');
  await expert.locator('summary').click();
  await expect(expert).toContainText('vaultwarden-mcp-broker open');
});

test('no token and no session: the window asks to open it again from the Start menu', async ({ page, request }) => {
  await scenario(request, { expired: true });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible();
  await expect(page.getByTestId('session-problem')).toContainText('Close the window and open "Vaultwarden MCP Broker" from the Start menu');
});

test('token invalid or already used: a clear text, the token is removed from the address right away', async ({ page, request }) => {
  await scenario(request, {});
  await page.goto('/#token=bad');
  await expect(page.getByRole('heading', { name: 'The window did not open' })).toBeVisible();
  await expect(page.getByTestId('session-problem')).toContainText('The sign-in link has expired: it works for half a minute and only once');
  expect(await visibleText(page)).not.toMatch(/terminal|vaultwarden-mcp-broker/i);
  expect(await page.evaluate(() => location.hash)).toBe('');
});

test('the session lives only in the tab memory: the X-Broker-Session header, not a cookie, not storage, not the address', async ({ page, request }) => {
  const seen: { url: string; session: string | undefined; cookie: string | undefined }[] = [];
  page.on('request', (r) => {
    if (r.url().includes('/api/')) seen.push({ url: new URL(r.url()).pathname, session: r.headers()['x-broker-session'], cookie: r.headers().cookie });
  });
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  // the token exchange went without the header, everything else with it and without a cookie
  expect(seen.find((x) => x.url === '/api/session')?.session).toBeUndefined();
  const api = seen.filter((x) => x.url !== '/api/session');
  expect(api.length).toBeGreaterThan(1);
  for (const x of api) {
    expect(x.session, x.url).toBe(MOCK_SESSION);
    expect(x.cookie, x.url).toBeUndefined();
  }
  expect(await page.evaluate(() => document.cookie)).toBe('');
  expect(await page.context().cookies()).toHaveLength(0);
  const stored = await page.evaluate(() => JSON.stringify({ l: { ...localStorage }, s: { ...sessionStorage }, u: location.href }));
  expect(stored).not.toContain(MOCK_SESSION);
  // the mock does not accept the same id in a cookie: a page without its own session but with a cookie stays signed out
  await page.context().addCookies([{ name: 'sb_session', value: MOCK_SESSION, url: 'http://127.0.0.1:4781' }]);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible();
});

test('the token is single-use: refreshing the page loses the tab session, the window asks to open it again', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  expect(await page.evaluate(() => location.hash)).toBe('');
  await page.reload();
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible();
  // signing in again with the same token fails (another address, so that the page loads anew)
  await page.goto('/?again=1#token=good-token');
  await expect(page.getByRole('heading', { name: 'The window did not open' })).toBeVisible();
});

test('loading: skeletons, then the content', async ({ page, request }) => {
  await scenario(request, { delays: { '/api/status': 1200 } });
  await openWindow(page);
  await expect(page.getByTestId('skeleton').first()).toBeVisible();
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible({ timeout: 8000 });
});

test('daemon unavailable on the first load: an error and a retry', async ({ page, request }) => {
  await scenario(request, {});
  let refused = 0;
  await page.route('**/api/status', (r) => (refused++ < 2 ? r.abort('connectionrefused') : r.continue()));
  await openWindow(page);
  await expect(page.getByRole('alert').filter({ hasText: 'No connection to the broker' })).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible({ timeout: 8000 });
});

test('connection lost mid-work: a banner, the last data stays, then the connection returns', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  await page.route('**/api/status', (r) => r.abort('connectionrefused'));
  await expect(page.getByTestId('offline-banner')).toContainText('No connection to the broker', { timeout: 10000 });
  await expect(page.getByTestId('offline-banner')).toContainText('open "Vaultwarden MCP Broker" from the Start menu');
  expect(await visibleText(page)).not.toMatch(/terminal|vaultwarden-mcp-broker/i);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  await page.unroute('**/api/status');
  await expect(page.getByTestId('offline-banner')).toHaveCount(0, { timeout: 10000 });
});

test('no connection to the vault server: the daemon message and a retry', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 502, code: 'server_unreachable', message: 'The vault server is unavailable. Check the server address and the network' }],
  });
  await openWindow(page);
  await page.getByLabel('Vault password').fill('correct-horse');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The vault server is unavailable. Check the server address and the network')).toBeVisible();
  await page.getByLabel('Vault password').fill('correct-horse');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
});

test('administrator limit: the allowed periods come from the policy', async ({ page, request }) => {
  await scenario(request, { locked: true, policy: { max_retention_days: 3, choices: [0, 1, 3], invalid: false }, settings: { retention_days: 7, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0 } });
  await openWindow(page);
  await page.getByLabel('How long not to ask for the password on this computer').click();
  await expect(page.getByRole('option')).toHaveCount(3);
  await expect(page.getByRole('option', { name: '14 days' })).toHaveCount(0);
  // 7 is not in the policy: the nearest allowed value is suggested
  await page.keyboard.press('Escape');
  await expect(page.getByLabel('How long not to ask for the password on this computer')).toContainText('3 days');
});

test('long names do not break the layout', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { server: `https://${'a'.repeat(70)}.example.com`, email: `${'b'.repeat(60)}@example.com` });
  await addApproval(request, { client: 'very-long-agent-name-without-spaces-for-wrap-check', item: 'Entry '.repeat(12) + 'x'.repeat(60), host: `${'x'.repeat(60)}.example.com`, timeoutSec: 90 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  await noHorizontalScroll(page);
});

test('keyboard: space on a switch opens a dialog, the safe answer is focused, Esc returns the focus to the switch', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  const sw = page.getByRole('switch', { name: 'Bind to the address of the item' });
  await sw.focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('dialog')).toBeVisible();
  // focus is inside the dialog, the safe answer is focused, the dangerous button is there, but the person is asked on the screen of the computer afterwards
  await expect(page.getByRole('button', { name: 'Keep it on' })).toBeFocused();
  await expect(page.getByRole('button', { name: 'Turn off anyway' })).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(sw).toBeChecked();
  await expect(sw).toBeFocused();
});

test('Tab walks the page in order, the focus is a solid outline without transparency (U-37)', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { timeoutSec: 290 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  await page.getByRole('button', { name: 'Allow once' }).focus();
  const ring = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    const s = getComputedStyle(el);
    return { style: s.outlineStyle, width: s.outlineWidth, color: s.outlineColor };
  });
  expect(ring.style).toBe('solid');
  expect(ring.width).toBe('2px');
  // the outline color has no alpha channel
  expect(ring.color).toMatch(/^(rgb\(|color\()/);
  expect(ring.color).not.toMatch(/rgba|\/ ?0?\.\d/);
  // Tab order: "Allow once" -> "Deny" -> "Always allow"
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Deny' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: /Always allow/ })).toBeFocused();
});

test('keyboard navigation between sections and the links in the header', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  for (const [name, h] of [['Activity log', 'Activity log'], ['Permissions', 'Permissions'], ['Settings', 'Settings'], ['Home', 'Home']] as const) {
    await page.getByRole('navigation', { name: 'Sections' }).getByRole('link', { name }).click();
    await expect(page.getByRole('heading', { name: h, level: 1 })).toBeVisible();
  }
});

test('direct navigation to a client route (SPA fallback): the server returns the page, sign-in is by the token in the address', async ({ page, request }) => {
  await scenario(request, {});
  await page.goto('/settings#token=good-token');
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  // the same route without a token: the same page, but no sign-in
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible();
});

test('no CSP violations or console errors on all screens', async ({ page, request }) => {
  test.setTimeout(90_000);
  const bad = watchConsole(page);
  await scenario(request, { auditCount: 30, decisions: [{ id: 'a1', client: 'codex', item: 'X', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }] });
  await addApproval(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
  for (const p of ['/', '/log', '/permissions', '/settings', '/kit']) {
    await spaGo(page, p);
    await page.waitForLoadState('networkidle');
  }
  await spaGo(page, '/settings');
  await page.getByRole('switch', { name: 'Bind to the address of the item' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByLabel('Lock when idle').click();
  await page.keyboard.press('Escape');
  expect(bad).toEqual([]);
});

test('accessibility and AA contrast on all screens (axe)', async ({ page, request }) => {
  test.setTimeout(90_000);
  await scenario(request, {
    auditCount: 12,
    decisions: [{ id: 'a1', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }],
  });
  await addApproval(request, { timeoutSec: 300 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  for (const p of ['/', '/log', '/permissions', '/settings']) {
    await spaGo(page, p);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.waitForTimeout(400);
    const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
    expect(res.violations.map((v) => `${p}: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`)).toEqual([]);
  }
  await scenario(request, { locked: true });
  await spaGo(page, '/');
  await expect(page.getByLabel('Vault password')).toBeVisible();
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
  expect(res.violations.map((v) => `locked: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`)).toEqual([]);
});

test('no horizontal scroll at 360 px on all screens', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { auditCount: 15, decisions: [{ id: 'a1', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }] });
  await addApproval(request, { timeoutSec: 300 });
  await openWindow(page);
  for (const p of ['/', '/log', '/permissions', '/settings', '/setup', '/kit']) {
    await spaGo(page, p);
    await expect(page.getByRole('heading').first()).toBeVisible();
    await noHorizontalScroll(page);
  }
});
