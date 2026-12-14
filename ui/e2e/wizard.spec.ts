import { expect, test } from '@playwright/test';
import { CODE, expectVocabulary, mockState, openWindow, PASSWORD, scenario, watchConsole } from './helpers';

const FIRST_RUN = { locked: true, configured: false, server: '', email: '', lock_reason: 'not_unlocked' };

test('wizard: vault and password in one form, address check before the password, then agents and the "Check" block', async ({ page, request }) => {
  const bad = watchConsole(page);
  await scenario(request, FIRST_RUN);
  await openWindow(page);

  await expect(page.getByRole('heading', { name: 'Connect the broker', level: 1 })).toBeVisible();
  await expect(page).toHaveURL(/\/setup$/);
  expect(await page.evaluate(() => location.hash)).toBe('');
  // the vault and the password in one step, then the agents, then how requests are handled
  await expect(page.getByRole('list', { name: 'Setup steps' }).getByRole('listitem')).toHaveText(['1. Vault and password', '2. Agents', '3. Requests', '4. Updates']);
  await expect(page.getByRole('heading', { name: 'Sign in to the password vault' })).toBeVisible();

  // field errors in one form
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByText('Enter the vault address')).toBeVisible();
  await expect(page.getByText('Enter your email')).toBeVisible();
  await page.getByLabel('Vault address').fill('http://vault.example.com');
  await page.getByLabel('Account email').fill('user');
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByText('The server address must start with https://')).toBeVisible();
  await expect(page.getByText('The email address is not valid')).toBeVisible();

  // an empty password is not sent and the address is not checked
  await page.getByLabel('Vault address').fill('vault.example.com');
  await page.getByLabel('Account email').fill('user@example.com');
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByText('Enter the vault password', { exact: true })).toBeVisible();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/server/check')).toHaveLength(0);

  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByLabel('How long not to ask for the password on this computer').click();
  await page.getByRole('option', { name: '14 days' }).click();
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();

  // step 2: agents, no "soon"
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
  await expect(page.getByText('Soon')).toHaveCount(0);
  await expect(page.getByText('Connecting agents with a button will appear')).toHaveCount(0);
  const list = page.getByTestId('agent-list');
  await expect(list.getByText('Claude Code')).toBeVisible();
  await expect(list.getByText('Claude Code').locator('xpath=ancestor::li')).toContainText('Found, restart the agent');
  await expect(page.getByRole('button', { name: 'Connect', exact: true })).toHaveCount(0);
  // Agent Hub is connected by hand: no button, the status points to a manual step
  await expect(list.getByText('Agent Hub').locator('xpath=ancestor::li')).toContainText('Manual step needed');
  // the "Check" block
  const check = page.getByTestId('wizard-check');
  await expect(check).toContainText('Check that everything works');
  await expect(check).toContainText('Restart the agent');
  await expect(check).toContainText('click “Allow once”');
  await expect(page.getByText(/Done: the vault is unlocked until/)).toBeVisible();

  const st = await mockState(request);
  // the address is checked before the password: check first, then unlock; the password did not go to the check
  const paths = st.calls.map((c) => c.path);
  expect(paths.indexOf('/api/server/check')).toBeGreaterThanOrEqual(0);
  expect(paths.indexOf('/api/server/check')).toBeLessThan(paths.indexOf('/api/unlock'));
  expect(JSON.stringify(st.calls.find((c) => c.path === '/api/server/check')?.body)).not.toContain(PASSWORD);
  expect(st.calls.find((c) => c.path === '/api/server/check')?.body).toEqual({ server: 'https://vault.example.com' });
  expect(st.calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ server: 'https://vault.example.com', email: 'user@example.com', retention_days: 14 });
  await expectVocabulary(page, 'wizard, step 2');

  // step 3: how requests are handled; "Ask me" is preselected and nothing is sent for it
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByTestId('wizard-step-3')).toContainText('How should requests be handled?');
  await expect(page.getByRole('radio', { name: 'Ask me for every request' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('radio', { name: 'Never ask me' })).toHaveAttribute('aria-checked', 'false');
  await expectVocabulary(page, 'wizard, step 3');
  await page.getByRole('button', { name: 'Continue' }).click();
  // step 4: updates; "Only notify" is preselected and is written
  await expect(page.getByTestId('wizard-step-4')).toContainText('How should updates be handled?');
  await expect(page.getByRole('radio', { name: 'Only notify' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('radio', { name: 'Install automatically' })).toHaveAttribute('aria-checked', 'false');
  await expect(page.getByTestId('wizard-updates-hint')).toContainText('Recommended');
  await expectVocabulary(page, 'wizard, step 4');
  await page.getByRole('button', { name: 'Go to the home page' }).click();
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  expect((await mockState(request)).settings).toMatchObject({ approval_mode: 'ask', update_policy: 'notify' });
  expect(bad).toEqual([]);
});

test('wizard: "Never ask me" shows the risk, takes a duration, and turns the unattended mode on after the confirmation of the system', async ({ page, request }) => {
  await scenario(request, { locked: false, configured: true });
  await openWindow(page, '', '/setup');
  await expect(page.getByTestId('wizard-step-2')).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('radio', { name: 'Never ask me' }).click();
  const never = page.getByTestId('wizard-never');
  await expect(never).toContainText('prompt injection');
  await never.getByRole('radio', { name: '7 days' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('Turn on unattended mode?');
  await dlg.getByRole('button', { name: 'Turn on unattended mode' }).click();
  // the next step: updates
  await expect(page.getByTestId('wizard-step-4')).toBeVisible();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ approval_mode: 'allow_all' });
  const put = st.calls.find((c) => c.method === 'PUT' && c.body.approval_mode === 'allow_all')?.body;
  expect(put).toEqual({ approval_mode: 'allow_all', allow_all_for: '7d' });
  await page.getByRole('button', { name: 'Go to the home page' }).click();
  await expect(page.getByTestId('unattended-banner')).toBeVisible();
});

test('wizard: "Install automatically" is a weakening: the risk dialog, then the confirmation; "Only notify" is the default', async ({ page, request }) => {
  await scenario(request, { locked: false, configured: true });
  await openWindow(page, '', '/setup');
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('radio', { name: 'Install automatically' }).click();
  await expect(page.getByTestId('wizard-updates-hint')).toContainText('code you have not seen runs next to your vault');
  await page.getByRole('button', { name: 'Go to the home page' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('Install updates automatically?');
  // "Only notify me" changes nothing
  await dlg.getByRole('button', { name: 'Only notify' }).click();
  await expect(dlg).toHaveCount(0);
  expect((await mockState(request)).settings).toMatchObject({ update_policy: 'notify' });
  await page.getByRole('button', { name: 'Go to the home page' }).click();
  await dlg.getByRole('button', { name: 'Install automatically' }).click();
  await expect(page.getByRole('heading', { name: /Vault unlocked until/ })).toBeVisible();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ update_policy: 'auto' });
  expect(st.calls.find((c) => c.method === 'PUT' && c.body.update_policy === 'auto')?.body).toEqual({ update_policy: 'auto' });
});

test('wizard: when the product default is unattended, the step preselects it and says so', async ({ page, request }) => {
  await scenario(request, { locked: false, configured: true, approvalDefault: 'allow_all' });
  await openWindow(page, '', '/setup');
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('radio', { name: 'Never ask me' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByTestId('wizard-step-3')).toContainText('Unattended mode is preselected');
});

test('wizard: the address is prefilled from the administrator policy, the "Where do I find it?" hint', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } });
  await openWindow(page);
  await expect(page.getByLabel('Vault address')).toHaveValue('https://vault.example.com');
  await expect(page.getByText('The address was suggested by your administrator')).toBeVisible();
  await page.getByRole('button', { name: 'Where do I find it?' }).click();
  await expect(page.getByText('Your administrator gave you the address of the password vault')).toBeVisible();
  // if no address is set, the field is empty
  await scenario(request, FIRST_RUN);
  await page.goto('/#token=good-token');
  await expect(page.getByLabel('Vault address')).toHaveValue('');
});

test('wizard: an unreachable address and an address that does not look like a vault stop before the password is sent', async ({ page, request }) => {
  await scenario(request, FIRST_RUN);
  await openWindow(page);
  await page.getByLabel('Vault address').fill('https://down.example.com');
  await page.getByLabel('Account email').fill('user@example.com');
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByTestId('server-check')).toContainText('The server does not respond. Check the address and the network connection');
  await expect(page.getByLabel('Vault address')).toBeFocused();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);

  await page.getByLabel('Vault address').fill('https://weird.example.com');
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByTestId('server-check')).toContainText('The server responds but does not look like a password vault');
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Continue anyway' }).click();
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
});

test('wizard: changing the saved address needs confirmation, the password is not sent before it', async ({ page, request }) => {
  await scenario(request, { locked: true, configured: true, server: 'https://vault.example.com', email: 'user@example.com' });
  await openWindow(page, '', '/setup');
  await expect(page.getByLabel('Vault address')).toHaveValue('https://vault.example.com');
  await page.getByLabel('Vault address').fill('https://other.example.com');
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('You are changing the vault address: the vault password will go to “https://other.example.com” instead of “https://vault.example.com”');
  await expect(page.getByRole('button', { name: 'Cancel' })).toBeFocused();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(dlg).toHaveCount(0);
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await page.getByRole('button', { name: 'Send the password to the new address' }).click();
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
  expect((await mockState(request)).calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ server: 'https://other.example.com', confirm_server_change: true });
});

test('wizard: connecting agents with buttons when the daemon supports it', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, capabilities: { clients: true, wrap: false } });
  await openWindow(page);
  await page.getByLabel('Vault address').fill('https://vault.example.com');
  await page.getByLabel('Account email').fill('user@example.com');
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
  // two agents are found: each has a button and an honest status; the missing one has no button
  await expect(page.getByRole('button', { name: 'Connect', exact: true })).toHaveCount(2);
  await expect(page.getByTestId('agent-claude-code')).toContainText('Found, not connected');
  await page.getByTestId('agent-list').getByRole('listitem').filter({ hasText: 'Claude Code' }).getByRole('button', { name: 'Connect', exact: true }).click();
  const claude = page.getByTestId('agent-claude-code');
  await expect(claude.getByText('Connected', { exact: true })).toBeVisible();
  await expect(claude).toContainText('Claude Code connected. Restart the agent');
  await expect(claude.getByRole('button', { name: 'Disconnect' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Connect', exact: true })).toHaveCount(1);
  await expect(page.getByTestId('agent-qwen-code')).toContainText('Not found');
  const hub = page.getByTestId('agent-agent-hub');
  await expect(hub).toContainText('Manual step needed');
  await expect(hub).toContainText('confirm the addition in Agent Hub itself');
  await expect(hub).toContainText('"mode": "per-session"');
  await expect(hub.getByRole('button', { name: 'Connect', exact: true })).toHaveCount(0);
  await claude.getByRole('button', { name: 'Disconnect' }).click();
  await expect(claude.getByRole('button', { name: 'Connect', exact: true })).toBeVisible();
});

test('2FA in the wizard: why a code is asked, a wrong code and a retry, "Back to password"', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, twofactor: { providers: ['authenticator'], code: CODE } });
  await openWindow(page);
  await page.getByLabel('Vault address').fill('https://vault.example.com');
  await page.getByLabel('Account email').fill('user@example.com');
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();

  await expect(page.getByRole('heading', { name: 'Verification code' })).toBeVisible();
  await expect(page.getByText('The vault asks you to confirm a second time that it is you. This protects your account, not the broker.')).toBeVisible();
  await expect(page.getByText('Open the authenticator app')).toBeVisible();
  await expect(page.getByLabel('Code', { exact: true })).toBeFocused();
  await expect(page.getByLabel('Vault password')).toHaveCount(0);

  await page.getByLabel('Code', { exact: true }).fill('abc');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The code contains digits only')).toBeVisible();
  await page.getByLabel('Code', { exact: true }).fill('000000');
  await page.keyboard.press('Enter');
  await expect(page.getByText('The code did not match. Enter the code again. Attempt 2 of 3.')).toBeVisible();
  await expect(page.getByLabel('Code', { exact: true })).toHaveValue('');

  // "Back" leads to the password
  await page.getByRole('button', { name: 'Back to password' }).click();
  await expect(page.getByLabel('Vault password')).toBeVisible();
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in to the vault' }).click();
  await page.getByLabel('Code', { exact: true }).fill(CODE);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();

  const st = await mockState(request);
  expect(st.calls.filter((c) => c.path === '/api/unlock' && 'password' in c.body)).toHaveLength(2);
  expect(st.calls.filter((c) => c.path === '/api/unlock' && !('password' in c.body))).toHaveLength(2);
});

test('2FA: the method is chosen with arrows, every radio has aria-checked, code by email, three wrong codes return to the password', async ({ page, request }) => {
  await scenario(request, { locked: true, twofactor: { providers: ['authenticator', 'email'], code: CODE } });
  await openWindow(page);
  await page.getByLabel('Vault password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Unlock' }).click();
  const group = page.getByRole('radiogroup', { name: 'Verification method' });
  await expect(group).toBeVisible();
  const radios = group.getByRole('radio');
  await expect(radios).toHaveCount(2);
  for (let i = 0; i < 2; i += 1) expect(['true', 'false']).toContain(await radios.nth(i).getAttribute('aria-checked'));
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'true');
  // only the selected one is in the Tab order
  await expect(radios.nth(0)).toHaveAttribute('tabindex', '0');
  await expect(radios.nth(1)).toHaveAttribute('tabindex', '-1');
  await radios.nth(0).focus();
  await page.keyboard.press('ArrowRight');
  await expect(radios.nth(1)).toBeFocused();
  await expect(radios.nth(1)).toHaveAttribute('aria-checked', 'true');
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'false');
  await expect(radios.nth(1)).toHaveText('Code by email');
  await page.keyboard.press('ArrowLeft');
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('ArrowDown');
  await expect(radios.nth(1)).toHaveAttribute('aria-checked', 'true');

  await page.getByRole('button', { name: 'Send code by email' }).click();
  await expect(page.getByText('Code sent. Check your email.')).toBeVisible();
  expect((await mockState(request)).emailSent).toBe(1);

  for (const n of [2, 3]) {
    await page.getByLabel('Code', { exact: true }).fill('111111');
    await page.keyboard.press('Enter');
    await expect(page.getByText(new RegExp(`Attempt ${n} of 3`))).toBeVisible();
  }
  await page.getByLabel('Code', { exact: true }).fill('111111');
  await page.keyboard.press('Enter');
  // after the third failure the password again and a clear message
  await expect(page.getByLabel('Vault password')).toBeVisible();
  await expect(page.getByText('The code was wrong three times. Enter the vault password again, and the broker will request a new code.')).toBeVisible();
  await expectVocabulary(page, '2FA');
});
