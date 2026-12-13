import { expect, test, type Page } from '@playwright/test';
import type { Stack } from './global-setup';

// Настоящий демон: окно открывается по одноразовому токену, как делает `vaultwarden-mcp-broker open`; агента изображает
// управляющий сервер dev_stack (POST /resolve ждёт ответа пользователя в окне). Демон видит в цепочке процессов
// «Claude Code» (dev_stack подставляет её), поэтому карточки клиента `claude-code` подтверждены, а чужого имени — нет.
// Сессия окна живёт только в памяти вкладки и уходит заголовком X-Broker-Session: обращения к API из теста берут её
// из запросов самой страницы. Тесты идут по порядку и зависят друг от друга: мастер, подтверждения, разрешения,
// журнал, срок, блокировка, настройки, раздача.
test.describe.configure({ mode: 'serial' });

const stack = (): Stack => JSON.parse(process.env.DEV_STACK ?? '{}') as Stack;

async function ctl<T = Record<string, unknown>>(path: string, body: unknown = {}): Promise<T> {
  const r = await fetch(`${stack().control}${path}`, path === '/state' ? { method: 'GET' } : { method: 'POST', body: JSON.stringify(body) });
  return (await r.json()) as T;
}

const sessions = new WeakMap<Page, string>();

async function openWindow(page: Page, view = 'status', route = '') {
  const { url } = await ctl<{ url: string }>('/login', { view });
  await page.goto(route ? url.replace('/#', `${route}#`) : url);
}

/** Запрос к API от имени страницы: сессия берётся из заголовка, который страница сама шлёт. */
async function api<T = unknown>(page: Page, path: string, init: { method?: string; body?: unknown } = {}): Promise<{ status: number; body: T }> {
  await expect.poll(() => sessions.get(page) ?? '', { message: 'страница ещё не прислала сессию' }).not.toBe('');
  const sid = sessions.get(page) as string;
  return page.evaluate(
    async ({ path: p, sid: s, init: i }) => {
      const r = await fetch(`/api${p}`, {
        method: i.method ?? 'GET',
        headers: { 'X-Broker-Session': s, ...(i.body ? { 'Content-Type': 'application/json' } : {}) },
        body: i.body ? JSON.stringify(i.body) : undefined,
      });
      return { status: r.status, body: (await r.json()) as never };
    },
    { path, sid, init },
  );
}

let callId = 100;

/** Агент просит значение: запрос идёт в демон, пока пользователь не ответит в окне. У каждого вызова свой номер: «один раз» действует на один вызов. */
function agentAsks(item: string, over: Record<string, unknown> = {}) {
  return ctl<{ ok: boolean; value?: string; error?: string }>('/resolve', { client: 'claude-code', item, field: 'password', action: 'exec', call_id: callId++, ...over });
}

const consoleErrors: string[] = [];
test.beforeEach(({ page }) => {
  page.on('request', (r) => {
    const s = r.headers()['x-broker-session'];
    if (s) sessions.set(page, s);
  });
  page.on('console', (m) => {
    // ожидаемые ответы 4xx (неверный пароль, окно устарело) браузер пишет как «Failed to load resource»: это не ошибка страницы
    if (/failed to load resource/i.test(m.text())) return;
    if (m.type() === 'error' || /content security policy/i.test(m.text())) consoleErrors.push(`${m.type()}: ${m.text()}`);
  });
  page.on('pageerror', (e) => consoleErrors.push(String(e)));
});

async function unlockWith2fa(page: Page, code = stack().totp ?? '') {
  await page.getByLabel('Пароль от хранилища').fill(stack().password);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Код подтверждения' })).toBeVisible();
  await page.getByLabel('Код', { exact: true }).fill(code);
  await page.keyboard.press('Enter');
}

interface Status {
  state: string;
  expires_at: string | null;
  retention_days: number | null;
  memory_only: boolean;
  policy: { default_server?: string };
  protection: { ask_on_first_use: boolean; bind_host: boolean };
}
const apiStatus = async (page: Page) => (await api<Status>(page, '/status')).body;

test('мастер первого запуска: одна форма, проверка адреса, пароль с 2FA и срок 14 дней', async ({ page }) => {
  await openWindow(page);
  // демон встраивает интерфейс: токен убран из адреса, мастер открылся сам
  await expect(page.getByRole('heading', { name: 'Подключение брокера', level: 1 })).toBeVisible();
  expect(await page.evaluate(() => location.hash)).toBe('');
  // адрес по умолчанию из политики администратора в этом прогоне не задан
  await expect(page.getByLabel('Адрес хранилища')).toHaveValue('');
  await page.getByLabel('Адрес хранилища').fill(stack().vault_url);
  await page.getByLabel('Почта учётной записи').fill(stack().email);
  await page.getByLabel('Как долго не спрашивать пароль на этом компьютере').click();
  await page.getByRole('option', { name: '14 дней' }).click();
  // неверный пароль: адрес проверен, понятная ошибка демона, поле очищено
  await page.getByLabel('Пароль от хранилища').fill('not-the-password');
  const check = page.waitForResponse((r) => r.url().endsWith('/api/server/check'));
  await page.keyboard.press('Enter');
  const checked = (await (await check).json()) as { reachable: boolean; kind: string };
  expect(checked).toMatchObject({ reachable: true, kind: 'vaultwarden' });
  await expect(page.getByText('Неверный пароль от хранилища или код подтверждения')).toBeVisible();
  await expect(page.getByLabel('Пароль от хранилища')).toHaveValue('');

  await page.getByLabel('Пароль от хранилища').fill(stack().password);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Код подтверждения' })).toBeVisible();
  await expect(page.getByText('Хранилище просит второй раз подтвердить, что это вы.')).toBeVisible();
  // неверный код, затем верный
  await page.getByLabel('Код', { exact: true }).fill('000000');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Код не подошёл. Введите код ещё раз. Попытка 2 из 3.')).toBeVisible();
  await page.getByLabel('Код', { exact: true }).fill(stack().totp ?? '');
  await page.keyboard.press('Enter');

  // шаг 2: демон без установщика, агенты показаны без ошибок и без «скоро»
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
  await expect(page.getByTestId('agents-found')).toBeVisible();
  await expect(page.getByText('Скоро')).toHaveCount(0);
  await expect(page.getByTestId('wizard-check')).toContainText('Проверьте, что всё работает');
  await page.getByRole('button', { name: 'Перейти на главную' }).click();
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toBeVisible();
  await expect(page.getByText(/Готово: хранилище разблокировано до/)).toBeVisible();

  const st = await apiStatus(page);
  expect(st).toMatchObject({ state: 'unlocked', retention_days: 14, memory_only: false });
  const exp = new Date(st.expires_at as string);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toContainText(String(exp.getUTCDate()).padStart(2, '0'));
  await expect(page.getByTestId('status-card')).toContainText(stack().email);
});

test('проверка адреса: пароль не уходит, недоступный и неверный адрес — понятные ответы', async ({ page }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  const ok = await api<{ reachable: boolean; kind: string; message: string }>(page, '/server/check', { method: 'POST', body: { server: stack().vault_url } });
  expect(ok.body).toMatchObject({ reachable: true, kind: 'vaultwarden', message: 'Сервер найден: это хранилище паролей Vaultwarden' });
  const down = await api<{ reachable: boolean; message: string }>(page, '/server/check', { method: 'POST', body: { server: 'https://127.0.0.1:1' } });
  expect(down.body.reachable).toBe(false);
  expect(down.body.message).toContain('Сервер не отвечает');
  const bad = await api<{ error: { code: string; field: string } }>(page, '/server/check', { method: 'POST', body: { server: 'http://example.com' } });
  expect(bad).toMatchObject({ status: 400, body: { error: { code: 'invalid_field', field: 'server' } } });
});

test('подтверждение: что именно, «один раз», «запретить», «всегда» только для сайта и повторное использование без вопроса', async ({ page }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();

  // команда: один раз, «Всегда» нет
  const once = agentAsks('spike-broker-test', { details: { command_preview: 'echo {{vw:spike-broker-test}} | tee /tmp/x' } });
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible({ timeout: 10_000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code просит запустить команду с вашим паролем «spike-broker-test»');
  await expect(card.getByRole('group', { name: 'Команда' })).toContainText('echo {{vw:spike-broker-test}} | tee /tmp/x');
  await expect(card.getByTestId('countdown')).toContainText('Осталось');
  await expect(card.getByTestId('trust-note')).toHaveCount(0);
  await expect(card.getByRole('button', { name: /Разрешать всегда/ })).toHaveCount(0);
  await card.getByRole('button', { name: 'Разрешить один раз' }).click();
  expect(await once).toMatchObject({ ok: true, value: 'pw-VALUE-1' });
  await expect(card).toHaveCount(0, { timeout: 10_000 });

  // запретить; другое имя агента при найденном Claude Code — плашка
  const denied = agentAsks('with-item-key', { client: 'codex' });
  await expect(card).toContainText('Codex просит запустить команду', { timeout: 10_000 });
  await expect(card.getByTestId('trust-note')).toContainText('нашёл запущенным «Claude Code»');
  await card.getByRole('button', { name: 'Запретить' }).click();
  expect(await denied).toMatchObject({ ok: false });
  await expect(card).toHaveCount(0, { timeout: 10_000 });

  // сайт: «всегда» предлагается для адреса, второй раз вопроса нет
  const http = { action: 'http_request', host: 'api.example.test', details: { scheme: 'https', method: 'GET', path: '/v1/{{vw:with-item-key}}/x' } };
  const always = agentAsks('with-item-key', http);
  await expect(card).toBeVisible({ timeout: 10_000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code просит отправить запрос на api.example.test с вашим паролем «with-item-key»');
  await expect(card.getByRole('group', { name: 'Запрос' })).toHaveText('GET api.example.test/v1/{{vw:with-item-key}}/x');
  const alwaysButton = card.getByRole('button', { name: /Разрешать всегда/ });
  await expect(alwaysButton).toContainText('для api.example.test');
  await alwaysButton.click();
  expect(await always).toMatchObject({ ok: true, value: 'pw-ik' });
  expect(await agentAsks('with-item-key', http)).toMatchObject({ ok: true, value: 'pw-ik' });
  await expect(card).toHaveCount(0);

  // решение «всегда» не принимается для команды, даже если запросить его мимо окна
  const exec = agentAsks('with-item-key');
  await expect(card).toBeVisible({ timeout: 10_000 });
  const id = (await api<{ approvals: { id: string; always_allowed: boolean }[] }>(page, '/approvals')).body.approvals[0];
  expect(id?.always_allowed).toBe(false);
  const forced = await api<{ error: { code: string; field: string } }>(page, `/approvals/${id?.id}`, { method: 'POST', body: { decision: 'allow_always' } });
  expect(forced).toMatchObject({ status: 400, body: { error: { code: 'invalid_field', field: 'decision' } } });
  await card.getByRole('button', { name: 'Запретить' }).click();
  expect(await exec).toMatchObject({ ok: false });
});

test('разрешения: решение «всегда» видно с последним использованием, отзывается, после отзыва агента спросят снова', async ({ page }) => {
  await openWindow(page, 'status', '/permissions');
  const rows = page.getByTestId('decision-rows').getByRole('row');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Claude Code');
  await expect(rows.first()).toContainText('with-item-key');
  await expect(rows.first()).toContainText('api.example.test');
  // использование «всегда» пишет движок брокера, а в этом стенде движка нет: журнал пуст, столбец честно говорит об этом
  await expect(rows.first().getByTestId('last-used')).toHaveText('Не найдено в журнале', { timeout: 10_000 });
  await rows.first().getByRole('button', { name: /Отозвать/ }).click();
  await expect(page.getByText('Вы пока ничего не разрешали «всегда»')).toBeVisible();

  // спросят снова
  const ask = agentAsks('with-item-key', { action: 'http_request', host: 'api.example.test', details: { scheme: 'https', method: 'GET', path: '/v1/x' } });
  await page.getByRole('link', { name: 'Главная' }).click();
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible({ timeout: 10_000 });
  await card.getByRole('button', { name: 'Разрешить один раз' }).click();
  expect(await ask).toMatchObject({ ok: true });
});

test('время на ответ вышло: красный отсчёт, агент получает отказ, карточка исчезает', async ({ page }) => {
  await openWindow(page);
  const ask = agentAsks('spike-broker-test', { client: 'qwen-code' });
  const card = page.getByTestId('approval-card');
  const early = await Promise.race([ask, page.waitForTimeout(2500).then(() => null)]);
  expect(early, `агент получил ответ раньше вопроса: ${JSON.stringify(early)}`).toBeNull();
  await expect(card).toContainText('Qwen Code', { timeout: 10_000 });
  // в этом прогоне демон ждёт 15 секунд: последние 30 секунд уже красные
  await expect(card.locator('[data-urgent="true"]')).toBeVisible();
  const res = await ask;
  expect(res.ok).toBe(false);
  expect(res.error ?? '').toContain('approval_timeout');
  await expect(card).toHaveCount(0, { timeout: 10_000 });
});

test('журнал: решения, разблокировка и отказы без значений секретов; фильтр и поиск', async ({ page }) => {
  await openWindow(page, 'status', '/log');
  const body = page.getByTestId('journal-rows');
  await expect(body.getByRole('row').first()).toBeVisible();
  await expect(body).toContainText('Ответ на запрос агента');
  await expect(body).toContainText('Хранилище разблокировано');
  await expect(body).toContainText('Claude Code');
  await expect(body).toContainText('Codex');
  await expect(body).toContainText('Отказано');
  await expect(body).toContainText('Пользователь не ответил');
  await expect(body).toContainText('spike-broker-test (пароль)');
  // значения паролей фейкового хранилища в журнале и странице отсутствуют
  const text = await page.locator('body').innerText();
  for (const secret of ['pw-VALUE-1', 'pw-ik', stack().password]) expect(text).not.toContain(secret);
  const log = JSON.stringify((await api(page, '/audit')).body);
  for (const secret of ['pw-VALUE-1', 'pw-ik', stack().password]) expect(log).not.toContain(secret);

  // фильтр по агенту, по результату и поиск
  await page.getByLabel('Агент').click();
  await page.getByRole('option', { name: 'Codex' }).click();
  await expect(body.getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Сбросить фильтры' }).first().click();
  await page.getByLabel('Результат').click();
  await page.getByRole('option', { name: 'Пользователь не ответил' }).click();
  await expect(body.getByRole('row')).not.toHaveCount(0);
  await expect(body).not.toContainText('Отказано');
  await page.getByRole('button', { name: 'Сбросить фильтры' }).first().click();
  await page.getByLabel('Поиск').fill('qwen');
  await expect(body).toContainText('Qwen Code');
  await expect(body.getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);
});

test('срок: сократить с 14 до 3 дней, затем до перезапуска', async ({ page }) => {
  await openWindow(page);
  await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
  await page.getByLabel(/Запомнить пароль не дольше/).click();
  await expect(page.getByRole('option', { name: '30 дней' })).toHaveCount(0);
  await page.getByRole('option', { name: '3 дня' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect.poll(async () => (await apiStatus(page)).retention_days).toBe(3);

  await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
  await page.getByLabel(/Запомнить пароль не дольше/).click();
  await page.getByRole('option', { name: 'Пока не перезагружу компьютер' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByRole('heading', { name: 'Хранилище разблокировано до перезапуска брокера' })).toBeVisible();
  expect(await apiStatus(page)).toMatchObject({ memory_only: true, expires_at: null });
});

test('блокировка: индикатор в шапке, агент получает отказ, разблокировка с 2FA возвращает доступ', async ({ page }) => {
  await openWindow(page);
  await page.getByRole('button', { name: 'Заблокировать сейчас' }).click();
  await expect(page.getByRole('heading', { name: 'Нужен пароль от хранилища' })).toBeVisible();
  await expect(page.getByTestId('lock-reason')).toContainText('Вы заблокировали хранилище');
  await expect(page.getByTestId('locked-indicator')).toBeVisible();
  expect((await ctl<{ unlocked: boolean }>('/state')).unlocked).toBe(false);
  const refused = await agentAsks('spike-broker-test');
  expect(refused.ok).toBe(false);

  // три действия: ввести пароль, Enter, код, Enter
  await unlockWith2fa(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  expect((await ctl<{ unlocked: boolean }>('/state')).unlocked).toBe(true);
  await expect(page.getByTestId('locked-indicator')).toHaveCount(0);
  // выбран срок по умолчанию из настроек (его сохранил мастер: 14 дней)
  expect(await apiStatus(page)).toMatchObject({ retention_days: 14 });
});

test('настройки: отключение вопроса требует код из окна, действует, метка «Защита ослаблена»', async ({ page }) => {
  await openWindow(page, 'status', '/settings');
  const ask = page.getByRole('switch', { name: 'Спрашивать при первом использовании записи' });
  await expect(ask).toBeChecked();
  await ask.click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('без вашего ведома');
  // демон выдал код, окно его показало; без ввода кнопка недоступна
  const code = ((await dlg.getByTestId('risk-code').innerText()) ?? '').replace(/\s+/g, '');
  expect(code).toMatch(/^\d{6}$/);
  await expect(dlg.getByRole('button', { name: 'Всё равно отключить' })).toBeDisabled();
  // без кода демон не принимает изменение и в обход окна
  const raw = await api<{ error: { code: string } }>(page, '/settings', { method: 'PUT', body: { ask_on_first_use: false } });
  expect(raw).toMatchObject({ status: 409, body: { error: { code: 'confirmation_required' } } });
  await dlg.getByLabel('Введите код').fill(code);
  await dlg.getByRole('button', { name: 'Всё равно отключить' }).click();
  await expect(ask).not.toBeChecked();
  expect((await apiStatus(page)).protection.ask_on_first_use).toBe(false);

  // вопроса больше нет: значение выдаётся сразу
  const res = await agentAsks('with-item-key', { client: 'codex' });
  expect(res).toMatchObject({ ok: true, value: 'pw-ik' });

  await page.getByRole('link', { name: 'Главная' }).click();
  await expect(page.getByTestId('weakened')).toContainText('Защита ослаблена');
  await page.getByRole('link', { name: 'Настройки' }).click();
  await ask.click();
  await expect(ask).toBeChecked();
  await page.getByRole('link', { name: 'Журнал' }).click();
  await expect(page.getByTestId('journal-rows')).toContainText('Изменение настроек');
  await expect(page.getByTestId('weakened')).toHaveCount(0);
});

test('раздача интерфейса и сессия: маршруты SPA, заголовки, закрытый API, заголовок X-Broker-Session вместо cookie', async ({ page, request }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  const base = stack().window;
  // клиентский маршрут по прямому адресу отдаёт страницу
  const r = await request.get(`${base}/settings`);
  expect(r.status()).toBe(200);
  expect(r.headers()['content-type']).toContain('text/html');
  expect(await r.text()).toContain('<div id="root">');
  for (const [k, v] of Object.entries({ 'x-frame-options': 'DENY', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer' })) {
    expect(r.headers()[k]).toBe(v);
  }
  const csp = r.headers()['content-security-policy'];
  expect(csp).toContain("script-src 'self'");
  expect(csp).toContain("style-src 'self'");
  expect(csp).not.toContain('unsafe-inline');
  const html = await (await request.get(`${base}/`)).text();
  expect(html).not.toMatch(/<script(?![^>]*\bsrc=)[^>]*>\s*\S/);
  expect(html).not.toMatch(/(src|href)="https?:\/\//);
  expect((await request.get(`${base}/assets/no-such-file.js`)).status()).toBe(404);
  expect((await request.get(`${base}/../Cargo.toml`)).status()).toBeGreaterThanOrEqual(400);

  // API без сессии закрыт, текст понятный и без терминала
  const a = await request.get(`${base}/api/status`);
  expect(a.status()).toBe(401);
  const msg = ((await a.json()) as { error: { message: string } }).error.message;
  expect(msg).toContain('«Vaultwarden MCP Broker»');
  expect(msg).not.toMatch(/vaultwarden-mcp-broker|терминал/i);

  // SB-07: тот же идентификатор в cookie не принимается, в заголовке принимается; предварительный запрос CORS отклонён
  const sid = sessions.get(page) as string;
  expect(sid).toMatch(/^[0-9a-f]{64}$/);
  expect((await request.get(`${base}/api/status`, { headers: { cookie: `sb_session=${sid}; sb_session_${new URL(base).port}=${sid}` } })).status()).toBe(401);
  expect((await request.get(`${base}/api/status`, { headers: { 'x-broker-session': sid } })).status()).toBe(200);
  const pre = await request.fetch(`${base}/api/status`, {
    method: 'OPTIONS',
    headers: { origin: 'http://evil.example', 'access-control-request-method': 'GET', 'access-control-request-headers': 'x-broker-session' },
  });
  expect(pre.status()).toBe(403);
  expect(pre.headers()['access-control-allow-origin']).toBeUndefined();
  // в браузере сессии нет ни в cookie, ни в хранилищах
  expect(await page.context().cookies()).toHaveLength(0);
  expect(await page.evaluate(() => JSON.stringify({ c: document.cookie, l: { ...localStorage }, s: { ...sessionStorage } }))).not.toContain(sid);

  // обновление страницы теряет сессию вкладки: «Окно устарело», без терминала
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('session-problem')).toContainText('Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»');
});

test('выход из сессии: сессия перестаёт действовать, страница просит открыть окно заново', async ({ page, request }) => {
  await openWindow(page);
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано/ })).toBeVisible();
  const sid = sessions.get(page) as string;
  await api(page, '/session', { method: 'DELETE' });
  await expect(page.getByRole('heading', { name: 'Окно устарело' })).toBeVisible({ timeout: 10_000 });
  expect((await request.get(`${stack().window}/api/status`, { headers: { 'x-broker-session': sid } })).status()).toBe(401);
});

test('за весь прогон нет нарушений CSP и ошибок консоли', () => {
  expect(consoleErrors).toEqual([]);
});
