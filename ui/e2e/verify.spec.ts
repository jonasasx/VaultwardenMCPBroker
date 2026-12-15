import { expect, test } from '@playwright/test';
import { addApproval, CONFIRM_CODE, expectVocabulary, mockState, openWindow, scenario } from './helpers';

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
