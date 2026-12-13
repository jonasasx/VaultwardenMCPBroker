import { expect, test } from '@playwright/test';
import { CONFIRM_CODE, expectVocabulary, mockState, noHorizontalScroll, openWindow, scenario } from './helpers';

// Журнал, разрешения, настройки.

test('журнал: таблица, подгрузка по страницам, фильтры по агенту и дате', async ({ page, request }) => {
  await scenario(request, { auditCount: 260 });
  await openWindow(page, '', '/log');
  await expect(page.getByRole('heading', { name: 'Журнал', level: 1 })).toBeVisible();
  const rows = page.getByTestId('journal-rows').getByRole('row');
  await expect(rows).toHaveCount(50);
  await expect(page.locator('th')).toHaveText(['Время', 'Агент', 'Запись', 'Адрес', 'Действие', 'Результат']);
  await expect(page.getByTestId('journal-rows')).toContainText('Tracker example (пароль)');
  await expect(page.getByTestId('journal-rows')).toContainText('tracker.example.test/api/v1/issue/');
  await expect(page.getByTestId('journal-rows')).toContainText('Ответ сайта: 200');
  await expect(page.getByText('Показано 50 из 200 загруженных')).toBeVisible();

  const more = page.getByRole('button', { name: 'Показать ещё' });
  await more.click();
  await expect(rows).toHaveCount(100);
  await more.click();
  await more.click();
  await expect(rows).toHaveCount(200);
  // записи кончились в загруженной части: запрос с большим limit
  await more.click();
  await expect(rows).toHaveCount(250);
  expect((await mockState(request)).calls.some((c) => /limit=400/.test(c.path))).toBeTruthy();
  await more.click();
  await expect(page.getByText('Дальше записей нет')).toBeVisible();

  // фильтр по агенту
  await page.getByLabel('Агент').click();
  await page.getByRole('option', { name: 'Codex' }).click();
  const n = await rows.count();
  expect(n).toBeGreaterThan(10);
  expect(n).toBeLessThan(250);
  await expect(page.getByTestId('journal-rows').getByRole('cell', { name: 'Claude Code' })).toHaveCount(0);

  // фильтр по дате «С даты» в будущем: пусто и понятный выход
  await page.getByRole('button', { name: 'Сбросить фильтры' }).first().click();
  await page.getByLabel('С даты').fill('2099-01-01');
  await expect(page.getByText('По этим фильтрам ничего не нашлось')).toBeVisible();
  await page.getByRole('button', { name: 'Сбросить фильтры' }).last().click();
  await expect(rows.first()).toBeVisible();
});

test('журнал: пресеты дат, фильтр по результату, поиск, CSV', async ({ page, request }) => {
  const now = Date.now();
  const ago = (min: number) => new Date(now - min * 60_000).toISOString().replace(/\.\d{3}Z$/, 'Z');
  const day = 24 * 60;
  await scenario(request, {
    audit: [
      { t: ago(5), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/myself', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 200 },
      { t: ago(8), tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/api/v1/issue/X-1', placeholders: ['Tracker example:password'], decision: 'uri_match', status: 'ok', http_status: 404 },
      { t: ago(20), tool: 'http_request', client: 'codex', agent: 'codex', method: 'POST', host: 'evil.example', path: '/collect', placeholders: ['Tracker example:password'], decision: 'deny', status: 'denied', error: 'denied host' },
      { t: ago(30), tool: 'approval', client: 'codex', agent: 'codex', action: 'exec', placeholders: ['Deploy key:password'], decision: 'timeout', status: 'timeout', note: 'exec' },
      { t: ago(40), tool: 'http_request', client: 'claude-code', agent: 'claude-code', status: 'error', error: 'secret locked', ref: 'Git token:token' },
      { t: ago(day * 3), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['Старая запись:password'], decision: 'allow_always_stored', status: 'ok' },
      { t: ago(day * 20), tool: 'exec', client: 'qwen-code', agent: 'qwen-code', placeholders: ['Очень старая запись:password'], decision: 'allow_always_stored', status: 'ok' },
    ],
  });
  await openWindow(page, '', '/log');
  const rows = page.getByTestId('journal-rows').getByRole('row');
  await expect(rows).toHaveCount(7);
  // HTTP-статус виден
  await expect(rows.filter({ hasText: 'X-1' })).toContainText('Ответ сайта: 404');

  // пресеты дат
  await page.getByRole('button', { name: 'Сегодня' }).click();
  await expect(page.getByRole('button', { name: 'Сегодня' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByLabel('С даты')).not.toHaveValue('');
  await page.getByRole('button', { name: '7 дней' }).click();
  await expect(rows.filter({ hasText: 'Старая запись' })).toHaveCount(1);
  await expect(rows.filter({ hasText: 'Очень старая запись' })).toHaveCount(0);
  await page.getByRole('button', { name: '30 дней' }).click();
  await expect(rows.filter({ hasText: 'Очень старая запись' })).toHaveCount(1);
  await page.getByRole('button', { name: '30 дней' }).click();
  await expect(page.getByLabel('С даты')).toHaveValue('');

  // фильтр по результату
  await page.getByLabel('Результат').click();
  await page.getByRole('option', { name: 'Отказано', exact: true }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('evil.example/collect');
  await page.getByLabel('Результат').click();
  await page.getByRole('option', { name: 'Пользователь не ответил' }).click();
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Результат').click();
  await page.getByRole('option', { name: 'Хранилище было заблокировано' }).click();
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('Git token (поле «token»)');
  await page.getByRole('button', { name: 'Сбросить фильтры' }).first().click();
  await expect(rows).toHaveCount(7);

  // поиск
  await page.getByLabel('Поиск').fill('evil');
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Поиск').fill('404');
  await expect(rows).toHaveCount(1);
  await page.getByLabel('Поиск').fill('tracker example');
  await expect(rows).toHaveCount(3);
  await page.getByLabel('Поиск').fill('такого нет');
  await expect(page.getByText('По этим фильтрам ничего не нашлось')).toBeVisible();
  await page.getByRole('button', { name: 'Сбросить фильтры' }).first().click();

  // CSV
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Скачать CSV' }).click()]);
  expect(download.suggestedFilename()).toMatch(/^журнал-брокера-\d{4}-\d{2}-\d{2}\.csv$/);
  const path = await download.path();
  const fs = await import('node:fs');
  const csv = fs.readFileSync(path, 'utf8');
  expect(csv.split('\r\n')[0]).toContain('"Время","Агент","Запись","Адрес","Действие","Результат","HTTP"');
  expect(csv).toContain('evil.example/collect');
  expect(csv).toContain('"404"');
});

test('журнал: пустое состояние и ошибка с повтором', async ({ page, request }) => {
  await scenario(request, { audit: [] });
  await openWindow(page, '', '/log');
  await expect(page.getByText('В журнале пока ничего нет')).toBeVisible();

  await scenario(request, { failNext: [{ path: '/api/audit', status: 500, code: 'internal', message: 'Внутренняя ошибка брокера. Повторите действие' }] });
  await page.goto('/log?again=1#token=good-token');
  await expect(page.getByRole('alert').filter({ hasText: 'Внутренняя ошибка брокера' })).toBeVisible();
  await page.getByRole('button', { name: 'Повторить' }).click();
  await expect(page.getByText('В журнале пока ничего нет')).toBeVisible();
});

test('журнал на узком экране: карточки вместо таблицы, без горизонтальной прокрутки', async ({ page, request }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await scenario(request, { auditCount: 20 });
  await openWindow(page, '', '/log');
  await expect(page.getByTestId('journal-cards').getByRole('listitem').first()).toBeVisible();
  await expect(page.getByRole('table')).toBeHidden();
  await noHorizontalScroll(page);
});

test('разрешения: «Любые команды», последнее использование, отзыв одного и всех, пустое состояние', async ({ page, request }) => {
  const used = new Date(Date.now() - 2 * 3600_000).toISOString().replace(/\.\d{3}Z$/, 'Z');
  await scenario(request, {
    audit: [{ t: used, tool: 'http_request', client: 'claude-code', agent: 'claude-code', method: 'GET', host: 'tracker.example.test', path: '/x', placeholders: ['Tracker example:password'], decision: 'allow_always_stored', status: 'ok', http_status: 200 }],
    decisions: [
      { id: 'a1', client: 'claude-code', item: 'Tracker example', scope: 'http:tracker.example.test', decision: 'allow_always', created: '2026-12-12T18:10:07Z' },
      { id: 'a2', client: 'codex', item: 'Запись с очень длинным названием, которое не помещается в одну строку и должно переноситься аккуратно без поломки вёрстки', scope: 'exec', decision: 'allow_always', created: '2026-12-11T09:00:00Z' },
      { id: 'a3', client: 'codex', item: 'Deploy key', scope: 'write_file', decision: 'allow_always', created: '2026-12-10T09:00:00Z' },
    ],
  });
  await openWindow(page, '', '/permissions');
  const rows = page.getByTestId('decision-rows').getByRole('row');
  await expect(rows).toHaveCount(3);
  await expect(page.locator('th')).toHaveText(['Агент', 'Запись', 'Адрес или действие', 'Когда выдано', 'Последнее использование', 'Действия']);
  await expect(rows.first()).toContainText('Claude Code');
  await expect(rows.first()).toContainText('tracker.example.test');
  await expect(rows.first()).toContainText('12 декабря 2026, 18:10');
  await expect(rows.first().getByTestId('last-used')).not.toHaveText('Не найдено в журнале');
  await expect(rows.first().getByTestId('last-used')).toContainText('2026');
  await expect(rows.nth(1)).toContainText('запуск команд');
  await expect(rows.nth(1)).toContainText('Любые команды');
  await expect(rows.nth(1).getByTestId('last-used')).toHaveText('Не найдено в журнале');
  await expect(rows.nth(2)).toContainText('Любые файлы');

  await rows.first().getByRole('button', { name: /Отозвать/ }).click();
  await expect(page.getByText('Разрешение отозвано: Claude Code, запись «Tracker example»')).toBeVisible();
  await expect(rows).toHaveCount(2);

  await page.getByRole('button', { name: 'Отозвать все' }).click();
  await expect(page.getByRole('dialog')).toContainText('Брокер забудет все ответы «Разрешать всегда» (2)');
  await page.getByRole('dialog').getByRole('button', { name: 'Отозвать все' }).click();
  await expect(page.getByText('Вы пока ничего не разрешали «всегда»')).toBeVisible();
  expect((await mockState(request)).decisions).toHaveLength(0);
});

test('настройки: отключение защиты требует код из окна; Esc и «Оставить включённым» ничего не меняют', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('heading', { name: 'Настройки', level: 1 })).toBeVisible();
  await expect(page.getByTestId('about')).toContainText('0.1.0');
  await expect(page.getByTestId('about')).toContainText('Claude Code, Codex');

  const ask = page.getByRole('switch', { name: 'Спрашивать при первом использовании записи' });
  await expect(ask).toBeChecked();
  await ask.click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('любой агент на этом компьютере сможет использовать любую запись');
  // код показан в окне
  await expect(dlg.getByTestId('risk-code')).toHaveText('482 917');
  const confirm = dlg.getByRole('button', { name: 'Всё равно отключить' });
  await expect(confirm).toBeDisabled();
  // Esc — отказ, настройка остаётся включённой
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  await expect(ask).toBeChecked();
  await ask.click();
  await page.getByRole('button', { name: 'Оставить включённым' }).click();
  await expect(ask).toBeChecked();
  expect((await mockState(request)).settings).toMatchObject({ ask_on_first_use: true });

  // неверный код не открывает кнопку, верный открывает; в запрос уходит confirm_code
  await ask.click();
  await dlg.getByLabel('Введите код').fill('111 111');
  await expect(confirm).toBeDisabled();
  await dlg.getByLabel('Введите код').fill(CONFIRM_CODE);
  await expect(confirm).toBeEnabled();
  await confirm.click();
  await expect(ask).not.toBeChecked();
  const st = await mockState(request);
  expect(st.settings).toMatchObject({ ask_on_first_use: false });
  expect(st.calls.filter((c) => c.path === '/api/settings/confirm' && c.method === 'POST')).toHaveLength(3);
  expect(st.calls.find((c) => c.method === 'PUT' && c.path === '/api/settings' && c.body.ask_on_first_use === false)?.body).toMatchObject({ confirm_code: CONFIRM_CODE });
  // включить обратно — без кода
  await ask.click();
  await expect(ask).toBeChecked();

  const bind = page.getByRole('switch', { name: 'Привязка к адресу записи' });
  await bind.click();
  await expect(page.getByRole('dialog')).toContainText('сможет отправить пароль из записи на любой адрес');
  await page.getByRole('dialog').getByLabel('Введите код').fill(CONFIRM_CODE);
  await page.getByRole('button', { name: 'Всё равно отключить' }).click();
  await expect(bind).not.toBeChecked();

  await page.getByLabel('Срок хранения пароля по умолчанию').click();
  await page.getByRole('option', { name: '3 дня' }).click();
  await page.getByLabel('Автоблокировка при бездействии').click();
  await page.getByRole('option', { name: 'Через 30 мин' }).click();
  await expect.poll(async () => (await mockState(request)).settings).toMatchObject({ retention_days: 3, idle_lock_minutes: 30, bind_host: false });

  // пока хранилище разблокировано, адрес и почту не меняют
  await expect(page.getByLabel('Адрес хранилища')).toBeDisabled();
  await expect(page.getByText('сначала заблокируйте хранилище')).toBeVisible();
  // и защита теперь ослаблена: метка на главной
  await page.getByRole('link', { name: 'Главная' }).click();
  await expect(page.getByTestId('weakened')).toContainText('пароль можно отправить на любой адрес');
});

test('настройки: сессия старше 10 минут — диалог говорит, как открыть окно заново, кнопка недоступна', async ({ page, request }) => {
  await scenario(request, { sessionStale: true });
  await openWindow(page, '', '/settings');
  await page.getByRole('switch', { name: 'Привязка к адресу записи' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('требует свежей сессии окна (не старше 10 минут)');
  await expect(dlg).toContainText('меню «Пуск» → «Vaultwarden MCP Broker»');
  await expect(dlg.getByRole('button', { name: 'Всё равно отключить' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('switch', { name: 'Привязка к адресу записи' })).toBeChecked();
});

test('настройки: один «Заблокировать сейчас» вместо двух, смена адреса на заблокированном с подтверждением', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('button', { name: 'Выйти из хранилища' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Заблокировать сейчас' }).click();
  await expect(page.getByText('Хранилище заблокировано. Чтобы продолжить, введите пароль от хранилища на главной странице.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Заблокировать сейчас' })).toHaveCount(0);

  const server = page.getByLabel('Адрес хранилища');
  await expect(server).toBeEnabled();
  await server.fill('http://plain.example.com');
  await page.getByRole('button', { name: 'Сохранить' }).click();
  await expect(page.getByText('Адрес сервера должен начинаться с https://')).toBeVisible();
  await server.fill('vault.example.org');
  await page.getByRole('button', { name: 'Сохранить' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('пароль от хранилища будет отправляться на «https://vault.example.org», а не на «https://vault.example.com»');
  await dlg.getByRole('button', { name: 'Сменить адрес' }).click();
  await expect(page.getByText('Хранилище сохранено')).toBeVisible();
  await expect(server).toHaveValue('https://vault.example.org');
});

test('настройки: сигнал о новых запросах, «Для опытных» с командами, слова без жаргона', async ({ page, request }) => {
  await scenario(request, { capabilities: { clients: true, wrap: true } });
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('switch', { name: 'Звук при новом запросе' })).toBeChecked();
  await page.getByRole('switch', { name: 'Звук при новом запросе' }).click();
  await expect(page.getByRole('switch', { name: 'Звук при новом запросе' })).not.toBeChecked();
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem('sb-signals') ?? '{}'))).toMatchObject({ sound: false });
  // команды и технические слова — только внутри «Для опытных»
  await expectVocabulary(page, 'настройки');
  const expert = page.locator('[data-expert]').filter({ hasText: 'vaultwarden-mcp-broker open' });
  await expect(expert.locator('summary')).toHaveText('Для опытных');
  await expect(expert).not.toHaveAttribute('open', '');
  await expert.locator('summary').click();
  await expect(expert).toContainText('vaultwarden-mcp-broker open');
  await expect(expert).toContainText('зашифрованный ключ доступа');
  await expect(expert).toContainText('127.0.0.1:47821');
});

test('настройки: защита ввода в браузере агента — по флагу capabilities.wrap, команды в «Для опытных»', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Защитить ввод паролей')).toHaveCount(0);
  await scenario(request, { capabilities: { clients: true, wrap: true } });
  await page.goto('/settings#token=good-token');
  await expect(page.getByText('Защитить ввод паролей в браузере агента', { exact: true })).toBeVisible();
  const sw = page.getByRole('switch', { name: /Браузер агента/ });
  await expect(sw.first()).not.toBeChecked();
  await expect(page.getByText('Для Qwen Code обёртка пока недоступна')).toBeVisible();
  await sw.first().click();
  await expect(page.getByText('защита включена')).toBeVisible();
  await expect(sw.first()).toBeChecked();
  await expect(page.getByTestId('agent-claude-code')).toContainText('Найден, не подключён');
  await expect(page.getByTestId('agent-agent-hub')).toContainText('Нужен ручной шаг');
  await expect(page.getByTestId('wrap-list').locator('[data-expert]')).toContainText('npx @playwright/mcp@latest');
  await expectVocabulary(page, 'защита браузера');
});

test('настройки: ошибка сохранения показывается с понятным текстом', async ({ page, request }) => {
  await scenario(request, { failNext: [{ path: '/api/settings', method: 'PUT', status: 500, code: 'internal', message: 'Не удалось сохранить настройки' }] });
  await openWindow(page, '', '/settings');
  await page.getByLabel('Автоблокировка при бездействии').click();
  await page.getByRole('option', { name: 'Через 30 мин' }).click();
  await expect(page.getByText('Не удалось сохранить настройки').first()).toBeVisible();
  await expect(page.getByRole('button', { name: 'Скопировать сведения для поддержки' })).toBeVisible();
});

test('настройки: Agent Hub — ручной шаг с готовой записью, без кнопок подключения', async ({ page, request, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await scenario(request, { capabilities: { clients: true, wrap: false }, hub: 'manual' });
  await openWindow(page, '', '/settings');
  const hub = page.getByTestId('agent-agent-hub');
  await expect(hub).toContainText('Нужен ручной шаг');
  await expect(hub).toContainText('подтвердите добавление в самом Agent Hub');
  await expect(hub.getByRole('button', { name: 'Подключить' })).toHaveCount(0);
  await expect(hub.getByRole('button', { name: 'Отключить' })).toHaveCount(0);
  // запись лежит в блоке «Для опытных», кнопка копирует её целиком
  await expect(hub.locator('[data-expert]')).toContainText('"mode": "per-session"');
  await hub.getByRole('button', { name: 'Скопировать запись' }).click();
  await expect(hub.getByText('Скопировано')).toBeVisible();
  const copied = JSON.parse(await page.evaluate(() => navigator.clipboard.readText())) as { server: Record<string, unknown> };
  expect(copied.server).toMatchObject({ name: 'vaultwarden-mcp-broker', enabled: true, transport: 'stdio', mode: 'per-session', args: ['mcp'] });
  await expectVocabulary(page, 'Agent Hub: ручной шаг');
});

test('настройки: Agent Hub — состояния «не найден», «подключён», «запись устарела», «имя занято»', async ({ page, request }) => {
  const states: [string, string, boolean][] = [
    ['not_installed', 'Не найден', false],
    ['connected', 'Подключён', false],
    ['stale', 'указывает на другой файл', true],
    ['foreign', 'занято другим сервером', false],
  ];
  for (const [hubState, text, hasEntry] of states) {
    await scenario(request, { capabilities: { clients: true, wrap: false }, hub: hubState });
    await page.goto('about:blank'); // другой адрес окна: страница загружается заново, а не только меняет хэш
    await openWindow(page, '', '/settings');
    const hub = page.getByTestId('agent-agent-hub');
    await expect(hub).toContainText(text);
    await expect(hub.getByRole('button', { name: 'Скопировать запись' })).toHaveCount(hasEntry ? 1 : 0);
    await expect(hub.getByRole('button', { name: /Подключить|Починить|Отключить/ })).toHaveCount(0);
    if (hubState === 'connected') await expect(hub).toContainText('Убрать подключение можно только в самом Agent Hub');
    await expectVocabulary(page, `Agent Hub: ${hubState}`);
  }
});
