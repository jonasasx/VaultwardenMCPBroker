import { expect, test } from '@playwright/test';
import { addApproval, CONFIRM_CODE, expectVocabulary, mockState, openWindow, scenario, spaGo } from './helpers';

// The verification of the person (docs/user-verification.md): the operating system asks him on the screen of the computer before the protection is
// weakened or an agent is let in. The mock daemon plays the three ways: `verification: 'system'` (the system asks, the mock answers yes, no, or
// nothing in time), `'challenge'` (a dialog on the screen shows CONFIRM_CODE; the page never gets it) and `'unavailable'`.

const BIND = 'Bind to the address of the item';

test('system mode: the window waits for the operating system and says so; nothing the page sends stands in for the person', async ({ page, request }) => {
  await scenario(request, { verification: 'system', verifyDelayMs: 1800 });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  const waiting = page.getByTestId('verify-waiting');
  await expect(waiting).toContainText('The system is asking you to confirm');
  await expect(page.getByRole('dialog', { name: 'Confirm on this computer' })).toBeVisible();
  await expectVocabulary(page, 'the waiting dialog');
  await expect(page.getByRole('switch', { name: BIND })).not.toBeChecked({ timeout: 10_000 });
  await expect(waiting).toHaveCount(0);
  const put = (await mockState(request)).calls.find((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.bind_host === false)?.body;
  expect(put).toEqual({ bind_host: false });
});

test('system mode: the person declines on the screen, the setting stays and the text says what happened', async ({ page, request }) => {
  await scenario(request, { verification: 'system', verifyOutcome: 'denied' });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  const dlg = page.getByRole('dialog');
  await dlg.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(dlg).toContainText('The confirmation was declined. Nothing was changed.');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('switch', { name: BIND })).toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });
});

test('system mode: nobody answers in time', async ({ page, request }) => {
  await scenario(request, { verification: 'system', verifyOutcome: 'timeout' });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(page.getByRole('dialog')).toContainText('Nobody confirmed in time. Nothing was changed.');
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });
});

test('challenge mode: the code is on the screen of the computer, the person types it, a wrong code costs a try', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  const risk = page.getByRole('dialog', { name: "Turn off binding to the item's address?" });
  await expect(risk.getByTestId('risk-verify-note')).toContainText('a dialog with a code opens on the screen of this computer');
  await risk.getByRole('button', { name: 'Turn off anyway' }).click();

  // the window asks for the code; it does not show one, and the code is nowhere in the page
  const dlg = page.getByTestId('verify-code-dialog');
  await expect(dlg).toContainText('A dialog with a code is open on the screen of this computer');
  expect(await page.content()).not.toContain(CONFIRM_CODE);
  expect(await page.evaluate(() => document.body.innerText)).not.toContain('482');
  await dlg.getByLabel('Code from the dialog').fill('111 111');
  await dlg.getByRole('button', { name: 'Confirm' }).click();
  await expect(dlg).toContainText('The code is wrong. Tries left: 2.');
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });

  await dlg.getByLabel('Code from the dialog').fill(CONFIRM_CODE);
  await dlg.getByRole('button', { name: 'Confirm' }).click();
  await expect(page.getByRole('switch', { name: BIND })).not.toBeChecked();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ bind_host: false });
  const puts = st.calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.bind_host === false);
  // the first request had no proof, the repeated ones carry the challenge id and what was typed
  expect(puts[0]?.body).toEqual({ bind_host: false });
  expect(puts.at(-1)?.body).toMatchObject({ bind_host: false, verify: { code: CONFIRM_CODE } });
});

test('challenge mode: cancelling the code dialog changes nothing', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  const dlg = page.getByTestId('verify-code-dialog');
  await expect(dlg).toBeVisible();
  await dlg.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByRole('dialog', { name: "Turn off binding to the item's address?" })).toContainText('Not confirmed. Nothing was changed.');
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });
});

test('challenge mode: three wrong codes void the challenge', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: BIND }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  const dlg = page.getByTestId('verify-code-dialog');
  for (const left of [2, 1]) {
    await dlg.getByLabel('Code from the dialog').fill('000001');
    await dlg.getByRole('button', { name: 'Confirm' }).click();
    await expect(dlg).toContainText(`Tries left: ${left}.`);
  }
  await dlg.getByLabel('Code from the dialog').fill('000001');
  await dlg.getByRole('button', { name: 'Confirm' }).click();
  await expect(page.getByRole('dialog', { name: "Turn off binding to the item's address?" })).toContainText('The confirmation has expired or was used. Start the action again.');
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });
});

test('no way to ask: the settings page and the dialog say so, and the change is refused', async ({ page, request }) => {
  await scenario(request, { verification: 'unavailable' });
  await openWindow(page, '', '/settings');
  await expect(page.getByText('This computer cannot ask you on its screen, so changes that weaken the protection and answers that let an agent in are refused here.')).toBeVisible();
  await page.getByRole('switch', { name: BIND }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('the broker will refuse this change');
  await dlg.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(dlg).toContainText('This needs your confirmation on the screen of this computer');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('switch', { name: BIND })).toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ bind_host: true });
});

test('a request of an agent: "Allow once" needs the person on the screen where the machine can ask', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await addApproval(request, {});
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await card.getByRole('button', { name: 'Allow once' }).click();
  const dlg = page.getByTestId('verify-code-dialog');
  await expect(dlg).toBeVisible();
  await dlg.getByLabel('Code from the dialog').fill(CONFIRM_CODE);
  await dlg.getByRole('button', { name: 'Confirm' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(0);
  const answer = (await mockState(request)).calls.filter((c) => c.method === 'POST' && c.path.startsWith('/api/approvals/'));
  expect(answer[0]?.body).toEqual({ decision: 'allow_once' });
  expect(answer.at(-1)?.body).toMatchObject({ decision: 'allow_once', verify: { code: CONFIRM_CODE } });
});

test('a request of an agent: "Deny" asks nothing', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await addApproval(request, {});
  await openWindow(page);
  await page.getByTestId('approval-card').getByRole('button', { name: 'Deny' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(0);
  expect((await mockState(request)).calls.filter((c) => c.path.startsWith('/api/approvals/') && c.method === 'POST')).toHaveLength(1);
});

test('a machine that cannot ask refuses the answer that lets an agent in; "Deny" still works', async ({ page, request }) => {
  await scenario(request, { verification: 'unavailable' });
  await addApproval(request, {});
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await card.getByRole('button', { name: 'Allow once' }).click();
  await expect(card).toContainText('This needs your confirmation on the screen of this computer');
  await expect(card).toHaveCount(1);
  await card.getByRole('button', { name: 'Deny' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(0);
});

// ---- the default is the trusted same-user model: the strict mode (settings.user_verification) is opt-in ----

const VERIFY_CARD = 'user-verification-card';
const SWITCH = 'Ask me on the screen';
const NO_ASK = 'This computer cannot ask you on its screen';

test('default off: unattended mode, binding off and an approval need no dialog and no "cannot ask" error', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, {});
  await openWindow(page, '', '/');
  // an approval is answered at once, no verification dialog
  await page.getByTestId('approval-card').getByRole('button', { name: 'Allow once' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(0);
  await expect(page.getByTestId('verify-waiting')).toHaveCount(0);
  await expect(page.getByTestId('verify-code-dialog')).toHaveCount(0);

  await spaGo(page, '/settings');
  await expect(page.getByText(NO_ASK)).toHaveCount(0);
  await expect(page.getByRole('switch', { name: SWITCH })).not.toBeChecked();
  // a weakening: the risk dialog explains the cost, promises no question of the system, and the change goes through
  await page.getByRole('switch', { name: BIND }).click();
  const risk = page.getByRole('dialog');
  await expect(risk.getByTestId('risk-verify-note')).toHaveCount(0);
  await expect(risk.getByText('cannot ask')).toHaveCount(0);
  await risk.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(page.getByRole('switch', { name: BIND })).not.toBeChecked();
  await expect(page.getByTestId('verify-waiting')).toHaveCount(0);

  const card = page.getByTestId('unattended-card');
  await card.getByRole('button', { name: 'Turn on unattended mode…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn on unattended mode' }).click();
  await expect(page.getByTestId('unattended-banner')).toBeVisible();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ bind_host: false, approval_mode: 'allow_all', user_verification: 'off' });
  expect(st.calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings').every((c) => !('verify' in c.body))).toBe(true);
});

test('default off: a window opened by an agent is not treated differently', async ({ page, request }) => {
  await scenario(request, { windowOpenedByAgent: 'claude-code' });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('agent-window-banner')).toHaveCount(0);
  await expect(page.getByRole('switch', { name: BIND })).toBeEnabled();
});

test('strict mode: turning it on needs nothing, turning it off is a weakening that the system confirms', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  const card = page.getByTestId(VERIFY_CARD);
  await expect(card).toContainText('Confirmation by the operating system');
  await expect(card).toContainText('optional hardening');
  await card.getByRole('switch', { name: SWITCH }).click();
  await expect(card.getByRole('switch', { name: SWITCH })).toBeChecked();
  await expect(page.getByText('Confirmation by the system is on.')).toBeVisible();
  let st = await mockState(request);
  expect(st.settings).toMatchObject({ user_verification: 'ask' });
  const on = st.calls.find((c) => c.method === 'PUT' && c.body.user_verification === 'ask');
  expect(on?.body).toEqual({ user_verification: 'ask' });

  // from now on the dialogs of the weakenings carry the note of the system
  await page.getByRole('switch', { name: BIND }).click();
  await expect(page.getByRole('dialog').getByTestId('risk-verify-note')).toContainText('the system asks you once more');
  await page.keyboard.press('Escape');

  // turning it off: the risk dialog, then the question of the system (the mock answers yes)
  await card.getByRole('switch', { name: SWITCH }).click();
  const dlg = page.getByRole('dialog', { name: 'Turn off confirmation by the system?' });
  await expect(dlg.getByTestId('risk-verify-note')).toBeVisible();
  await dlg.getByRole('button', { name: 'Keep it on' }).click();
  await expect(card.getByRole('switch', { name: SWITCH })).toBeChecked();
  await card.getByRole('switch', { name: SWITCH }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(card.getByRole('switch', { name: SWITCH })).not.toBeChecked();
  await expect(page.getByText('Confirmation by the system is off.')).toBeVisible();
  st = await mockState(request);
  expect(st.settings).toMatchObject({ user_verification: 'off' });
});

test('strict mode: turning it off with a code dialog needs the code', async ({ page, request }) => {
  await scenario(request, { verification: 'challenge' });
  await openWindow(page, '', '/settings');
  const card = page.getByTestId(VERIFY_CARD);
  await expect(card.getByRole('switch', { name: SWITCH })).toBeChecked();
  await card.getByRole('switch', { name: SWITCH }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
  const code = page.getByTestId('verify-code-dialog');
  await code.getByLabel('Code from the dialog').fill(CONFIRM_CODE);
  await code.getByRole('button', { name: 'Confirm' }).click();
  await expect(card.getByRole('switch', { name: SWITCH })).not.toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ user_verification: 'off' });
});

test('strict mode: a declined question keeps it on', async ({ page, request }) => {
  await scenario(request, { verification: 'system', verifyOutcome: 'denied' });
  await openWindow(page, '', '/settings');
  await page.getByTestId(VERIFY_CARD).getByRole('switch', { name: SWITCH }).click();
  const dlg = page.getByRole('dialog');
  await dlg.getByRole('button', { name: 'Turn off anyway' }).click();
  await expect(dlg).toContainText('The confirmation was declined. Nothing was changed.');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId(VERIFY_CARD).getByRole('switch', { name: SWITCH })).toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ user_verification: 'ask' });
});

test('strict mode pinned by the administrator: the switch is disabled and the notice says why', async ({ page, request }) => {
  await scenario(request, { verification: 'system', verifyPinned: true });
  await openWindow(page, '', '/settings');
  const card = page.getByTestId(VERIFY_CARD);
  await expect(card.getByRole('switch', { name: SWITCH })).toBeChecked();
  await expect(card.getByRole('switch', { name: SWITCH })).toBeDisabled();
  await expect(card).toContainText('Your administrator requires this confirmation, so it cannot be turned off here.');
  await expectVocabulary(page, 'settings with the pinned confirmation');
});

test('unattended mode: "Until I turn it off" is selectable, 1 hour stays the preselected duration', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  const card = page.getByTestId('unattended-card');
  await expect(card.getByRole('radio', { name: '1 hour' })).toHaveAttribute('aria-checked', 'true');
  await card.getByRole('radio', { name: 'Until I turn it off' }).click();
  await expect(card.getByRole('radio', { name: 'Until I turn it off' })).toHaveAttribute('aria-checked', 'true');
  await card.getByRole('button', { name: 'Turn on unattended mode…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn on unattended mode' }).click();
  await expect(page.getByTestId('unattended-ends')).toHaveText('It stays on until you turn it off.');
  const st = await mockState(request);
  expect(st.calls.find((c) => c.method === 'PUT' && c.body.approval_mode === 'allow_all')?.body).toMatchObject({ allow_all_for: 'forever' });
  expect(st.settings.allow_all_until).toBeNull();
});
