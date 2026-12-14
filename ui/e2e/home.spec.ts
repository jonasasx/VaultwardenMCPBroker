import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, openWindow, PASSWORD, scenario, watchConsole, spaGo } from './helpers';

test('home: requests above the status, status on one line, one visually hidden h1, unlock in two actions', async ({ page, request }) => {
  const bad = watchConsole(page);
  await scenario(request, { expires_at: '2026-12-19T10:15:00Z', retention_days: 7 });
  await addApproval(request, { timeoutSec: 200 });
  await openWindow(page);
  await expect(page.getByRole('heading', { name: 'Vault unlocked until 19 December 2026' })).toBeVisible();
  // exactly one h1, and it is for screen readers
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Home');
  expect(await page.getByRole('heading', { level: 1 }).evaluate((el) => el.className)).toContain('sr-only');
  // order: "Waiting for your decision", then the status
  const pending = await page.locator('#pending-h').boundingBox();
  const state = await page.getByTestId('status-card').boundingBox();
  expect(pending && state && pending.y < state.y).toBeTruthy();
  // the status takes one line for the title and one line for the details
  await expect(page.getByTestId('status-card')).toContainText('user@example.com');
  await expect(page.getByTestId('status-card')).toContainText('2 agents connected');
  expect((await page.getByTestId('status-card').boundingBox())?.height ?? 999).toBeLessThan(140);

  await page.getByRole('button', { name: 'Lock now' }).click();
  await expect(page.getByRole('heading', { name: 'Vault password needed' })).toBeVisible();
  await expect(page.getByTestId('lock-reason')).toContainText('You locked the vault');

  // two actions: type the password and press Enter; at the end, the date until which the password is remembered
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  await expect(page.getByText(/Done: the vault is unlocked until \d{1,2} \S+ \d{4}\. After that, the broker will ask for the vault password again\./)).toBeVisible();
  expect(page.url()).not.toContain(PASSWORD);
  expect(bad).toEqual([]);
});

test('home: the period can only be shortened, there is nothing shorter than "Until I restart the computer"', async ({ page, request }) => {
  await scenario(request, { retention_days: 14, expires_at: '2026-12-26T10:00:00Z' });
  await openWindow(page);
  await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByRole('dialog').getByText('You can only shorten the period here')).toBeVisible();
  await page.getByLabel(/Remember the password for no longer than/).click();
  // nothing longer than the current period is in the list
  await expect(page.getByRole('option', { name: '30 days' })).toHaveCount(0);
  await expect(page.getByRole('option', { name: '14 days' })).toHaveCount(0);
  await page.getByRole('option', { name: '3 days' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  expect((await mockState(request)).calls.some((c) => c.method === 'PUT' && c.path === '/api/retention' && c.body.days === 3)).toBeTruthy();

  await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
  await page.getByLabel(/Remember the password for no longer than/).click();
  await page.getByRole('option', { name: 'Until I restart the computer' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByRole('heading', { name: 'Vault unlocked until the broker restarts' })).toBeVisible();
  await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
  await expect(page.getByText('The password is remembered only until the broker restarts')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByText('The password is remembered only until the broker restarts')).toHaveCount(0);
});

test('home: lock reasons by lock_reason', async ({ page, request }) => {
  const cases: [string, RegExp][] = [
    ['expired', /The password retention period has ended/],
    ['auth_failed', /did not accept the saved sign-in/],
    ['tampered', /found damaged and has been deleted/],
    ['idle', /after a long period of inactivity/],
    ['server_unreachable', /The vault server is unavailable right now/],
  ];
  for (const [reason, text] of cases) {
    await scenario(request, { locked: true, lock_reason: reason });
    await page.goto('/#token=good-token');
    await expect(page.getByTestId('lock-reason')).toContainText(text);
  }
  await scenario(request, { locked: true, restore_pending: true });
  await page.goto('/#token=good-token');
  await expect(page.getByRole('heading', { name: /Restoring access to the vault/ })).toBeVisible();
});

test('"Locked": what it means for the agent, the permanent indicator and "an agent stopped" (U-11)', async ({ page, request }) => {
  await scenario(request, { locked: true, lockedRefusals: true });
  await openWindow(page);
  await expect(page.getByRole('heading', { name: 'Vault password needed' })).toBeVisible();
  await expect(page.getByTestId('status-card')).toContainText('agents cannot use items, and their requests are declined');
  const stopped = page.getByTestId('agent-stopped');
  await expect(stopped).toBeVisible({ timeout: 8000 });
  await expect(stopped).toContainText('An agent stopped');
  await expect(stopped).toContainText('Claude Code could not get the password for “Tracker PAT”: the vault is locked.');
  await expect(stopped).toContainText('Enter the vault password, then ask the agent to try again.');
  // the indicator in the header is visible on every page
  for (const p of ['/log', '/permissions', '/settings']) {
    await spaGo(page, p);
    await expect(page.getByTestId('locked-indicator')).toBeVisible();
  }
  // no refusals in the last 10 minutes: there is no "an agent stopped" notice either
  await scenario(request, { locked: true });
  await page.goto('/#token=good-token');
  await expect(page.getByTestId('status-card')).toBeVisible();
  await page.waitForTimeout(600);
  await expect(page.getByTestId('agent-stopped')).toHaveCount(0);
  await expectVocabulary(page, 'locked');
});

test('the unlock form offers the default period from the settings', async ({ page, request }) => {
  await scenario(request, { locked: true, settings: { retention_days: 14, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0 } });
  await openWindow(page);
  await expect(page.getByLabel('How long not to ask for the password on this computer')).toContainText('14 days');
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  expect((await mockState(request)).calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ retention_days: 14 });
});

test('unlock form: period labels from the review, hints about a forgotten password and safe entry', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page);
  await expect(page.getByText('This is the password you use to sign in to the vault. The broker does not save it and does not pass it to agents')).toBeVisible();
  await expect(page.getByText(/The broker does not store the password\. It remembers an encrypted access key/)).toBeVisible();
  await expect(page.getByText(/choose a short period/)).toBeVisible();
  await page.getByLabel('How long not to ask for the password on this computer').click();
  for (const label of ['Until I restart the computer', '1 day', '3 days', '7 days (recommended)', '14 days', '30 days (fewer password prompts, less secure)']) {
    await expect(page.getByRole('option', { name: label })).toBeVisible();
  }
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Forgot the password?' }).click();
  await expect(page.getByText('The broker does not know the password and cannot recover it')).toBeVisible();
  await page.getByRole('button', { name: 'Why is it safe to enter the password here?' }).click();
  await expect(page.getByText('not reachable from the network')).toBeVisible();
});

test('view=unlock puts the cursor in the password field', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page, 'unlock');
  await expect(page.getByLabel('Vault password')).toBeFocused();
});

test('double-click protection: the lock request is sent once', async ({ page, request }) => {
  await scenario(request, { delays: { '/api/lock': 600 } });
  await openWindow(page);
  await page.getByRole('button', { name: 'Lock now' }).dblclick();
  await expect(page.getByRole('heading', { name: 'Vault password needed' })).toBeVisible();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/lock')).toHaveLength(1);
});

test('the "Protection weakened" label on the home page while the question or the binding is turned off', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByTestId('weakened')).toHaveCount(0);
  await scenario(request, { settings: { retention_days: 7, ask_on_first_use: false, bind_host: true, idle_lock_minutes: 0 } });
  await page.goto('/#token=good-token');
  const label = page.getByTestId('weakened');
  await expect(label).toContainText('Protection weakened');
  await expect(label).toContainText('the broker does not ask you when an agent uses an item for the first time');
  await label.getByRole('link', { name: 'Turn protection on in settings' }).click();
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
});

test('unlock: wrong password and the field is cleared; server unavailable; the password is not in the address', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 502, code: 'server_unreachable', message: 'The vault server is unavailable. Check the server address and the network' }],
  });
  await openWindow(page);
  const pw = page.getByLabel('Vault password');
  await pw.fill('wrong-password');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The vault server is unavailable. Check the server address and the network')).toBeVisible();
  await expect(pw).toHaveValue('');
  await pw.fill('wrong-password');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The vault password or the verification code is wrong')).toBeVisible();
  await expect(pw).toHaveValue('');
  await expect(pw).toBeFocused();
  // the error next to the field is marked for screen readers
  await pw.fill('');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Enter the vault password', { exact: true }).first()).toBeVisible();
  const st = await mockState(request);
  expect(JSON.stringify(st.calls.map((c) => c.path))).not.toContain('wrong-password');
});

test('unlock: an internal error gives a clear next step and "Copy details for support" without secrets (U-34)', async ({ page, request, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']).catch(() => undefined);
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 500, code: 'internal', message: 'Internal broker error. Repeat the action' }],
  });
  await openWindow(page);
  await page.getByLabel('Vault password').fill('secret-never-copied');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Internal broker error. Repeat the action')).toBeVisible();
  const copy = page.getByRole('button', { name: 'Copy details for support' });
  await expect(copy).toBeVisible();
  await copy.click();
  await expect(page.getByRole('button', { name: 'Details copied' })).toBeVisible();
  const text = await page.evaluate(() => navigator.clipboard.readText()).catch(() => '');
  if (text) {
    expect(text).toContain('Code: internal');
    expect(text).toContain('Request: POST /unlock');
    expect(text).not.toContain('secret-never-copied');
  }
});

test('unlock: attempt limit, the button waits for the given time', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 429, code: 'rate_limited', message: 'Too many password attempts. Wait 3 s and try again', headers: { 'retry-after': '3' } }],
  });
  await openWindow(page);
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByText('Too many password attempts')).toBeVisible();
  await expect(page.getByRole('button', { name: /Wait \d s/ })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Unlock', exact: true })).toBeEnabled({ timeout: 6000 });
});

test('the password can be shown and hidden', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page);
  const pw = page.getByLabel('Vault password');
  await pw.fill('abc');
  await page.getByRole('button', { name: 'Show password' }).click();
  await expect(pw).toHaveAttribute('type', 'text');
  await page.getByRole('button', { name: 'Hide password' }).click();
  await expect(pw).toHaveAttribute('type', 'password');
});
