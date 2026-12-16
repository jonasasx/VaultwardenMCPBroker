import AxeBuilder from '@axe-core/playwright';
import { expect, test, type APIRequestContext, type Page } from '@playwright/test';
import { addApproval, borderContrast, expectVocabulary, noHorizontalScroll, openWindow, scenario, spaGo } from './helpers';

// The UX review rules as checks, not one-off snapshots: a single vocabulary, one h1, aria-checked on radios,
// button and field height at 360 px, field border contrast, no horizontal scroll.
// Runs in both themes (projects light and dark) and at two widths.

interface Screen {
  name: string;
  path: string;
  setup: (request: APIRequestContext, page: Page) => Promise<void>;
  ready: (page: Page) => Promise<void>;
  /** Actions after loading to reach the needed state (a dialog, the second sign-in step). */
  after?: (page: Page) => Promise<void>;
}

const AUDIT = [
  { t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200 },
  { t: '2026-12-12T17:58:41Z', tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
  { t: '2026-12-12T17:12:30Z', tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy access:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
];
const DECISIONS = [
  { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
  { id: 'a2', client: 'codex', item: 'Deploy access', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:30:00Z' },
];
const FIRST_RUN = { locked: true, configured: false, server: '', email: '' };

const heading = (name: string | RegExp) => async (page: Page) => {
  await expect(page.getByRole('heading', { name }).first()).toBeVisible();
};

const SCREENS: Screen[] = [
  {
    name: 'home with requests',
    path: '/',
    setup: async (r) => {
      await scenario(r, { audit: AUDIT, decisions: DECISIONS, settings: { retention_days: 7, ask_on_first_use: false, bind_host: true, idle_lock_minutes: 0 } });
      await addApproval(r, { timeoutSec: 290 });
      await addApproval(r, { client: 'claude-code', agent: null, item: 'Git PAT', action: 'exec', host: '', scope: 'exec', command_preview: 'curl -H "Authorization: Bearer {{vw:Git PAT}}" https://git.example.test/api/v4/projects', timeoutSec: 290 });
      await addApproval(r, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 290 });
    },
    ready: async (p) => {
      await expect(p.getByTestId('approval-card')).toHaveCount(3, { timeout: 9000 });
    },
  },
  {
    name: 'home, vault locked',
    path: '/',
    setup: async (r) => scenario(r, { audit: AUDIT, locked: true, lockedRefusals: true }),
    ready: async (p) => {
      await expect(p.getByTestId('agent-stopped')).toBeVisible({ timeout: 9000 });
    },
  },
  { name: 'wizard, step 1', path: '/', setup: (r) => scenario(r, { ...FIRST_RUN, policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } }), ready: heading('Sign in to the password vault') },
  {
    name: 'wizard, 2FA',
    path: '/',
    setup: (r) => scenario(r, { locked: true, twofactor: { providers: ['authenticator', 'email'], code: '123456' } }),
    ready: async (p) => {
      await expect(p.getByLabel('Vault password')).toBeVisible();
    },
    after: async (p) => {
      await p.getByLabel('Vault password').fill('correct-horse');
      await p.getByRole('button', { name: 'Unlock' }).click();
      await expect(p.getByRole('radiogroup', { name: 'Verification method' })).toBeVisible();
    },
  },
  {
    name: 'wizard, step 2',
    path: '/setup',
    setup: (r) => scenario(r, { capabilities: { clients: true, wrap: true } }),
    ready: heading('Connect agents'),
  },
  { name: 'log', path: '/log', setup: (r) => scenario(r, { audit: AUDIT }), ready: heading('Activity log') },
  { name: 'permissions', path: '/permissions', setup: (r) => scenario(r, { audit: AUDIT, decisions: DECISIONS }), ready: async (p) => {
      await expect(p.getByText('Tracker example').filter({ visible: true }).first()).toBeVisible();
    },
  },
  { name: 'settings', path: '/settings', setup: (r) => scenario(r, { capabilities: { clients: true, wrap: true, updates: true }, update: { state: 'available', latest: '0.2.0', notes: 'Fixes.', checkedAt: '2026-12-13T10:00:00Z' } }), ready: async (p) => {
      await expect(p.getByText("Protect password entry in the agent's browser", { exact: true })).toBeVisible();
    },
  },
  {
    name: 'settings, turning off protection',
    path: '/settings',
    setup: (r) => scenario(r, { verification: 'system' }),
    ready: async (p) => {
      await expect(p.getByText('Password and protection', { exact: true })).toBeVisible();
    },
    after: async (p) => {
      await p.getByRole('switch', { name: 'Bind to the address of the item' }).click();
      await expect(p.getByTestId('risk-verify-note')).toBeVisible();
    },
  },
  { name: 'window out of date', path: '/', setup: (r) => scenario(r, { expired: true }), ready: heading('The window is out of date') },
];

/** "The window is out of date" opens without a token, the other screens open with the sign-in token. */
async function open(s: Screen, page: Page) {
  if (s.name === 'window out of date') await page.goto('/');
  else await openWindow(page, '', s.path);
}

async function waitReady(s: Screen, page: Page) {
  await s.ready(page);
  await page.waitForTimeout(250);
}

for (const width of [360, 1280]) {
  test.describe(`${width}px`, () => {
    for (const s of SCREENS) {
      test(`${s.name}: vocabulary, one h1, no horizontal scroll, radios with aria-checked`, async ({ page, request }) => {
        test.setTimeout(60_000);
        await page.setViewportSize({ width, height: 900 });
        await s.setup(request, page);
        await open(s, page);
        await waitReady(s, page);
        if (s.after) await s.after(page);
        await expectVocabulary(page, s.name);
        // one h1: for windows opened from a dialog the h1 stays the page one
        await expect(page.getByRole('heading', { level: 1, includeHidden: true })).toHaveCount(1);
        await noHorizontalScroll(page);
        for (const radio of await page.getByRole('radio').all()) {
          // a native <input type="radio"> (the language picker) exposes its state natively; the custom radios carry aria-checked
          if (await radio.evaluate((el) => el.tagName === 'INPUT')) continue;
          expect(['true', 'false'], 'aria-checked on radio').toContain(await radio.getAttribute('aria-checked'));
        }
      });
    }
  });
}

test.describe('360px: touch targets and height', () => {
  for (const s of SCREENS) {
    test(`${s.name}: buttons, fields and links at least 44 px tall`, async ({ page, request }) => {
      test.setTimeout(60_000);
      await page.setViewportSize({ width: 360, height: 900 });
      await s.setup(request, page);
      await open(s, page);
      await waitReady(s, page);
      if (s.after) await s.after(page);
      const small = await page.evaluate(() => {
        const out: string[] = [];
        const sel = '[data-slot="button"], [data-slot="input"], [data-slot="select-trigger"], [role="radio"], .touch-target, nav a, .theme-switch button, button[aria-expanded], [data-slot="switch"]';
        for (const el of Array.from(document.querySelectorAll<HTMLElement>(sel))) {
          if (!el.offsetParent && getComputedStyle(el).position !== 'fixed') continue;
          const box = el.getBoundingClientRect();
          if (box.width === 0 || box.height === 0) continue;
          // a switch is clicked by its whole label row: measure that
          const target = el.matches('[data-slot="switch"]') ? (el.closest('label') ?? el) : el;
          const r = target.getBoundingClientRect();
          if (r.height < 43.5) out.push(`${el.tagName.toLowerCase()} "${(el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 40)}" ${Math.round(r.width)}x${Math.round(r.height)}`);
        }
        return out;
      });
      expect(small).toEqual([]);
    });
  }
});

test.describe('field border contrast of at least 3:1 in both themes', () => {
  for (const width of [360, 1280]) {
    test(`fields, selects and switches at ${width}px`, async ({ page, request }) => {
      await page.setViewportSize({ width, height: 900 });
      await scenario(request, { locked: true, capabilities: { clients: true, wrap: true } });
      await openWindow(page);
      await expect(page.getByLabel('Vault password')).toBeVisible();
      const inputs = await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"]');
      expect(inputs.length).toBeGreaterThanOrEqual(2);
      for (const c of inputs) expect(c.ratio, `field #${c.n}`).toBeGreaterThanOrEqual(3);
      await scenario(request, { capabilities: { clients: true, wrap: true } });
      await page.goto('/settings#token=good-token');
      // the title is already on the page under the loading skeleton: wait for the controls of the loaded form, not for the title (the agents and wrap panels inside it load on their own)
      for (const id of ['set-server', 'set-email', 'set-retention', 'set-idle', 'set-ask', 'set-bind', 'set-user-verification', 'set-sound', 'set-notify']) {
        await expect(page.locator(`#${id}`), `#${id}`).toBeVisible();
      }
      const all = await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"], [data-slot="switch"]');
      expect(all.length).toBeGreaterThanOrEqual(6);
      for (const c of all) expect(c.ratio, `element #${c.n}`).toBeGreaterThanOrEqual(3);
      // log: search and dates
      await spaGo(page, '/log');
      await expect(page.getByLabel('Search')).toBeVisible();
      for (const c of await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"]')) expect(c.ratio, `log #${c.n}`).toBeGreaterThanOrEqual(3);
    });
  }
});

test('accessibility and AA text contrast on the new screens (axe)', async ({ page, request }) => {
  test.setTimeout(120_000);
  for (const s of SCREENS) {
    await s.setup(request, page);
    await open(s, page);
    await waitReady(s, page);
    if (s.after) await s.after(page);
    const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
    expect(res.violations.map((v) => `${s.name}: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`)).toEqual([]);
  }
});
