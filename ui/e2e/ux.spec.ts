import AxeBuilder from '@axe-core/playwright';
import { expect, test, type APIRequestContext, type Page } from '@playwright/test';
import { addApproval, borderContrast, expectVocabulary, noHorizontalScroll, openWindow, scenario, spaGo } from './helpers';

// Правила из UX-ревью как проверки, а не разовые снимки: единый словарь, один h1, aria-checked у radio,
// высота кнопок и полей на 360 px, контраст границ полей, отсутствие горизонтальной прокрутки.
// Идёт в обеих темах (проекты light и dark) и на двух ширинах.

interface Screen {
  name: string;
  path: string;
  setup: (request: APIRequestContext, page: Page) => Promise<void>;
  ready: (page: Page) => Promise<void>;
  /** Действия после загрузки, чтобы показать нужное состояние (диалог, второй шаг входа). */
  after?: (page: Page) => Promise<void>;
}

const AUDIT = [
  { t: '2026-12-12T18:10:09Z', tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200 },
  { t: '2026-12-12T17:58:41Z', tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
  { t: '2026-12-12T17:12:30Z', tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy key:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
];
const DECISIONS = [
  { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
  { id: 'a2', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:30:00Z' },
];
const FIRST_RUN = { locked: true, configured: false, server: '', email: '' };

const heading = (name: string | RegExp) => async (page: Page) => {
  await expect(page.getByRole('heading', { name }).first()).toBeVisible();
};

const SCREENS: Screen[] = [
  {
    name: 'главная с запросами',
    path: '/',
    setup: async (r) => {
      await scenario(r, { audit: AUDIT, decisions: DECISIONS, settings: { retention_days: 7, ask_on_first_use: false, bind_host: true, idle_lock_minutes: 0 } });
      await addApproval(r, { timeoutSec: 290 });
      await addApproval(r, { client: 'claude-code', agent: null, item: 'Git token', action: 'exec', host: '', scope: 'exec', command_preview: 'curl -H "PRIVATE-TOKEN: {{vw:Git token:token}}" https://git.example.test/api/v4/projects', timeoutSec: 290 });
      await addApproval(r, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 290 });
    },
    ready: async (p) => {
      await expect(p.getByTestId('approval-card')).toHaveCount(3, { timeout: 9000 });
    },
  },
  {
    name: 'главная, хранилище заблокировано',
    path: '/',
    setup: async (r) => scenario(r, { audit: AUDIT, locked: true, lockedRefusals: true }),
    ready: async (p) => {
      await expect(p.getByTestId('agent-stopped')).toBeVisible({ timeout: 9000 });
    },
  },
  { name: 'мастер, шаг 1', path: '/', setup: (r) => scenario(r, { ...FIRST_RUN, policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } }), ready: heading('Вход в хранилище паролей') },
  {
    name: 'мастер, 2FA',
    path: '/',
    setup: (r) => scenario(r, { locked: true, twofactor: { providers: ['authenticator', 'email'], code: '123456' } }),
    ready: async (p) => {
      await expect(p.getByLabel('Пароль от хранилища')).toBeVisible();
    },
    after: async (p) => {
      await p.getByLabel('Пароль от хранилища').fill('correct-horse');
      await p.getByRole('button', { name: 'Разблокировать' }).click();
      await expect(p.getByRole('radiogroup', { name: 'Способ подтверждения' })).toBeVisible();
    },
  },
  {
    name: 'мастер, шаг 2',
    path: '/setup',
    setup: (r) => scenario(r, { capabilities: { clients: true, wrap: true } }),
    ready: heading('Подключение агентов'),
  },
  { name: 'журнал', path: '/log', setup: (r) => scenario(r, { audit: AUDIT }), ready: heading('Журнал') },
  { name: 'разрешения', path: '/permissions', setup: (r) => scenario(r, { audit: AUDIT, decisions: DECISIONS }), ready: async (p) => {
      await expect(p.getByText('Tracker example').filter({ visible: true }).first()).toBeVisible();
    },
  },
  { name: 'настройки', path: '/settings', setup: (r) => scenario(r, { capabilities: { clients: true, wrap: true, updates: true }, update: { state: 'available', latest: '0.2.0', notes: 'Исправления.', checkedAt: '2026-12-13T10:00:00Z' } }), ready: async (p) => {
      await expect(p.getByText('Защитить ввод паролей в браузере агента', { exact: true })).toBeVisible();
    },
  },
  {
    name: 'настройки, отключение защиты',
    path: '/settings',
    setup: (r) => scenario(r, {}),
    ready: async (p) => {
      await expect(p.getByText('Пароль и защита', { exact: true })).toBeVisible();
    },
    after: async (p) => {
      await p.getByRole('switch', { name: 'Привязка к адресу записи' }).click();
      await expect(p.getByTestId('risk-code')).toHaveText('482 917');
    },
  },
  { name: 'окно устарело', path: '/', setup: (r) => scenario(r, { expired: true }), ready: heading('Окно устарело') },
];

/** «Окно устарело» открывается без токена, остальные экраны — по токену входа. */
async function open(s: Screen, page: Page) {
  if (s.name === 'окно устарело') await page.goto('/');
  else await openWindow(page, '', s.path);
}

async function waitReady(s: Screen, page: Page) {
  await s.ready(page);
  await page.waitForTimeout(250);
}

for (const width of [360, 1280]) {
  test.describe(`${width}px`, () => {
    for (const s of SCREENS) {
      test(`${s.name}: словарь, один h1, без горизонтальной прокрутки, radio с aria-checked`, async ({ page, request }) => {
        test.setTimeout(60_000);
        await page.setViewportSize({ width, height: 900 });
        await s.setup(request, page);
        await open(s, page);
        await waitReady(s, page);
        if (s.after) await s.after(page);
        await expectVocabulary(page, s.name);
        // один h1: у окон из диалога h1 остаётся страничным
        await expect(page.getByRole('heading', { level: 1, includeHidden: true })).toHaveCount(1);
        await noHorizontalScroll(page);
        for (const radio of await page.getByRole('radio').all()) {
          expect(['true', 'false'], 'aria-checked у radio').toContain(await radio.getAttribute('aria-checked'));
        }
      });
    }
  });
}

test.describe('360px: мишени касания и высота', () => {
  for (const s of SCREENS) {
    test(`${s.name}: кнопки, поля и ссылки не ниже 44 px`, async ({ page, request }) => {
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
          // переключатель кликается всей строкой-подписью: меряем её
          const target = el.matches('[data-slot="switch"]') ? (el.closest('label') ?? el) : el;
          const r = target.getBoundingClientRect();
          if (r.height < 43.5) out.push(`${el.tagName.toLowerCase()} «${(el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 40)}» ${Math.round(r.width)}x${Math.round(r.height)}`);
        }
        return out;
      });
      expect(small).toEqual([]);
    });
  }
});

test.describe('контраст границ полей не меньше 3:1 в обеих темах', () => {
  for (const width of [360, 1280]) {
    test(`поля, выбор и переключатели на ${width}px`, async ({ page, request }) => {
      await page.setViewportSize({ width, height: 900 });
      await scenario(request, { locked: true, capabilities: { clients: true, wrap: true } });
      await openWindow(page);
      await expect(page.getByLabel('Пароль от хранилища')).toBeVisible();
      const inputs = await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"]');
      expect(inputs.length).toBeGreaterThanOrEqual(2);
      for (const c of inputs) expect(c.ratio, `поле №${c.n}`).toBeGreaterThanOrEqual(3);
      await scenario(request, { capabilities: { clients: true, wrap: true } });
      await page.goto('/settings#token=good-token');
      await expect(page.getByRole('heading', { name: 'Настройки', level: 1 })).toBeVisible();
      const all = await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"], [data-slot="switch"]');
      expect(all.length).toBeGreaterThanOrEqual(6);
      for (const c of all) expect(c.ratio, `элемент №${c.n}`).toBeGreaterThanOrEqual(3);
      // журнал: поиск и даты
      await spaGo(page, '/log');
      await expect(page.getByLabel('Поиск')).toBeVisible();
      for (const c of await borderContrast(page, '[data-slot="input"], [data-slot="select-trigger"]')) expect(c.ratio, `журнал №${c.n}`).toBeGreaterThanOrEqual(3);
    });
  }
});

test('доступность и контраст текста AA на новых экранах (axe)', async ({ page, request }) => {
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
