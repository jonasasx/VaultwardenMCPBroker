import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, openWindow, scenario, spaGo } from './helpers';

const BANNER = 'Unattended mode is on: agents get secrets without asking you';

test('unattended mode: the card, the risk dialog, the banner on every page, one click back', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  const card = page.getByTestId('unattended-card');
  await expect(card).toContainText('Unattended mode');
  await expect(page.getByTestId('unattended-state')).toHaveAttribute('data-mode', 'ask');
  await expect(card).toContainText('prompt injection');
  await expect(page.getByTestId('unattended-banner')).toHaveCount(0);

  // the duration, then the risk dialog; the confirmation itself is the question of the operating system on the screen of the computer
  await card.getByRole('radio', { name: '24 hours' }).click();
  await card.getByRole('button', { name: 'Turn on unattended mode…' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('Turn on unattended mode?');
  await expect(dlg).toContainText('prompt injection');
  // the default is the trusted same-user model: the dialog says what it costs and promises no question of the system
  await expect(dlg.getByTestId('risk-verify-note')).toHaveCount(0);
  const confirm = dlg.getByRole('button', { name: 'Turn on unattended mode' });
  await expect(confirm).toBeEnabled();
  // Esc or "Keep asking me" changes nothing
  await dlg.getByRole('button', { name: 'Keep asking me' }).click();
  await expect(dlg).toHaveCount(0);
  expect((await mockState(request)).settings).toMatchObject({ approval_mode: 'ask' });

  await card.getByRole('button', { name: 'Turn on unattended mode…' }).click();
  await confirm.click();

  // the banner is on, the card says so, the request carried the duration and no code: nothing the page sends answers for the person
  const banner = page.getByTestId('unattended-banner');
  await expect(banner).toContainText(BANNER);
  await expect(page.getByTestId('unattended-until')).toContainText(/^Until .*\.$/);
  await expect(page.getByTestId('unattended-state')).toHaveAttribute('data-mode', 'allow_all');
  await expect(page.getByTestId('unattended-ends')).toContainText('It ends');
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ approval_mode: 'allow_all' });
  expect(st.settings.allow_all_until).toEqual(expect.any(String));
  const put = st.calls.find((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.approval_mode === 'allow_all')?.body;
  expect(put).toMatchObject({ allow_all_for: '24h' });
  expect(put).not.toHaveProperty('confirm_code');
  expect(put).not.toHaveProperty('verify');
  expect(st.calls.filter((c) => c.path === '/api/settings/confirm')).toHaveLength(0);

  // every page carries the banner
  for (const path of ['/', '/log', '/permissions', '/settings']) {
    await spaGo(page, path);
    await expect(banner).toContainText(BANNER);
  }

  // one click: the questions are back, no code
  await banner.getByRole('button', { name: 'Turn questions back on' }).click();
  await expect(banner).toHaveCount(0);
  const after = await mockState(request);
  expect(after.settings).toMatchObject({ approval_mode: 'ask', allow_all_until: null });
  const back = after.calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.approval_mode === 'ask');
  expect(back).toHaveLength(1);
  expect(back[0]?.body).toEqual({ approval_mode: 'ask' });
});

test('unattended mode: a mode without an end and one with an end read differently; the card turns it off', async ({ page, request }) => {
  await scenario(request, { settings: { approval_mode: 'allow_all', allow_all_until: null } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('unattended-until')).toHaveText('Until you turn it off.');
  await expect(page.getByTestId('unattended-ends')).toHaveText('It stays on until you turn it off.');
  await expectVocabulary(page, 'settings with the unattended mode on');
  await page.getByRole('button', { name: 'Turn questions back on' }).last().click();
  await expect(page.getByTestId('unattended-banner')).toHaveCount(0);
  await expect(page.getByTestId('unattended-state')).toHaveAttribute('data-mode', 'ask');
  await expect(page.getByText('Questions are back on.')).toBeVisible();
  expect((await mockState(request)).settings).toMatchObject({ approval_mode: 'ask' });

  // a timed mode that has run out is not shown: the daemon reports `ask`
  await scenario(request, { settings: { approval_mode: 'allow_all', allow_all_until: new Date(Date.now() - 60_000).toISOString() } });
  await openWindow(page, '', '/');
  await expect(page.getByTestId('status-card')).toBeVisible();
  await expect(page.getByTestId('unattended-banner')).toHaveCount(0);

  // a timed mode that is running names its end
  await scenario(request, { settings: { approval_mode: 'allow_all', allow_all_until: new Date(Date.now() + 3_600_000).toISOString() } });
  await openWindow(page, '', '/');
  await expect(page.getByTestId('unattended-until')).toContainText('Until');
  await expect(page.getByTestId('unattended-until')).not.toContainText('turn it off');
});

test('unattended mode: waiting requests are answered when it comes on', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, {});
  await openWindow(page, '', '/settings');
  expect((await mockState(request)).approvals).toBe(1);
  const card = page.getByTestId('unattended-card');
  await card.getByRole('button', { name: 'Turn on unattended mode…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn on unattended mode' }).click();
  await expect(page.getByTestId('unattended-banner')).toBeVisible();
  expect((await mockState(request)).approvals).toBe(0);
});

test('unattended mode: a window that an agent opened cannot turn it on', async ({ page, request }) => {
  await scenario(request, { verification: 'system', windowOpenedByAgent: 'claude-code' });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('unattended-card').getByRole('button', { name: 'Turn on unattended mode…' })).toBeDisabled();
});

test('unattended mode: the banner and the card pass the accessibility check', async ({ page, request }) => {
  await scenario(request, { settings: { approval_mode: 'allow_all', allow_all_until: new Date(Date.now() + 86_400_000).toISOString() } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('unattended-banner')).toBeVisible();
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
  expect(res.violations.map((v) => `${v.id}: ${v.nodes[0]?.html}`)).toEqual([]);
});
