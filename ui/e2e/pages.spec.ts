import { expect, test } from '@playwright/test';
import { CONFIRM_CODE, expectVocabulary, mockState, noHorizontalScroll, openWindow, scenario } from './helpers';

// Activity log, permissions, settings.

test('log: table, loading by pages, filters by agent and date', async ({ page, request }) => {
  await scenario(request, { auditCount: 260 });
  await openWindow(page, '', '/log');
  await expect(page.getByRole('heading', { name: 'Activity log', level: 1 })).toBeVisible();
  const rows = page.getByTestId('journal-rows').getByRole('row');
  await expect(rows).toHaveCount(50);
  await expect(page.locator('th')).toHaveText(['Time', 'Agent', 'Item', 'Address', 'Action', 'Result']);
  await expect(page.getByTestId('journal-rows')).toContainText('Tracker example (password)');
  await expect(page.getByTestId('journal-rows')).toContainText('tracker.example.test/api/v1/issue/');
  await expect(page.getByTestId('journal-rows')).toContainText('Site response: 200');
  await expect(page.getByText('Showing 50 of 200 loaded')).toBeVisible();

  const more = page.getByRole('button', { name: 'Show more' });
  await more.click();
  await expect(rows).toHaveCount(100);
  await more.click();
  await more.click();
  await expect(rows).toHaveCount(200);
  // the loaded part is exhausted: a request with a large limit
  await more.click();
  await expect(rows).toHaveCount(250);
  expect((await mockState(request)).calls.some((c) => /limit=400/.test(c.path))).toBeTruthy();
  await more.click();
  await expect(page.getByText('No more entries')).toBeVisible();

  // filter by agent
  await page.getByLabel('Agent').click();
  await page.getByRole('option', { name: 'Codex' }).click();
  const n = await rows.count();
  expect(n).toBeGreaterThan(10);
  expect(n).toBeLessThan(250);
  await expect(page.getByTestId('journal-rows').getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);

  // the "From date" filter in the future: empty result and a clear way out
  await page.getByRole('button', { name: 'Reset filters' }).first().click();
  await page.getByLabel('From date').fill('2099-01-01');
  await expect(page.getByText('Nothing matches these filters')).toBeVisible();
  await page.getByRole('button', { name: 'Reset filters' }).last().click();
  await expect(rows.first()).toBeVisible();
});

test('log: date presets, filter by result, search, CSV', async ({ page, request }) => {
  const now = Date.now();
  const ago = (min: number) => new Date(now - min * 60_000).toISOString().replace(/\.\d{3}Z$/, 'Z');
  const day = 24 * 60;
  await scenario(request, {
    audit: [
      { t: ago(5), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200 },
      { t: ago(8), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/issue/X-1', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 404 },
      { t: ago(20), tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
      { t: ago(30), tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy key:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
      { t: ago(40), tool: 'http_request', client: 'claude-code', agent: 'claude-code', status: 'error', error: 'secret locked', ref: 'Git token:token' },
      { t: ago(day * 3), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['Old entry:password'], decision: 'allow_always_stored', status: 'ok' },
      { t: ago(day * 20), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['Very old entry:password'], decision: 'allow_always_stored', status: 'ok' },
    ],
  });
  await openWindow(page, '', '/log');
  const rows = page.getByTestId('journal-rows').getByRole('row');
  await expect(rows).toHaveCount(7);
  // the HTTP status is visible
  await expect(rows.filter({ hasText: 'X-1' })).toContainText('Site response: 404');

  // date presets
  await page.getByRole('button', { name: 'Today' }).click();
  await expect(page.getByRole('button', { name: 'Today' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByLabel('From date')).not.toHaveValue('');
  await page.getByRole('button', { name: '7 days' }).click();
  await expect(rows.filter({ hasText: 'Old entry' })).toHaveCount(1);
  await expect(rows.filter({ hasText: 'Very old entry' })).toHaveCount(0);
  await page.getByRole('button', { name: '30 days' }).click();
  await expect(rows.filter({ hasText: 'Very old entry' })).toHaveCount(1);
  await page.getByRole('button', { name: '30 days' }).click();
  await expect(page.getByLabel('From date')).toHaveValue('');

  // filter by result
  await page.getByLabel('Result').click();
  await page.getByRole('option', { name: 'Denied', exact: true }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('evil.example/collect');
  await page.getByLabel('Result').click();
  await page.getByRole('option', { name: 'The user did not respond' }).click();
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Result').click();
  await page.getByRole('option', { name: 'The vault was locked' }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Git token (field "token")');
  await page.getByRole('button', { name: 'Reset filters' }).first().click();
  await expect(rows).toHaveCount(7);

  // search
  await page.getByLabel('Search').fill('evil');
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Search').fill('404');
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Search').fill('tracker example');
  await expect(rows).toHaveCount(3);
  await page.getByLabel('Search').fill('no such thing');
  await expect(page.getByText('Nothing matches these filters')).toBeVisible();
  await page.getByRole('button', { name: 'Reset filters' }).first().click();

  // CSV
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Download CSV' }).click()]);
  expect(download.suggestedFilename()).toMatch(/^broker-log-\d{4}-\d{2}-\d{2}\.csv$/);
  const path = await download.path();
  const fs = await import('node:fs');
  const csv = fs.readFileSync(path, 'utf8');
  expect(csv.split('\r\n')[0]).toContain('"Time","Agent","Item","Address","Action","Result","HTTP"');
  expect(csv).toContain('evil.example/collect');
  expect(csv).toContain('"404"');
});

test('log: empty state and an error with a retry', async ({ page, request }) => {
  await scenario(request, { audit: [] });
  await openWindow(page, '', '/log');
  await expect(page.getByText('The log is empty for now')).toBeVisible();

  await scenario(request, { failNext: [{ path: '/api/audit', status: 500, code: 'internal', message: 'Internal broker error. Repeat the action' }] });
  await page.goto('/log?again=1#token=good-token');
  await expect(page.getByRole('alert').filter({ hasText: 'Internal broker error' })).toBeVisible();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('The log is empty for now')).toBeVisible();
});

test('log on a narrow screen: cards instead of a table, no horizontal scroll', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { auditCount: 20 });
  await openWindow(page, '', '/log');
  await expect(page.getByTestId('journal-cards').getByRole('listitem').first()).toBeVisible();
  await expect(page.getByRole('table')).toBeHidden();
  await noHorizontalScroll(page);
});

test('permissions: "Any commands", last use, revoking one and all, empty state', async ({ page, request }) => {
  const used = new Date(Date.now() - 2 * 3600_000).toISOString().replace(/\.\d{3}Z$/, 'Z');
  await scenario(request, {
    audit: [{ t: used, tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/x', placeholders: ['Tracker example:password'], decision: 'allow_always_stored', status: 'ok', http_status: 200 }],
    decisions: [
      { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
      { id: 'a2', client: 'codex', item: 'An item with a very long name that does not fit on one line and has to wrap neatly without breaking the layout', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:00:00Z' },
      { id: 'a3', client: 'codex', item: 'Deploy key', scope: 'write_file', decision: 'allow_always', created: '2026-12-10T09:00:00Z' },
    ],
  });
  await openWindow(page, '', '/permissions');
  const rows = page.getByTestId('decision-rows').getByRole('row');
  await expect(rows).toHaveCount(3);
  await expect(page.locator('th')).toHaveText(['Agent', 'Item', 'Address or action', 'Given', 'Last used', 'Actions']);
  await expect(rows.first()).toContainText('Claude Code');
  await expect(rows.first()).toContainText('tracker.example.test');
  await expect(rows.first()).toContainText('12 December 2026, 18:10');
  await expect(rows.first().getByTestId('last-used')).not.toHaveText('Not found in the log');
  await expect(rows.first().getByTestId('last-used')).toContainText('2026');
  await expect(rows.nth(1)).toContainText('running commands');
  await expect(rows.nth(1)).toContainText('Any commands');
  await expect(rows.nth(1).getByTestId('last-used')).toHaveText('Not found in the log');
  await expect(rows.nth(2)).toContainText('Any files');

  await rows.first().getByRole('button', { name: /Revoke/ }).click();
  await expect(page.getByText('Permission revoked: Claude Code, item "Tracker example"')).toBeVisible();
  await expect(rows).toHaveCount(2);

  await page.getByRole('button', { name: 'Revoke all' }).click();
  await expect(page.getByRole('dialog')).toContainText('The broker will forget all "Always allow" answers (2)');
  await page.getByRole('dialog').getByRole('button', { name: 'Revoke all' }).click();
  await expect(page.getByText('You have not allowed anything "always" yet')).toBeVisible();
  expect((await mockState(request)).decisions).toHaveLength(0);
});

test('settings: turning protection off needs the code from the window; Esc and "Keep it on" change nothing', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await expect(page.getByTestId('about')).toContainText('0.1.0');
  await expect(page.getByTestId('about')).toContainText('Claude Code, Codex');

  const ask = page.getByRole('switch', { name: 'Ask on first use of an item' });
  await expect(ask).toBeChecked();
  await ask.click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('any agent on this computer can use any item from the vault');
  // the code is shown in the window
  await expect(dlg.getByTestId('risk-code')).toHaveText('482 917');
  const confirm = dlg.getByRole('button', { name: 'Turn off anyway' });
  await expect(confirm).toBeDisabled();
  // Esc is a refusal, the setting stays on
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  await expect(ask).toBeChecked();
  await ask.click();
  await page.getByRole('button', { name: 'Keep it on' }).click();
  await expect(ask).toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ ask_on_first_use: true });

  // a wrong code does not enable the button, the right one does; confirm_code goes into the request
  await ask.click();
  await dlg.getByLabel('Enter the code').fill('111 111');
  await expect(confirm).toBeDisabled();
  await dlg.getByLabel('Enter the code').fill(CONFIRM_CODE);
  await expect(confirm).toBeEnabled();
  await confirm.click();
  await expect(ask).not.toBeChecked();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ ask_on_first_use: false });
  expect(st.calls.filter((c) => c.path === '/api/settings/confirm' && c.method === 'POST')).toHaveLength(3);
  expect(st.calls.find((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.ask_on_first_use === false)?.body).toMatchObject({ confirm_code: CONFIRM_CODE });
  // turning it back on needs no code
  await ask.click();
  await expect(ask).toBeChecked();

  const bind = page.getByRole('switch', { name: 'Bind to the address of the item' });
  await bind.click();
  await expect(page.getByRole('dialog')).toContainText('can send the password from the item to any address');
  await page.getByRole('dialog').getByLabel('Enter the code').fill(CONFIRM_CODE);
  await page.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(bind).not.toBeChecked();

  await page.getByLabel('Default password retention').click();
  await page.getByRole('option', { name: '3 days' }).click();
  await page.getByLabel('Lock when idle').click();
  await page.getByRole('option', { name: 'After 30 min' }).click();
  await expect.poll(async () => (await mockState(request)).settings).toMatchObject({ retention_days: 3, idle_lock_minutes: 30, bind_host: false });

  // while the vault is unlocked, the address and the email are not changed
  await expect(page.getByLabel('Vault address')).toBeDisabled();
  await expect(page.getByText('lock the vault first')).toBeVisible();
  // and now the protection is weakened: the label on the home page
  await page.getByRole('link', { name: 'Home' }).click();
  await expect(page.getByTestId('weakened')).toContainText('a password can be sent to any address');
});

test('settings: a session older than 10 minutes: the dialog says how to reopen the window, the button is unavailable', async ({ page, request }) => {
  await scenario(request, { sessionStale: true });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: 'Bind to the address of the item' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('needs a fresh window session (not older than 10 minutes)');
  await expect(dlg).toContainText('Start menu → "Vaultwarden MCP Broker"');
  await expect(dlg.getByRole('button', { name: 'Turn off anyway' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('switch', { name: 'Bind to the address of the item' })).toBeChecked();
});

test('settings: a single "Lock now" instead of two, changing the address of a locked vault with a confirmation', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('button', { name: 'Sign out of the vault' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Lock now' }).click();
  await expect(page.getByText('The vault is locked. To continue, enter your vault password on the home page.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Lock now' })).toHaveCount(0);

  const server = page.getByLabel('Vault address');
  await expect(server).toBeEnabled();
  await server.fill('http://plain.example.com');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('The server address must start with https://')).toBeVisible();
  await server.fill('vault.example.org');
  await page.getByRole('button', { name: 'Save' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('your vault password will be sent to "https://vault.example.org" instead of "https://vault.example.com"');
  await dlg.getByRole('button', { name: 'Change address' }).click();
  await expect(page.getByText('Vault saved')).toBeVisible();
  await expect(server).toHaveValue('https://vault.example.org');
});

test('settings: signal for new requests, "For advanced users" with commands, words without jargon', async ({ page, request }) => {
  await scenario(request, { capabilities: { clients: true, wrap: true } });
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('switch', { name: 'Sound on a new request' })).toBeChecked();
  await page.getByRole('switch', { name: 'Sound on a new request' }).click();
  await expect(page.getByRole('switch', { name: 'Sound on a new request' })).not.toBeChecked();
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('sb-signals') ?? '{}'))).toMatchObject({ sound: false });
  // commands and technical words are only inside "For advanced users"
  await expectVocabulary(page, 'settings');
  const expert = page.locator('[data-expert]').filter({ hasText: 'vaultwarden-mcp-broker open' });
  await expect(expert.locator('summary')).toHaveText('For advanced users');
  await expect(expert).not.toHaveAttribute('open', '');
  await expert.locator('summary').click();
  await expect(expert).toContainText('vaultwarden-mcp-broker open');
  await expect(expert).toContainText('an encrypted access key');
  await expect(expert).toContainText('127.0.0.1:47821');
});

test('settings: protecting input in the agent browser follows the capabilities.wrap flag, commands in "For advanced users"', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Protect password entry')).toHaveCount(0);
  await scenario(request, { capabilities: { clients: true, wrap: true } });
  await page.goto('/settings#token=good-token');
  await expect(page.getByText("Protect password entry in the agent's browser", { exact: true })).toBeVisible();
  const sw = page.getByRole('switch', { name: /Agent's browser/ });
  await expect(sw.first()).not.toBeChecked();
  await expect(page.getByText('Wrapping is not available for Qwen Code yet')).toBeVisible();
  await sw.first().click();
  await expect(page.getByText('protection turned on')).toBeVisible();
  await expect(sw.first()).toBeChecked();
  await expect(page.getByTestId('agent-claude-code')).toContainText('Found, not connected');
  await expect(page.getByTestId('agent-agent-hub')).toContainText('Manual step needed');
  await expect(page.getByTestId('wrap-list').locator('[data-expert]')).toContainText('npx @playwright/mcp@latest');
  await expectVocabulary(page, 'browser protection');
});

test('settings: a save error is shown with a clear text', async ({ page, request }) => {
  await scenario(request, { failNext: [{ path: '/api/settings', method: 'PUT', status: 500, code: 'internal', message: 'Could not save the settings' }] });
  await openWindow(page, '', '/settings');
  await page.getByLabel('Lock when idle').click();
  await page.getByRole('option', { name: 'After 30 min' }).click();
  await expect(page.getByText('Could not save the settings').first()).toBeVisible();
  await expect(page.getByRole('button', { name: 'Copy details for support' })).toBeVisible();
});

test('settings: Agent Hub - a manual step with a ready entry, no connect buttons', async ({ page, request, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await scenario(request, { capabilities: { clients: true, wrap: false }, hub: 'manual' });
  await openWindow(page, '', '/settings');
  const hub = page.getByTestId('agent-agent-hub');
  await expect(hub).toContainText('Manual step needed');
  await expect(hub).toContainText('confirm the addition in Agent Hub itself');
  await expect(hub.getByRole('button', { name: 'Connect' })).toHaveCount(0);
  await expect(hub.getByRole('button', { name: 'Disconnect' })).toHaveCount(0);
  // the entry is in the "For advanced users" block, the button copies it whole
  await expect(hub.locator('[data-expert]')).toContainText('"mode": "per-session"');
  await hub.getByRole('button', { name: 'Copy configuration' }).click();
  await expect(hub.getByText('Copied')).toBeVisible();
  const copied = JSON.parse(await page.evaluate(() => navigator.clipboard.readText())) as { server: Record<string, unknown> };
  expect(copied.server).toMatchObject({ name: 'vaultwarden-mcp-broker', enabled: true, transport: 'stdio', mode: 'per-session', args: ['mcp'] });
  await expectVocabulary(page, 'Agent Hub: manual step');
});

test('settings: Agent Hub - states "not found", "connected", "entry out of date", "name taken"', async ({ page, request }) => {
  const states: [string, string, boolean][] = [
    ['not_installed', 'Not found', false],
    ['connected', 'Connected', false],
    ['stale', 'points to another file', true],
    ['foreign', 'is taken by another server', false],
  ];
  for (const [hubState, text, hasEntry] of states) {
    await scenario(request, { capabilities: { clients: true, wrap: false }, hub: hubState });
    await page.goto('about:blank'); // another window address: the page loads anew instead of only changing the hash
    await openWindow(page, '', '/settings');
    const hub = page.getByTestId('agent-agent-hub');
    await expect(hub).toContainText(text);
    await expect(hub.getByRole('button', { name: 'Copy configuration' })).toHaveCount(hasEntry ? 1 : 0);
    await expect(hub.getByRole('button', { name: /Connect|Repair connection|Disconnect/ })).toHaveCount(0);
    if (hubState === 'connected') await expect(hub).toContainText('The connection can only be removed in Agent Hub itself');
    await expectVocabulary(page, `Agent Hub: ${hubState}`);
  }
});
