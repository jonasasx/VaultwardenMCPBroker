import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, noHorizontalScroll, openWindow, scenario } from './helpers';

// The "Updates" section in settings and the banner on the home page. Mock: ui/mock/server.mjs, scenario field `update`.
const CAPS = { updates: true };
const AVAILABLE = { state: 'available', latest: '0.2.0', notes: 'Fixes and a signed update.', checkedAt: '2026-12-13T10:00:00Z' };

test('the section is visible only when the daemon can update', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Password and protection', { exact: true })).toBeVisible();
  await expect(page.getByText('Updates', { exact: true })).toHaveCount(0);
});

test('section: version, status, update method, vocabulary words', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, version: '0.1.1' });
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Updates', { exact: true })).toBeVisible();
  await expect(page.getByTestId('update-current')).toHaveText('0.1.1');
  await expect(page.getByTestId('update-status')).toContainText('You have the latest version');
  await expect(page.getByRole('radio', { name: 'Install automatically' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('button', { name: 'Update now' })).toHaveCount(0);
  await expectVocabulary(page, 'settings: updates');
  await noHorizontalScroll(page);
});

test('"Check now": finds a new version and shows the notes', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { onCheck: AVAILABLE } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('update-status')).toContainText('You have the latest version');
  await page.getByRole('button', { name: 'Check now' }).click();
  await expect(page.getByTestId('update-status')).toContainText('Version 0.2.0 is available');
  await expect(page.getByTestId('update-notes')).toContainText('Fixes');
  await expect(page.getByRole('button', { name: 'Update now' })).toBeEnabled();
  expect((await mockState(request)).calls.some((c) => c.method === 'POST' && c.path === '/api/update/check')).toBe(true);
});

test('check error: a clear text, the button stays for a retry', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { checkFails: true } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Check now' }).click();
  await expect(page.getByText('the release server does not respond')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Check now' })).toBeEnabled();
});

test('the "error" state from the daemon is shown with the reason text', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { state: 'error', error: 'The signature of the version list is not confirmed: the update was not installed.' } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('update-status')).toContainText('Could not check for updates');
  await expect(page.getByText('The signature of the version list is not confirmed')).toBeVisible();
});

test('the update method is saved in settings', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS });
  await openWindow(page, '', '/settings');
  await page.getByRole('radio', { name: 'Only notify' }).click();
  await expect(page.getByRole('radio', { name: 'Only notify' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByText('Update method saved.')).toBeVisible();
  const st = await mockState(request);
  expect(st.calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings').at(-1)?.body).toEqual({ update_policy: 'notify' });
  expect(st.settings.update_policy).toBe('notify');
  await expect(page.getByTestId('update-policy-help')).toContainText('Required updates are installed automatically');
});

test('"Update now": the update runs, then the result and the new version', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, applyMs: 1500 } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Update now' }).click();
  await expect(page.getByTestId('update-status')).toContainText('Updating to version 0.2.0');
  await expect(page.getByTestId('update-status')).toContainText('You have the latest version', { timeout: 10_000 });
  await expect(page.getByTestId('update-last')).toContainText('updated from version 0.1.0 to 0.2.0');
  await expect(page.getByTestId('update-current')).toHaveText('0.2.0');
  const apply = (await mockState(request)).calls.find((c) => c.path === '/api/update/apply');
  expect(apply?.body).toEqual({ allow_lock: false });
});

test('rollback after a failed update: the message and the previous version', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, applyMs: 500, applyOutcome: 'rolled_back' } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Update now' }).click();
  await expect(page.getByTestId('update-last')).toContainText('version 0.1.0 was restored', { timeout: 10_000 });
  await expect(page.getByTestId('update-current')).toHaveText('0.1.0');
});

test('password only in memory: the update asks for consent to lock', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, memory_only: true, update: { ...AVAILABLE, applyMs: 500 } });
  await openWindow(page, '', '/settings');
  await expect(page.getByText('is kept only in the memory of the broker').first()).toBeVisible();
  await page.getByRole('button', { name: 'Update now' }).click();
  const dialog = page.getByRole('dialog', { name: 'The vault will lock' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  expect((await mockState(request)).calls.some((c) => c.path === '/api/update/apply')).toBe(false);
  await page.getByRole('button', { name: 'Update now' }).click();
  await page.getByRole('dialog', { name: 'The vault will lock' }).getByRole('button', { name: 'Update and lock' }).click();
  await expect(page.getByTestId('update-last')).toBeVisible({ timeout: 10_000 });
  const applies = (await mockState(request)).calls.filter((c) => c.path === '/api/update/apply');
  expect(applies.at(-1)?.body).toEqual({ allow_lock: true });
});

test('there are unanswered requests: the button is disabled, the reason is stated', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE });
  await addApproval(request, { item: 'Tracker PAT', timeoutSec: 120 });
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('button', { name: 'Update now' })).toBeDisabled();
  await expect(page.getByText('Agents are waiting for your answer').first()).toBeVisible();
});

test('required update: a banner on the home page with a link to settings', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, forced: true } });
  await openWindow(page);
  const banner = page.getByTestId('update-banner');
  await expect(banner).toContainText('Version 0.2.0 is out');
  await expect(banner).toContainText('required');
  await banner.getByRole('link', { name: 'Open settings' }).click();
  await expect(page.getByTestId('update-status')).toContainText('required');
});

test('home banner: "Only notify" shows it, "Install automatically" does not', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE, settings: { update_policy: 'notify' } });
  await openWindow(page);
  await expect(page.getByTestId('update-banner')).toContainText('You can install it in settings');
});

test('no banner with the "Install automatically" method', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE });
  await openWindow(page);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.getByTestId('update-banner')).toHaveCount(0);
});

test('window opened by an agent: the update is rejected with a clear text', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE, windowOpenedByAgent: 'claude-code' });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Update now' }).click();
  await expect(page.getByText('This window was opened by an agent, not by you').first()).toBeVisible();
});
