import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, MOCK_SESSION, noHorizontalScroll, openWindow, scenario, visibleText, watchConsole, spaGo } from './helpers';

test('сессия окна истекла (401): «Окно устарело», следующий шаг без терминала, команда только в «Для опытных» (U-33)', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  await request.post('/__mock/expire');
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible({ timeout: 8000 });
  const problem = page.getByTestId('session-problem');
  await expect(problem).toContainText('Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»');
  expect(await visibleText(page)).not.toMatch(/терминал|vaultwarden-mcp-broker/i);
  await expectVocabulary(page, 'окно устарело');
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  // команда — в раскрывающемся блоке
  const expert = problem.locator('[data-expert]');
  await expect(expert.locator('summary')).toHaveText('Для опытных');
  await expert.locator('summary').click();
  await expect(expert).toContainText('vaultwarden-mcp-broker open');
});

test('без токена и сессии: окно просит открыть его заново из меню «Пуск»', async ({ page, request }) => {
  await scenario(request, { expired: true });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible();
  await expect(page.getByTestId('session-problem')).toContainText('Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»');
});

test('токен недействителен или уже использован: понятный текст, токен убран из адреса сразу', async ({ page, request }) => {
  await scenario(request, {});
  await page.goto('/#token=bad');
  await expect(page.getByRole('heading', { name: 'Окно не открылось' })).toBeVisible();
  await expect(page.getByTestId('session-problem')).toContainText('Ссылка для входа устарела: она действует полминуты и только один раз');
  expect(await visibleText(page)).not.toMatch(/терминал|vaultwarden-mcp-broker/i);
  expect(await page.evaluate(() => location.hash)).toBe('');
});

test('сессия живёт только в памяти вкладки: заголовок X-Broker-Session, не cookie, не хранилище, не адрес (SB-07)', async ({ page, request }) => {
  const seen: { url: string; session: string | undefined; cookie: string | undefined }[] = [];
  page.on('request', (r) => {
    if (r.url().includes('/api/')) seen.push({ url: new URL(r.url()).pathname, session: r.headers()['x-broker-session'], cookie: r.headers().cookie });
  });
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  // обмен токена ушёл без заголовка, всё остальное — с ним и без cookie
  expect(seen.find((x) => x.url === '/api/session')?.session).toBeUndefined();
  const api = seen.filter((x) => x.url !== '/api/session');
  expect(api.length).toBeGreaterThan(1);
  for (const x of api) {
    expect(x.session, x.url).toBe(MOCK_SESSION);
    expect(x.cookie, x.url).toBeUndefined();
  }
  expect(await page.evaluate(() => document.cookie)).toBe('');
  expect(await page.context().cookies()).toHaveLength(0);
  const stored = await page.evaluate(() => JSON.stringify({ l: { ...localStorage }, s: { ...sessionStorage }, u: location.href }));
  expect(stored).not.toContain(MOCK_SESSION);
  // тот же идентификатор в cookie мок не принимает: страница без своей сессии, но с cookie, остаётся без входа
  await page.context().addCookies([{ name: 'sb_session', value: MOCK_SESSION, url: 'http://127.0.0.1:4781' }]);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible();
});

test('токен одноразовый: обновление страницы теряет сессию вкладки, окно просит открыть его заново', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  expect(await page.evaluate(() => location.hash)).toBe('');
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible();
  // повторный вход тем же токеном не проходит (другой адрес, чтобы страница загрузилась заново)
  await page.goto('/?again=1#token=good-token');
  await expect(page.getByRole('heading', { name: 'Окно не открылось' })).toBeVisible();
});

test('загрузка: скелетоны, затем содержимое', async ({ page, request }) => {
  await scenario(request, { delays: { '/api/status': 1200 } });
  await openWindow(page);
  await expect(page.getByTestId('skeleton').first()).toBeVisible();
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible({ timeout: 8000 });
});

test('демон недоступен при первой загрузке: ошибка и повтор', async ({ page, request }) => {
  await scenario(request, {});
  let refused = 0;
  await page.route('**/api/status', (r) => (refused++ < 2 ? r.abort('connectionrefused') : r.continue()));
  await openWindow(page);
  await expect(page.getByRole('alert').filter({ hasText: 'Нет связи с брокером' })).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Повторить' }).click();
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible({ timeout: 8000 });
});

test('связь пропала посреди работы: баннер, последние данные остаются, потом связь возвращается', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  await page.route('**/api/status', (r) => r.abort('connectionrefused'));
  await expect(page.getByTestId('offline-banner')).toContainText('Нет связи с брокером', { timeout: 10000 });
  await expect(page.getByTestId('offline-banner')).toContainText('откройте «Vaultwarden MCP Broker» из меню «Пуск»');
  expect(await visibleText(page)).not.toMatch(/терминал|vaultwarden-mcp-broker/i);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  await page.unroute('**/api/status');
  await expect(page.getByTestId('offline-banner')).toHaveCount(0, { timeout: 10000 });
});

test('нет связи с сервером хранилища: сообщение демона и повтор', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 502, code: 'server_unreachable', message: 'Сервер хранилища недоступен. Проверьте адрес сервера и сеть' }],
  });
  await openWindow(page);
  await page.getByLabel('Пароль от хранилища').fill('correct-horse');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Сервер хранилища недоступен. Проверьте адрес сервера и сеть')).toBeVisible();
  await page.getByLabel('Пароль от хранилища').fill('correct-horse');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
});

test('ограничение администратора: допустимые сроки берутся из политики', async ({ page, request }) => {
  await scenario(request, { locked: true, policy: { max_retention_days: 3, choices: [0, 1, 3], invalid: false }, settings: { retention_days: 7, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0 } });
  await openWindow(page);
  await page.getByLabel('Как долго не спрашивать пароль на этом компьютере').click();
  await expect(page.getByRole('option')).toHaveCount(3);
  await expect(page.getByRole('option', { name: '14 дней' })).toHaveCount(0);
  // 7 в политике нет: предложено ближайшее допустимое
  await page.keyboard.press('Escape');
  await expect(page.getByLabel('Как долго не спрашивать пароль на этом компьютере')).toContainText('3 дня');
});

test('длинные имена не ломают вёрстку', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { server: `https://${'a'.repeat(70)}.example.com`, email: `${'b'.repeat(60)}@example.com` });
  await addApproval(request, { client: 'очень-длинное-имя-агента-без-пробелов-для-проверки-переноса', item: 'Запись '.repeat(12) + 'х'.repeat(60), host: `${'x'.repeat(60)}.example.com`, timeoutSec: 90 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  await noHorizontalScroll(page);
});

test('клавиатура: пробел на переключателе открывает диалог, безопасный ответ в фокусе, Esc возвращает фокус на переключатель', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  const sw = page.getByRole('switch', { name: 'Привязка к адресу записи' });
  await sw.focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('dialog')).toBeVisible();
  // фокус внутри окна, безопасный ответ в фокусе, опасная кнопка недоступна, пока не введён код
  await expect(page.getByRole('button', { name: 'Оставить включённым' })).toBeFocused();
  await expect(page.getByRole('button', { name: 'Всё равно отключить' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(sw).toBeChecked();
  await expect(sw).toBeFocused();
});

test('Tab проходит страницу по порядку, фокус виден сплошной рамкой без прозрачности (U-37)', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { timeoutSec: 290 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  await page.getByRole('button', { name: 'Разрешить один раз' }).focus();
  const ring = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement;
    const s = getComputedStyle(el);
    return { style: s.outlineStyle, width: s.outlineWidth, color: s.outlineColor };
  });
  expect(ring.style).toBe('solid');
  expect(ring.width).toBe('2px');
  // цвет рамки без альфа-канала
  expect(ring.color).toMatch(/^(rgb\(|color\()/);
  expect(ring.color).not.toMatch(/rgba|\/ ?0?\.\d/);
  // порядок Tab: «Разрешить один раз» -> «Запретить» -> «Разрешать всегда»
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Запретить' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: /Разрешать всегда/ })).toBeFocused();
});

test('навигация по разделам клавиатурой и ссылки в шапке', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  for (const [name, h] of [['Журнал', 'Журнал'], ['Разрешения', 'Разрешения'], ['Настройки', 'Настройки'], ['Главная', 'Главная']] as const) {
    await page.getByRole('navigation', { name: 'Разделы' }).getByRole('link', { name }).click();
    await expect(page.getByRole('heading', { name: h, level: 1 })).toBeVisible();
  }
});

test('прямой переход на клиентский маршрут (SPA-fallback): сервер отдаёт страницу, вход — по токену в адресе', async ({ page, request }) => {
  await scenario(request, {});
  await page.goto('/settings#token=good-token');
  await expect(page.getByRole('heading', { name: 'Настройки', level: 1 })).toBeVisible();
  // тот же маршрут без токена: страница та же, но входа нет
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible();
});

test('нет нарушений CSP и ошибок консоли на всех экранах', async ({ page, request }) => {
  test.setTimeout(90_000);
  const bad = watchConsole(page);
  await scenario(request, { auditCount: 30, decisions: [{ id: 'a1', client: 'codex', item: 'X', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }] });
  await addApproval(request, {});
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  for (const p of ['/', '/log', '/permissions', '/settings', '/kit']) {
    await spaGo(page, p);
    await page.waitForLoadState('networkidle');
  }
  await spaGo(page, '/settings');
  await page.getByRole('switch', { name: 'Привязка к адресу записи' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByLabel('Автоблокировка при бездействии').click();
  await page.keyboard.press('Escape');
  expect(bad).toEqual([]);
});

test('доступность и контраст AA на всех экранах (axe)', async ({ page, request }) => {
  test.setTimeout(90_000);
  await scenario(request, {
    auditCount: 12,
    decisions: [{ id: 'a1', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }],
  });
  await addApproval(request, { timeoutSec: 300 });
  await openWindow(page);
  await expect(page.getByTestId('approval-card')).toBeVisible({ timeout: 8000 });
  for (const p of ['/', '/log', '/permissions', '/settings']) {
    await spaGo(page, p);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.waitForTimeout(400);
    const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
    expect(res.violations.map((v) => `${p}: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`)).toEqual([]);
  }
  await scenario(request, { locked: true });
  await spaGo(page, '/');
  await expect(page.getByLabel('Пароль от хранилища')).toBeVisible();
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
  expect(res.violations.map((v) => `locked: ${v.id} ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`)).toEqual([]);
});

test('на 360 px нет горизонтальной прокрутки на всех экранах', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { auditCount: 15, decisions: [{ id: 'a1', client: 'codex', item: 'Deploy key', scope: 'exec', decision: 'allow_always', created: '2026-12-12T18:10:07Z' }] });
  await addApproval(request, { timeoutSec: 300 });
  await openWindow(page);
  for (const p of ['/', '/log', '/permissions', '/settings', '/setup', '/kit']) {
    await spaGo(page, p);
    await expect(page.getByRole('heading').first()).toBeVisible();
    await noHorizontalScroll(page);
  }
});
