import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, openWindow, scenario, spaGo } from './helpers';

test('agent request: what exactly, a hint about "Deny", "Always allow" as a separate quiet button, answers one by one', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByText('Nothing is waiting for an answer')).toBeVisible();

  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', method: 'GET', path: '/api/v1/issue/{{vw:Tracker PAT:field:issue}}', timeoutSec: 290 });
  const card = page.getByTestId('approval-card').first();
  await expect(card).toBeVisible({ timeout: 8000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code asks to send a request to tracker.example.test with your password "Tracker PAT"');
  await expect(card).toContainText('The broker fills in the value itself. The agent never sees it.');
  await expect(card.getByRole('group', { name: 'Request' })).toHaveText('GET tracker.example.test/api/v1/issue/{{vw:Tracker PAT:field:issue}}');
  await expect(card).toContainText('Did you ask the agent to do this? If not, choose "Deny".');
  await expect(page.getByRole('link', { name: /Home/ })).toContainText('1');
  await expect(page).toHaveTitle(/^\(1\)/);
  const t0 = await card.getByTestId('countdown').innerText();
  await page.waitForTimeout(2200);
  expect(await card.getByTestId('countdown').innerText()).not.toBe(t0);

  // "Deny" is neutral and the same size as the first button; "Always allow" is below and quieter
  const once = await card.getByRole('button', { name: 'Allow once' }).boundingBox();
  const deny = await card.getByRole('button', { name: 'Deny' }).boundingBox();
  const always = await card.getByRole('button', { name: /Always allow/ }).boundingBox();
  expect(once && deny && always).toBeTruthy();
  expect(Math.abs((once?.height ?? 0) - (deny?.height ?? 1))).toBeLessThan(1);
  expect((always?.y ?? 0) > (once?.y ?? 0) + (once?.height ?? 0)).toBeTruthy();
  await expect(card.getByRole('button', { name: 'Deny' })).not.toHaveClass(/text-destructive(?!\/)/);
  await expect(card.getByRole('button', { name: /Always allow/ })).toContainText('for tracker.example.test');

  // second request: a command from another agent, no "Always allow"
  await addApproval(request, { client: 'codex', item: 'Deploy key', action: 'exec', host: '', scope: 'exec', command_preview: 'ssh deploy@host "echo {{vw:Deploy key:password}} | sudo -S systemctl restart app"', timeoutSec: 290 });
  await expect(page.getByTestId('approval-card')).toHaveCount(2, { timeout: 8000 });
  const second = page.getByTestId('approval-card').nth(1);
  await expect(second.getByTestId('approval-heading')).toHaveText('Codex asks to run a command with your password "Deploy key"');
  await expect(second.getByRole('group', { name: 'Command' })).toContainText('ssh deploy@host');
  await expect(second.getByRole('button', { name: /Always allow/ })).toHaveCount(0);
  await expect(second.getByRole('button', { name: 'Allow once' })).toBeVisible();

  await card.getByRole('button', { name: /Always allow/ }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(1, { timeout: 8000 });
  await page.getByTestId('approval-card').first().getByRole('button', { name: 'Deny' }).click();
  await expect(page.getByText('Nothing is waiting for an answer')).toBeVisible({ timeout: 8000 });

  const st = await mockState(request);
  const decisions = st.calls.filter((c) => /^\/api\/approvals\/ap/.test(c.path) && c.method === 'POST').map((c) => c.body.decision);
  expect(decisions).toEqual(['allow_always', 'deny']);
  await expect(page.getByTestId('recent-list')).toContainText('Answer to an agent request');

  await page.getByRole('link', { name: 'Permissions' }).click();
  await expect(page.getByTestId('decision-rows')).toContainText('Tracker PAT');
});

test('file write request: the path and the start of the content, a command with a 96 px scroll', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, {
    client: 'codex',
    item: 'Deploy key',
    action: 'write_file',
    host: '',
    scope: 'write_file',
    file_path: 'C:\\work\\project\\.env',
    template_preview: 'DEPLOY_TOKEN={{vw:Deploy key:password}}\nMODE=production',
    timeoutSec: 290,
  });
  await addApproval(request, { client: 'claude-code', item: 'Server', action: 'exec', host: '', scope: 'exec', command_preview: Array.from({ length: 30 }, (_, i) => `echo line-${i} {{vw:Server:password}}`).join(' && '), timeoutSec: 290 });
  await openWindow(page);
  const file = page.getByTestId('approval-card').first();
  await expect(file.getByRole('group', { name: 'File' })).toHaveText('C:\\work\\project\\.env');
  await expect(file.getByRole('group', { name: 'Start of the content' })).toContainText('DEPLOY_TOKEN={{vw:Deploy key:password}}');
  const cmd = page.getByTestId('approval-card').nth(1).getByRole('group', { name: 'Command' });
  const box = await cmd.boundingBox();
  expect(box?.height).toBeLessThanOrEqual(97);
  expect(await cmd.evaluate((el) => el.scrollHeight > el.clientHeight)).toBeTruthy();
  expect(await cmd.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/mono/i);
  await cmd.focus();
  await expect(cmd).toBeFocused();
});

test('agent not confirmed or differs from the one found, address mismatch: yellow notes, "Always allow" hidden (U-04, U-06)', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { client: 'claude-code', agent: null, item: 'Tracker PAT', timeoutSec: 290 });
  await addApproval(request, { client: 'my-script', agent: 'codex', item: 'Tracker PAT', timeoutSec: 290 });
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 290 });
  await openWindow(page);
  const cards = page.getByTestId('approval-card');
  await expect(cards).toHaveCount(3, { timeout: 8000 });
  await expect(cards.nth(0).getByTestId('trust-note')).toContainText('The agent called itself "Claude Code", but the broker could not verify this');
  await expect(cards.nth(1).getByTestId('trust-note')).toContainText('The agent called itself "my-script", but the broker found "Codex" running');
  await expect(cards.nth(2).getByTestId('host-note')).toContainText('The request address evil.example does not match the item address: tracker.example.test');
  for (let i = 0; i < 3; i += 1) await expect(cards.nth(i).getByRole('button', { name: /Always allow/ })).toHaveCount(0);
});

test('the last 30 seconds turn red; when time is up the buttons go dim and the card disappears; 5 minutes by default', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Calm', timeoutSec: 290 });
  await openWindow(page);
  const calm = page.getByTestId('approval-card');
  await expect(calm.getByTestId('countdown')).toContainText(/[34]:\d\d left/);
  await expect(calm.locator('[data-urgent]')).toHaveCount(0);

  await addApproval(request, { item: 'Slow', timeoutSec: 33 });
  const slow = page.getByTestId('approval-card').filter({ hasText: 'Slow' });
  await expect(slow).toBeVisible({ timeout: 8000 });
  await expect(slow.locator('[data-urgent="true"]')).toBeVisible({ timeout: 9000 });
  await expect(slow.getByTestId('countdown')).toContainText('answer now or the agent will be refused');
  const color = await slow.getByTestId('countdown').evaluate((el) => getComputedStyle(el).color);
  const calmColor = await calm.first().getByTestId('countdown').evaluate((el) => getComputedStyle(el).color);
  expect(color).not.toBe(calmColor);
});

test('request with a short timeout: when time is up the buttons go dim and the card disappears', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Slow', timeoutSec: 5 });
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible();
  await expect(card.getByRole('button', { name: 'Allow once' })).toBeDisabled({ timeout: 9000 });
  await expect(card.getByTestId('countdown')).toHaveText('Time is up. The agent will be refused.');
  await expect(card).toHaveCount(0, { timeout: 8000 });
});

test('request already handled: a clear message instead of an error', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Gone', timeoutSec: 60 });
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible();
  await request.post('/__mock/set', { data: { approvals: [] } });
  await card.getByRole('button', { name: 'Allow once' }).click();
  // the text sits in the card until the list refresh removes it, and in the notice that outlives the card:
  // for a moment both are on the page, so the check must not depend on which one it sees
  await expect(page.getByText('The request was already handled or has expired').first()).toBeVisible();
});

test('after an answer the focus moves to the next request instead of being lost', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'First', timeoutSec: 290 });
  await addApproval(request, { item: 'Second', timeoutSec: 290 });
  await openWindow(page);
  const cards = page.getByTestId('approval-card');
  await expect(cards).toHaveCount(2, { timeout: 8000 });
  await cards.first().getByRole('button', { name: 'Deny' }).click();
  await expect(cards).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest('[data-testid="approval-card"]')?.textContent?.includes('Second') ?? false)).toBeTruthy();
  // answered the last one: focus goes to the list heading
  await cards.first().getByRole('button', { name: 'Deny' }).click();
  await expect(page.getByText('Nothing is waiting for an answer')).toBeVisible();
  await expect(page.locator('#pending-h')).toBeFocused();
});

test('a new request is announced to a screen reader (aria-live) and shown on other pages by the "An agent is waiting" banner', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/log');
  await expect(page.getByRole('heading', { name: 'Activity log', level: 1 })).toBeVisible();
  await expect(page.getByTestId('waiting-banner')).toHaveCount(0);
  const live = page.getByTestId('approval-announcer');
  await expect(live).toHaveAttribute('aria-live', 'assertive');
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', timeoutSec: 290 });
  await expect(live).toContainText('New request: Claude Code asks for access to the item "Tracker PAT"', { timeout: 8000 });
  const banner = page.getByTestId('waiting-banner');
  await expect(banner).toContainText('An agent is waiting for your answer: 1 request');
  await addApproval(request, { client: 'codex', item: 'Deploy', action: 'exec', host: '', scope: 'exec', timeoutSec: 290 });
  await expect(banner).toContainText('An agent is waiting for your answer: 2 requests', { timeout: 8000 });
  await spaGo(page, '/settings');
  await expect(page.getByTestId('waiting-banner')).toBeVisible();
  await page.getByTestId('waiting-banner').getByRole('link', { name: 'Answer' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(2);
  // the banner is not needed on the home page: the requests are at the top anyway
  await expect(page.getByTestId('waiting-banner')).toHaveCount(0);
});

test('the tab icon gets a dot while there are requests', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', '/favicon.svg');
  await addApproval(request, { timeoutSec: 290 });
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', /^data:image\/svg\+xml/, { timeout: 8000 });
  await page.getByTestId('approval-card').getByRole('button', { name: 'Deny' }).click();
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', '/favicon.svg', { timeout: 8000 });
});

test('browser notification on a new request when the tab is not in view (turned on in settings)', async ({ page, request }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { __notes: { title: string; body?: string }[]; Notification: unknown };
    w.__notes = [];
    Object.defineProperty(document, 'hidden', { get: () => true });
    class N {
      static permission = 'default';
      static requestPermission() {
        N.permission = 'granted';
        return Promise.resolve('granted');
      }
      constructor(title: string, opts?: { body?: string }) {
        w.__notes.push({ title, body: opts?.body });
      }
      close() {}
    }
    w.Notification = N;
  });
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: 'Browser notification' }).click();
  await expect(page.getByRole('switch', { name: 'Browser notification' })).toBeChecked();
  await page.getByRole('link', { name: 'Home' }).click();
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', timeoutSec: 290 });
  await expect.poll(() => page.evaluate(() => (window as unknown as { __notes: unknown[] }).__notes.length), { timeout: 9000 }).toBe(1);
  const note = await page.evaluate(() => (window as unknown as { __notes: { title: string; body: string }[] }).__notes[0]);
  expect(note?.title).toBe('An agent is waiting for your answer');
  expect(note?.body).toBe('New request: Claude Code asks for access to the item "Tracker PAT"');
});

test('the window was opened by an agent: a red banner with a "Lock now" button, protection cannot be changed in this window', async ({ page, request }) => {
  await scenario(request, { verification: 'system', windowOpenedByAgent: 'claude-code' });
  await openWindow(page);
  const banner = page.getByTestId('agent-window-banner');
  await expect(banner).toContainText('The window was opened by the process of the agent Claude Code. If it was not you, press "Lock now".');
  await spaGo(page, '/settings');
  await expect(page.getByTestId('agent-window-banner')).toBeVisible();
  await expect(page.getByRole('switch', { name: 'Bind to the address of the item' })).toBeDisabled();
  await expect(page.getByRole('switch', { name: 'Ask on first use of an item' })).toBeDisabled();
  await page.getByTestId('agent-window-banner').getByRole('button', { name: 'Lock now' }).click();
  await expect(page.getByTestId('locked-indicator')).toBeVisible();
  await expect(page.getByTestId('agent-window-banner')).toContainText('The window was opened by the process of the agent');
  await expect(page.getByTestId('agent-window-banner').getByRole('button', { name: 'Lock now' })).toHaveCount(0);
  await expectVocabulary(page, 'window opened by an agent');
});

test('broker files changed outside the broker: a visible banner on all pages', async ({ page, request }) => {
  await scenario(request, { tamperNotice: 'The settings file was changed outside the broker, settings were reset to safe values (ask on first use, bind to host). Check the server address and email and enter them again.' });
  await openWindow(page);
  await expect(page.getByTestId('tamper-banner')).toContainText('Someone else changed the broker files');
  await expect(page.getByTestId('tamper-banner')).toContainText('settings were reset to safe values');
  await spaGo(page, '/log');
  await expect(page.getByTestId('tamper-banner')).toBeVisible();
});
