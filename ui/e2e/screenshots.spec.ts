import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { addApproval, PASSWORD, scenario } from './helpers';

// Screenshots of all screens and states: light and dark theme, 360 and 1280 px. The e2e/screenshots folder is in .gitignore;
// the screenshots are reviewed by eye (docs/ui.md). The spec runs once, in the light project, and loops over the themes itself.
// Navigation inside the window goes through the address and popstate, not page.goto: the session lives only in the memory of the tab.
const OUT = path.resolve(process.cwd(), 'e2e', 'screenshots');
const WIDTHS = [360, 1280] as const;
const THEMES = ['light', 'dark'] as const;

const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString().replace(/\.\d{3}Z$/, 'Z');

const AUDIT_SAMPLE = [
  { t: ago(2), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200, ms: 212 },
  { t: ago(3), tool: 'approval', client: 'claude-code', agent: 'claude-code', action: 'http_request', host: 'tracker.example.test', placeholders: ['Tracker example:password'], decision: 'allow_once', status: 'ok', note: 'http:tracker.example.test' },
  { t: ago(14), tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
  { t: ago(30), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['A very long item name to check line wrapping in the log table:token'], decision: 'allow_always_stored', status: 'ok', ms: 1180 },
  { t: ago(45), tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy key:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
  { t: ago(50), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/issue/PROJ-1', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 404, ms: 90 },
  { t: ago(60), tool: 'http_request', client: 'claude-code', agent: 'claude-code', status: 'error', error: 'secret locked', ref: 'Git token:token' },
  { t: ago(300), tool: 'vault', note: 'unlock retention_days=7', status: 'ok' },
];

const DECISIONS = [
  { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
  { id: 'a2', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:30:00Z' },
  { id: 'a3', client: 'qwen-code', item: 'A very long item name to check line wrapping in the permissions list', scope: 'http:very-long-hostname-for-wrapping-check.internal.example.com', decision: 'allow_always', created: '2026-12-10T12:00:00Z' },
];

const FIRST_RUN = { locked: true, configured: false, server: '', email: '', policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } };

const overflows: string[] = [];

async function shot(page: Page, theme: string, width: number, name: string) {
  fs.mkdirSync(OUT, { recursive: true });
  await page.waitForTimeout(350);
  // horizontal scroll is a defect: the screenshot is still taken, and the culprit goes into the report and fails the test at the end
  const wide = await page.evaluate(() => {
    const w = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth <= w) return [];
    return Array.from(document.querySelectorAll<HTMLElement>('body *'))
      .filter((e) => e.getBoundingClientRect().right > w + 0.5 && e.offsetParent !== null)
      .slice(0, 4)
      .map((e) => `${e.tagName.toLowerCase()}.${String(e.className).slice(0, 60)} "${(e.textContent ?? '').trim().slice(0, 40)}" right=${Math.round(e.getBoundingClientRect().right)}`);
  });
  if (wide.length) overflows.push(`${theme}-${width}-${name}: ${wide.join(' | ')}`);
  await page.screenshot({ path: path.join(OUT, `${theme}-${width}-${name}.png`), fullPage: true });
}

async function go(page: Page, p: string) {
  await page.evaluate((to) => {
    window.history.pushState({}, '', to);
    window.dispatchEvent(new PopStateEvent('popstate'));
  }, p);
}

for (const theme of THEMES) {
  for (const width of WIDTHS) {
    test(`screenshots: ${theme} ${width}px`, async ({ page, request }, info) => {
      test.skip(info.project.name !== 'light', 'screenshots of both themes are taken in one project');
      test.setTimeout(240_000);
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width, height: 900 });
      const open = async (hash = '', p = '/') => {
        await page.goto(`${p}?s=${Math.random().toString(36).slice(2, 7)}#token=good-token${hash}`);
      };
      const snap = (name: string) => shot(page, theme, width, name);

      // wizard: one form, the address from the administrator
      await scenario(request, FIRST_RUN);
      await open();
      await expect(page.getByRole('heading', { name: 'Sign in to the password vault' })).toBeVisible();
      await snap('01-wizard-1');
      await page.getByLabel('Vault address').fill('');
      await page.getByRole('button', { name: 'Sign in to the vault' }).click();
      await snap('02-wizard-1-errors');
      await page.getByLabel('Vault address').fill('https://down.example.com');
      await page.getByLabel('Account email').fill('user@example.com');
      await page.getByLabel('Vault password').fill(PASSWORD);
      await page.getByRole('button', { name: 'Sign in to the vault' }).click();
      await expect(page.getByTestId('server-check')).toBeVisible();
      await snap('03-wizard-1-server-down');
      await page.getByLabel('Vault address').fill('https://weird.example.com');
      await page.getByRole('button', { name: 'Sign in to the vault' }).click();
      await expect(page.getByRole('button', { name: 'Continue anyway' })).toBeVisible();
      await snap('04-wizard-1-server-unknown');
      await page.getByRole('button', { name: 'Where do I find it?' }).click();
      await page.getByRole('button', { name: 'Forgot the password?' }).click();
      await page.getByLabel('How long not to ask for the password on this computer').click();
      await snap('05-wizard-1-hints-select');
      await page.keyboard.press('Escape');
      await page.getByRole('button', { name: 'Show password' }).click();
      await snap('06-wizard-1-password-shown');

      // wizard with 2FA and agents
      await scenario(request, { ...FIRST_RUN, twofactor: { providers: ['authenticator', 'email'], code: '123456' }, capabilities: { clients: true, wrap: true } });
      await open();
      await page.getByLabel('Account email').fill('user@example.com');
      await page.getByLabel('Vault password').fill(PASSWORD);
      await page.getByRole('button', { name: 'Sign in to the vault' }).click();
      await expect(page.getByRole('heading', { name: 'Verification code' })).toBeVisible();
      await snap('07-wizard-2fa');
      await page.getByLabel('Code', { exact: true }).fill('000000');
      await page.keyboard.press('Enter');
      await expect(page.getByText(/Attempt 2 of 3/)).toBeVisible();
      await snap('08-wizard-2fa-retry');
      await page.getByLabel('Code', { exact: true }).fill('123456');
      await page.keyboard.press('Enter');
      await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
      await snap('09-wizard-agents');
      await page.getByTestId('agent-claude-code').getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(page.getByTestId('agent-claude-code')).toContainText('Restart the agent');
      await snap('10-wizard-agents-connected');
      await scenario(request, { ...FIRST_RUN });
      await open();
      await page.getByLabel('Account email').fill('user@example.com');
      await page.getByLabel('Vault password').fill(PASSWORD);
      await page.getByRole('button', { name: 'Sign in to the vault' }).click();
      await expect(page.getByRole('heading', { name: 'Connect agents' })).toBeVisible();
      await snap('11-wizard-agents-found');

      // home
      await scenario(request, { audit: AUDIT_SAMPLE, decisions: DECISIONS, expires_at: '2026-12-19T10:15:00Z' });
      await open();
      await expect(page.getByText('Nothing is waiting for an answer')).toBeVisible();
      await snap('12-home-empty');
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', method: 'GET', path: '/api/v1/issue/{{vw:Tracker PAT:field:issue}}', timeoutSec: 600 });
      await addApproval(request, { client: 'claude-code', agent: null, item: 'Git token', action: 'exec', host: '', scope: 'exec', command_preview: 'curl -sS -H "PRIVATE-TOKEN: {{vw:Git token:token}}" https://git.example.test/api/v4/projects?membership=true&per_page=100 | jq ".[].path_with_namespace" > projects.txt && cat projects.txt', timeoutSec: 600 });
      await addApproval(request, { client: 'unknown', agent: 'codex', item: 'Deploy key', action: 'write_file', host: '', scope: 'write_file', file_path: 'C:\\work\\projects\\deploy\\.env', template_preview: 'DEPLOY_TOKEN={{vw:Deploy key:password}}\nENV=production', timeoutSec: 600 });
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 20 });
      await expect(page.getByTestId('approval-card')).toHaveCount(4, { timeout: 9000 });
      await snap('13-home-requests');
      await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).scrollIntoViewIfNeeded();
      await page.getByTestId('status-card').getByRole('button', { name: 'Shorten period' }).click();
      await snap('14-home-term-dialog');
      await page.keyboard.press('Escape');

      await scenario(request, { audit: AUDIT_SAMPLE, locked: true, lock_reason: 'expired', lockedRefusals: true });
      await open();
      await expect(page.getByTestId('agent-stopped')).toBeVisible({ timeout: 9000 });
      await snap('15-home-locked-agent-stopped');
      await page.getByLabel('Vault password').fill('wrong');
      await page.keyboard.press('Enter');
      await expect(page.getByText('The vault password or the verification code is wrong')).toBeVisible();
      await snap('16-home-locked-error');

      await scenario(request, { audit: AUDIT_SAMPLE, settings: { retention_days: 7, ask_on_first_use: false, bind_host: false, idle_lock_minutes: 0 }, verification: 'system', windowOpenedByAgent: 'claude-code', tamperNotice: 'The settings file was changed not through the broker, the settings were reset to safe values (ask on first use, bind to the host). Check the server address and the email and enter them again.' });
      await open();
      await expect(page.getByTestId('weakened')).toBeVisible();
      await snap('17-home-weakened-banners');

      // log
      await scenario(request, { audit: AUDIT_SAMPLE });
      await open('', '/log');
      await expect(page.getByRole('heading', { name: 'Activity log', level: 1 })).toBeVisible();
      await page.waitForTimeout(200);
      await snap('18-log');
      await page.getByRole('button', { name: '7 days' }).click();
      await page.getByLabel('Result').click();
      await snap('19-log-filters-open');
      await page.keyboard.press('Escape');
      await page.getByLabel('Result').click();
      await page.getByRole('option', { name: 'Denied', exact: true }).click();
      await page.getByLabel('Search').fill('evil');
      await snap('20-log-filtered');
      await scenario(request, { audit: [] });
      await open('', '/log');
      await expect(page.getByText('The log is empty for now')).toBeVisible();
      await snap('21-log-empty');

      // permissions
      await scenario(request, { audit: AUDIT_SAMPLE, decisions: DECISIONS });
      await open('', '/permissions');
      await expect(page.getByText('A very long item name to check line wrapping in the permissions list').filter({ visible: true }).first()).toBeVisible();
      await snap('22-permissions');
      await page.getByRole('button', { name: 'Revoke all' }).click();
      await snap('23-permissions-revoke-all');
      await page.keyboard.press('Escape');
      await scenario(request, { decisions: [] });
      await open('', '/permissions');
      await expect(page.getByText('You have not allowed anything "always" yet')).toBeVisible();
      await snap('24-permissions-empty');

      // settings
      await scenario(request, { capabilities: { clients: true, wrap: true }, verification: 'system' });
      await open('', '/settings');
      await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
      await snap('25-settings');
      await page.locator('[data-expert]').filter({ hasText: 'vaultwarden-mcp-broker open' }).locator('summary').click();
      await snap('26-settings-expert');
      await page.getByRole('switch', { name: 'Bind to the address of the item' }).click();
      await expect(page.getByTestId('risk-verify-note')).toBeVisible();
      await snap('27-settings-risk-dialog');
      await scenario(request, { verification: 'system', verifyDelayMs: 6000 });
      await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
      await expect(page.getByTestId('verify-waiting')).toBeVisible();
      await snap('28-settings-risk-waiting-for-system');
      await page.keyboard.press('Escape');
      await scenario(request, { verification: 'system', verifyOutcome: 'denied', verifyDelayMs: 0 });
      await open('', '/settings');
      await page.getByRole('switch', { name: 'Bind to the address of the item' }).click();
      await page.getByRole('dialog').getByRole('button', { name: 'Turn off anyway' }).click();
      await expect(page.getByRole('dialog')).toContainText('The confirmation was declined');
      await snap('29-settings-risk-refused');
      await page.keyboard.press('Escape');

      // other pages while a request is waiting, the mobile "agent is waiting" banner
      await scenario(request, { audit: AUDIT_SAMPLE });
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', timeoutSec: 600 });
      await open('', '/log');
      await expect(page.getByTestId('waiting-banner')).toBeVisible({ timeout: 9000 });
      await snap('30-waiting-banner-on-log');

      // states
      await scenario(request, { delays: { '/api/status': 2500 } });
      await open();
      await expect(page.getByTestId('skeleton')).toBeVisible();
      await snap('31-loading');
      await scenario(request, {});
      await open();
      await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
      await request.post('/__mock/expire');
      await expect(page.getByRole('heading', { name: 'The window is out of date' })).toBeVisible({ timeout: 8000 });
      await snap('32-session-expired');
      await page.getByText('For advanced users').click();
      await snap('33-session-expired-expert');
      await scenario(request, { failNext: [{ path: '/api/settings', status: 500, code: 'internal', message: 'Internal broker error. Repeat the action' }] });
      await open('', '/settings');
      await expect(page.getByRole('alert').filter({ hasText: 'Internal broker error' })).toBeVisible();
      await snap('34-error-state');
      await scenario(request, { locked: true, failNext: [{ path: '/api/unlock', status: 500, code: 'internal', message: 'Internal broker error. Repeat the action' }] });
      await open();
      await page.getByLabel('Vault password').fill(PASSWORD);
      await page.keyboard.press('Enter');
      await expect(page.getByRole('button', { name: 'Copy details for support' })).toBeVisible();
      await snap('35-unlock-internal-error');
      await scenario(request, {});
      await open();
      await expect(page.getByRole('heading', { name: /Vault unlocked/ })).toBeVisible();
      await page.route('**/api/status', (r) => r.abort('connectionrefused'));
      await expect(page.getByTestId('offline-banner')).toBeVisible({ timeout: 10000 });
      await snap('36-offline-banner');
      await page.unroute('**/api/status');
      await go(page, '/kit');
      await snap('37-kit');
      expect(overflows, 'horizontal scroll on screens').toEqual([]);
    });
  }
}
