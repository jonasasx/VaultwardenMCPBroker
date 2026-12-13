import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { addApproval, CONFIRM_CODE, PASSWORD, scenario } from './helpers';

// Снимки всех экранов и состояний: светлая и тёмная тема, 360 и 1280 px. Папка e2e/screenshots в .gitignore;
// снимки смотрят глазами (docs/ui.md). Спека идёт один раз, в проекте light, и сама перебирает темы.
// Переходы внутри окна — через адрес и popstate, а не page.goto: сессия живёт только в памяти вкладки.
const OUT = path.resolve(process.cwd(), 'e2e', 'screenshots');
const WIDTHS = [360, 1280] as const;
const THEMES = ['light', 'dark'] as const;

const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString().replace(/\.\d{3}Z$/, 'Z');

const AUDIT_SAMPLE = [
  { t: ago(2), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200, ms: 212 },
  { t: ago(3), tool: 'approval', client: 'claude-code', agent: 'claude-code', action: 'http_request', host: 'tracker.example.test', placeholders: ['Tracker example:password'], decision: 'allow_once', status: 'ok', note: 'http:tracker.example.test' },
  { t: ago(14), tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
  { t: ago(30), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['Очень длинное имя записи для проверки переноса строк в таблице журнала:token'], decision: 'allow_always_stored', status: 'ok', ms: 1180 },
  { t: ago(45), tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy key:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
  { t: ago(50), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/issue/PROJ-1', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 404, ms: 90 },
  { t: ago(60), tool: 'http_request', client: 'claude-code', agent: 'claude-code', status: 'error', error: 'secret locked', ref: 'Git token:token' },
  { t: ago(300), tool: 'vault', note: 'unlock retention_days=7', status: 'ok' },
];

const DECISIONS = [
  { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
  { id: 'a2', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:30:00Z' },
  { id: 'a3', client: 'qwen-code', item: 'Очень длинное имя записи для проверки переноса строк в списке разрешений', scope: 'http:very-long-hostname-for-wrapping-check.internal.example.com', decision: 'allow_always', created: '2026-12-10T12:00:00Z' },
];

const FIRST_RUN = { locked: true, configured: false, server: '', email: '', policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } };

const overflows: string[] = [];

async function shot(page: Page, theme: string, width: number, name: string) {
  fs.mkdirSync(OUT, { recursive: true });
  await page.waitForTimeout(350);
  // горизонтальная прокрутка — дефект: снимок всё равно делается, а виновник попадает в отчёт и роняет тест в конце
  const wide = await page.evaluate(() => {
    const w = document.documentElement.clientWidth;
    if (document.documentElement.scrollWidth <= w) return [];
    return Array.from(document.querySelectorAll<HTMLElement>('body *'))
      .filter((e) => e.getBoundingClientRect().right > w + 0.5 && e.offsetParent !== null)
      .slice(0, 4)
      .map((e) => `${e.tagName.toLowerCase()}.${String(e.className).slice(0, 60)} «${(e.textContent ?? '').trim().slice(0, 40)}» right=${Math.round(e.getBoundingClientRect().right)}`);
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
    test(`снимки: ${theme} ${width}px`, async ({ page, request }, info) => {
      test.skip(info.project.name !== 'light', 'снимки обеих тем делаются в одном проекте');
      test.setTimeout(240_000);
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width, height: 900 });
      const open = async (hash = '', p = '/') => {
        await page.goto(`${p}?s=${Math.random().toString(36).slice(2, 7)}#token=good-token${hash}`);
      };
      const snap = (name: string) => shot(page, theme, width, name);

      // мастер: одна форма, адрес от администратора
      await scenario(request, FIRST_RUN);
      await open();
      await expect(page.getByRole('heading', { name: 'Вход в хранилище паролей' })).toBeVisible();
      await snap('01-wizard-1');
      await page.getByLabel('Адрес хранилища').fill('');
      await page.getByRole('button', { name: 'Войти в хранилище' }).click();
      await snap('02-wizard-1-errors');
      await page.getByLabel('Адрес хранилища').fill('https://down.example.com');
      await page.getByLabel('Почта учётной записи').fill('user@example.com');
      await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
      await page.getByRole('button', { name: 'Войти в хранилище' }).click();
      await expect(page.getByTestId('server-check')).toBeVisible();
      await snap('03-wizard-1-server-down');
      await page.getByLabel('Адрес хранилища').fill('https://weird.example.com');
      await page.getByRole('button', { name: 'Войти в хранилище' }).click();
      await expect(page.getByRole('button', { name: 'Всё равно продолжить' })).toBeVisible();
      await snap('04-wizard-1-server-unknown');
      await page.getByRole('button', { name: 'Где это взять?' }).click();
      await page.getByRole('button', { name: 'Забыли пароль?' }).click();
      await page.getByLabel('Как долго не спрашивать пароль на этом компьютере').click();
      await snap('05-wizard-1-hints-select');
      await page.keyboard.press('Escape');
      await page.getByRole('button', { name: 'Показать пароль' }).click();
      await snap('06-wizard-1-password-shown');

      // мастер с 2FA и агентами
      await scenario(request, { ...FIRST_RUN, twofactor: { providers: ['authenticator', 'email'], code: '123456' }, capabilities: { clients: true, wrap: true } });
      await open();
      await page.getByLabel('Почта учётной записи').fill('user@example.com');
      await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
      await page.getByRole('button', { name: 'Войти в хранилище' }).click();
      await expect(page.getByRole('heading', { name: 'Код подтверждения' })).toBeVisible();
      await snap('07-wizard-2fa');
      await page.getByLabel('Код', { exact: true }).fill('000000');
      await page.keyboard.press('Enter');
      await expect(page.getByText(/Попытка 2 из 3/)).toBeVisible();
      await snap('08-wizard-2fa-retry');
      await page.getByLabel('Код', { exact: true }).fill('123456');
      await page.keyboard.press('Enter');
      await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
      await snap('09-wizard-agents');
      await page.getByTestId('agent-claude-code').getByRole('button', { name: 'Подключить' }).click();
      await expect(page.getByTestId('agent-claude-code')).toContainText('Перезапустите агента');
      await snap('10-wizard-agents-connected');
      await scenario(request, { ...FIRST_RUN });
      await open();
      await page.getByLabel('Почта учётной записи').fill('user@example.com');
      await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
      await page.getByRole('button', { name: 'Войти в хранилище' }).click();
      await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
      await snap('11-wizard-agents-found');

      // главная
      await scenario(request, { audit: AUDIT_SAMPLE, decisions: DECISIONS, expires_at: '2026-12-19T10:15:00Z' });
      await open();
      await expect(page.getByText('Сейчас ничего не ждёт ответа')).toBeVisible();
      await snap('12-home-empty');
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', method: 'GET', path: '/api/v1/issue/{{vw:Tracker PAT:field:issue}}', timeoutSec: 600 });
      await addApproval(request, { client: 'claude-code', agent: null, item: 'Git token', action: 'exec', host: '', scope: 'exec', command_preview: 'curl -sS -H "PRIVATE-TOKEN: {{vw:Git token:token}}" https://git.example.test/api/v4/projects?membership=true&per_page=100 | jq ".[].path_with_namespace" > projects.txt && cat projects.txt', timeoutSec: 600 });
      await addApproval(request, { client: 'unknown', agent: 'codex', item: 'Deploy key', action: 'write_file', host: '', scope: 'write_file', file_path: 'C:\\work\\projects\\deploy\\.env', template_preview: 'DEPLOY_TOKEN={{vw:Deploy key:password}}\nENV=production', timeoutSec: 600 });
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 20 });
      await expect(page.getByTestId('approval-card')).toHaveCount(4, { timeout: 9000 });
      await snap('13-home-requests');
      await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).scrollIntoViewIfNeeded();
      await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
      await snap('14-home-term-dialog');
      await page.keyboard.press('Escape');

      await scenario(request, { audit: AUDIT_SAMPLE, locked: true, lock_reason: 'expired', lockedRefusals: true });
      await open();
      await expect(page.getByTestId('agent-stopped')).toBeVisible({ timeout: 9000 });
      await snap('15-home-locked-agent-stopped');
      await page.getByLabel('Пароль от хранилища').fill('wrong');
      await page.keyboard.press('Enter');
      await expect(page.getByText('Неверный пароль от хранилища или код подтверждения')).toBeVisible();
      await snap('16-home-locked-error');

      await scenario(request, { audit: AUDIT_SAMPLE, settings: { retention_days: 7, ask_on_first_use: false, bind_host: false, idle_lock_minutes: 0 }, windowOpenedByAgent: 'claude-code', tamperNotice: 'Файл настроек был изменён не через брокер, настройки сброшены к безопасным значениям (спрашивать при первом использовании, привязка к хосту). Проверьте адрес сервера и почту и введите их заново.' });
      await open();
      await expect(page.getByTestId('weakened')).toBeVisible();
      await snap('17-home-weakened-banners');

      // журнал
      await scenario(request, { audit: AUDIT_SAMPLE });
      await open('', '/log');
      await expect(page.getByRole('heading', { name: 'Журнал', level: 1 })).toBeVisible();
      await page.waitForTimeout(200);
      await snap('18-log');
      await page.getByRole('button', { name: '7 дней' }).click();
      await page.getByLabel('Результат').click();
      await snap('19-log-filters-open');
      await page.keyboard.press('Escape');
      await page.getByLabel('Результат').click();
      await page.getByRole('option', { name: 'Отказано', exact: true }).click();
      await page.getByLabel('Поиск').fill('evil');
      await snap('20-log-filtered');
      await scenario(request, { audit: [] });
      await open('', '/log');
      await expect(page.getByText('В журнале пока ничего нет')).toBeVisible();
      await snap('21-log-empty');

      // разрешения
      await scenario(request, { audit: AUDIT_SAMPLE, decisions: DECISIONS });
      await open('', '/permissions');
      await expect(page.getByText('Очень длинное имя записи для проверки переноса строк в списке разрешений').filter({ visible: true }).first()).toBeVisible();
      await snap('22-permissions');
      await page.getByRole('button', { name: 'Отозвать все' }).click();
      await snap('23-permissions-revoke-all');
      await page.keyboard.press('Escape');
      await scenario(request, { decisions: [] });
      await open('', '/permissions');
      await expect(page.getByText('Вы пока ничего не разрешали «всегда»')).toBeVisible();
      await snap('24-permissions-empty');

      // настройки
      await scenario(request, { capabilities: { clients: true, wrap: true } });
      await open('', '/settings');
      await expect(page.getByRole('heading', { name: 'Настройки', level: 1 })).toBeVisible();
      await snap('25-settings');
      await page.locator('[data-expert]').filter({ hasText: 'vaultwarden-mcp-broker open' }).locator('summary').click();
      await snap('26-settings-expert');
      await page.getByRole('switch', { name: 'Привязка к адресу записи' }).click();
      await expect(page.getByTestId('risk-code')).toBeVisible();
      await snap('27-settings-risk-dialog');
      await page.getByRole('dialog').getByLabel('Введите код').fill(CONFIRM_CODE);
      await snap('28-settings-risk-code-typed');
      await page.keyboard.press('Escape');
      await scenario(request, { sessionStale: true });
      await open('', '/settings');
      await page.getByRole('switch', { name: 'Привязка к адресу записи' }).click();
      await expect(page.getByRole('dialog')).toContainText('свежей сессии');
      await snap('29-settings-risk-refused');
      await page.keyboard.press('Escape');

      // другие страницы при ожидающем запросе, мобильная плашка «агент ждёт»
      await scenario(request, { audit: AUDIT_SAMPLE });
      await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', timeoutSec: 600 });
      await open('', '/log');
      await expect(page.getByTestId('waiting-banner')).toBeVisible({ timeout: 9000 });
      await snap('30-waiting-banner-on-log');

      // состояния
      await scenario(request, { delays: { '/api/status': 2500 } });
      await open();
      await expect(page.getByTestId('skeleton')).toBeVisible();
      await snap('31-loading');
      await scenario(request, {});
      await open();
      await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
      await request.post('/__mock/expire');
      await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible({ timeout: 8000 });
      await snap('32-session-expired');
      await page.getByText('Для опытных').click();
      await snap('33-session-expired-expert');
      await scenario(request, { failNext: [{ path: '/api/settings', status: 500, code: 'internal', message: 'Внутренняя ошибка брокера. Повторите действие' }] });
      await open('', '/settings');
      await expect(page.getByRole('alert').filter({ hasText: 'Внутренняя ошибка брокера' })).toBeVisible();
      await snap('34-error-state');
      await scenario(request, { locked: true, failNext: [{ path: '/api/unlock', status: 500, code: 'internal', message: 'Внутренняя ошибка брокера. Повторите действие' }] });
      await open();
      await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
      await page.keyboard.press('Enter');
      await expect(page.getByRole('button', { name: 'Скопировать сведения для поддержки' })).toBeVisible();
      await snap('35-unlock-internal-error');
      await scenario(request, {});
      await open();
      await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
      await page.route('**/api/status', (r) => r.abort('connectionrefused'));
      await expect(page.getByTestId('offline-banner')).toBeVisible({ timeout: 10000 });
      await snap('36-offline-banner');
      await page.unroute('**/api/status');
      await go(page, '/kit');
      await snap('37-kit');
      expect(overflows, 'горизонтальная прокрутка на экранах').toEqual([]);
    });
  }
}
