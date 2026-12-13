import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, openWindow, PASSWORD, scenario, watchConsole, spaGo } from './helpers';

test('главная: запросы выше статуса, статус одной строкой, один h1 скрыт визуально, разблокировка в два действия', async ({ page, request }) => {
  const bad = watchConsole(page);
  await scenario(request, { expires_at: '2026-12-19T10:15:00Z', retention_days: 7 });
  await addApproval(request, { timeoutSec: 200 });
  await openWindow(page);
  await expect(page.getByRole('heading', { name: 'Хранилище разблокировано до 19 декабря 2026' })).toBeVisible();
  // ровно один h1, он для скринридеров
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Главная');
  expect(await page.getByRole('heading', { level: 1 }).evaluate((el) => el.className)).toContain('sr-only');
  // порядок: «Ждут вашего решения», затем статус
  const pending = await page.locator('#pending-h').boundingBox();
  const state = await page.getByTestId('status-card').boundingBox();
  expect(pending && state && pending.y < state.y).toBeTruthy();
  // статус занимает одну строку заголовка и одну строку подробностей
  await expect(page.getByTestId('status-card')).toContainText('user@example.com');
  await expect(page.getByTestId('status-card')).toContainText('агентов на связи: 2');
  expect((await page.getByTestId('status-card').boundingBox())?.height ?? 999).toBeLessThan(140);

  await page.getByRole('button', { name: 'Заблокировать сейчас' }).click();
  await expect(page.getByRole('heading', { name: 'Нужен пароль от хранилища' })).toBeVisible();
  await expect(page.getByTestId('lock-reason')).toContainText('Вы заблокировали хранилище');

  // два действия: ввести пароль и нажать Enter; в конце — дата, до которой запомнен пароль
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toBeVisible();
  await expect(page.getByText(/Готово: хранилище разблокировано до \d{2} \S+ \d{4}\. Потом брокер попросит пароль от хранилища снова\./)).toBeVisible();
  expect(page.url()).not.toContain(PASSWORD);
  expect(bad).toEqual([]);
});

test('главная: срок только сокращается, «Пока не перезагружу компьютер» короче нет', async ({ page, request }) => {
  await scenario(request, { retention_days: 14, expires_at: '2026-12-26T10:00:00Z' });
  await openWindow(page);
  await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByRole('dialog').getByText('Здесь срок можно только сократить')).toBeVisible();
  await page.getByLabel(/Запомнить пароль не дольше/).click();
  // длиннее текущего в списке нет
  await expect(page.getByRole('option', { name: '30 дней' })).toHaveCount(0);
  await expect(page.getByRole('option', { name: '14 дней' })).toHaveCount(0);
  await page.getByRole('option', { name: '3 дня' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toBeVisible();
  expect((await mockState(request)).calls.some((c) => c.method === 'PUT' && c.path === '/api/retention' && c.body.days === 3)).toBeTruthy();

  await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
  await page.getByLabel(/Запомнить пароль не дольше/).click();
  await page.getByRole('option', { name: 'Пока не перезагружу компьютер' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByRole('heading', { name: 'Хранилище разблокировано до перезапуска брокера' })).toBeVisible();
  await page.getByTestId('status-card').getByRole('button', { name: 'Сократить срок' }).click();
  await expect(page.getByText('Пароль запомнен только до перезапуска брокера')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByText('Пароль запомнен только до перезапуска брокера')).toHaveCount(0);
});

test('главная: причины блокировки по lock_reason', async ({ page, request }) => {
  const cases: [string, RegExp][] = [
    ['expired', /Срок хранения пароля истёк/],
    ['auth_failed', /не принял сохранённый вход/],
    ['tampered', /повреждён и удалён/],
    ['idle', /после долгого бездействия/],
    ['server_unreachable', /Сервер хранилища сейчас недоступен/],
  ];
  for (const [reason, text] of cases) {
    await scenario(request, { locked: true, lock_reason: reason });
    await page.goto('/#token=good-token');
    await expect(page.getByTestId('lock-reason')).toContainText(text);
  }
  await scenario(request, { locked: true, restore_pending: true });
  await page.goto('/#token=good-token');
  await expect(page.getByRole('heading', { name: /Восстанавливаем доступ/ })).toBeVisible();
});

test('«Заблокировано»: что это значит для агента, постоянный индикатор и «агент остановился» (U-11)', async ({ page, request }) => {
  await scenario(request, { locked: true, lockedRefusals: true });
  await openWindow(page);
  await expect(page.getByRole('heading', { name: 'Нужен пароль от хранилища' })).toBeVisible();
  await expect(page.getByTestId('status-card')).toContainText('агенты не могут пользоваться записями, их запросы отклоняются');
  const stopped = page.getByTestId('agent-stopped');
  await expect(stopped).toBeVisible({ timeout: 8000 });
  await expect(stopped).toContainText('Агент остановился');
  await expect(stopped).toContainText('Claude Code не смог получить пароль для «Tracker PAT»: хранилище заблокировано.');
  await expect(stopped).toContainText('Введите пароль от хранилища, затем попросите агента повторить.');
  // индикатор в шапке виден на всех страницах
  for (const p of ['/log', '/permissions', '/settings']) {
    await spaGo(page, p);
    await expect(page.getByTestId('locked-indicator')).toBeVisible();
  }
  // отказов за 10 минут нет: плашки «агент остановился» тоже нет
  await scenario(request, { locked: true });
  await page.goto('/#token=good-token');
  await expect(page.getByTestId('status-card')).toBeVisible();
  await page.waitForTimeout(600);
  await expect(page.getByTestId('agent-stopped')).toHaveCount(0);
  await expectVocabulary(page, 'заблокировано');
});

test('форма разблокировки предлагает срок по умолчанию из настроек', async ({ page, request }) => {
  await scenario(request, { locked: true, settings: { retention_days: 14, ask_on_first_use: true, bind_host: true, idle_lock_minutes: 0 } });
  await openWindow(page);
  await expect(page.getByLabel('Как долго не спрашивать пароль на этом компьютере')).toContainText('14 дней');
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toBeVisible();
  expect((await mockState(request)).calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ retention_days: 14 });
});

test('форма разблокировки: подписи срока по ревью, подсказки про забытый пароль и безопасность ввода', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page);
  await expect(page.getByText('Это пароль, которым вы входите в хранилище. Брокер его не сохраняет и агентам не передаёт')).toBeVisible();
  await expect(page.getByText(/Пароль брокер не хранит, а запоминает зашифрованный ключ доступа/)).toBeVisible();
  await expect(page.getByText(/выбирайте короткий срок/)).toBeVisible();
  await page.getByLabel('Как долго не спрашивать пароль на этом компьютере').click();
  for (const label of ['Пока не перезагружу компьютер', '1 день', '3 дня', '7 дней (рекомендуем)', '14 дней', '30 дней (реже вводить пароль, менее безопасно)']) {
    await expect(page.getByRole('option', { name: label })).toBeVisible();
  }
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Забыли пароль?' }).click();
  await expect(page.getByText('Брокер не знает пароль и не может его восстановить')).toBeVisible();
  await page.getByRole('button', { name: 'Почему здесь безопасно вводить пароль?' }).click();
  await expect(page.getByText('недоступна из сети')).toBeVisible();
});

test('view=unlock ставит курсор в поле пароля', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page, 'unlock');
  await expect(page.getByLabel('Пароль от хранилища')).toBeFocused();
});

test('защита от двойного нажатия: блокировка уходит один раз', async ({ page, request }) => {
  await scenario(request, { delays: { '/api/lock': 600 } });
  await openWindow(page);
  await page.getByRole('button', { name: 'Заблокировать сейчас' }).dblclick();
  await expect(page.getByRole('heading', { name: 'Нужен пароль от хранилища' })).toBeVisible();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/lock')).toHaveLength(1);
});

test('метка «Защита ослаблена» на главной, пока вопрос или привязка отключены', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByTestId('weakened')).toHaveCount(0);
  await scenario(request, { settings: { retention_days: 7, ask_on_first_use: false, bind_host: true, idle_lock_minutes: 0 } });
  await page.goto('/#token=good-token');
  const label = page.getByTestId('weakened');
  await expect(label).toContainText('Защита ослаблена');
  await expect(label).toContainText('брокер не спрашивает вас, когда агент берёт запись впервые');
  await label.getByRole('link', { name: 'Включить защиту в настройках' }).click();
  await expect(page.getByRole('heading', { name: 'Настройки', level: 1 })).toBeVisible();
});

test('разблокировка: неверный пароль, поле очищено; сервер недоступен; пароль не в адресе', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 502, code: 'server_unreachable', message: 'Сервер хранилища недоступен. Проверьте адрес сервера и сеть' }],
  });
  await openWindow(page);
  const pw = page.getByLabel('Пароль от хранилища');
  await pw.fill('wrong-password');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Сервер хранилища недоступен. Проверьте адрес сервера и сеть')).toBeVisible();
  await expect(pw).toHaveValue('');
  await pw.fill('wrong-password');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Неверный пароль от хранилища или код подтверждения')).toBeVisible();
  await expect(pw).toHaveValue('');
  await expect(pw).toBeFocused();
  // ошибка у поля помечена для скринридеров
  await pw.fill('');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Введите пароль от хранилища', { exact: true }).first()).toBeVisible();
  const st = await mockState(request);
  expect(JSON.stringify(st.calls.map((c) => c.path))).not.toContain('wrong-password');
});

test('разблокировка: внутренняя ошибка — понятный шаг и «Скопировать сведения для поддержки» без секретов (U-34)', async ({ page, request, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']).catch(() => undefined);
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 500, code: 'internal', message: 'Внутренняя ошибка брокера. Повторите действие' }],
  });
  await openWindow(page);
  await page.getByLabel('Пароль от хранилища').fill('secret-never-copied');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Внутренняя ошибка брокера. Повторите действие')).toBeVisible();
  const copy = page.getByRole('button', { name: 'Скопировать сведения для поддержки' });
  await expect(copy).toBeVisible();
  await copy.click();
  await expect(page.getByRole('button', { name: 'Сведения скопированы' })).toBeVisible();
  const text = await page.evaluate(() => navigator.clipboard.readText()).catch(() => '');
  if (text) {
    expect(text).toContain('Код: internal');
    expect(text).toContain('Запрос: POST /unlock');
    expect(text).not.toContain('secret-never-copied');
  }
});

test('разблокировка: лимит попыток — кнопка ждёт указанное время', async ({ page, request }) => {
  await scenario(request, {
    locked: true,
    failNext: [{ path: '/api/unlock', status: 429, code: 'rate_limited', message: 'Слишком много попыток ввода пароля. Подождите 3 с и повторите', headers: { 'retry-after': '3' } }],
  });
  await openWindow(page);
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByText('Слишком много попыток ввода пароля')).toBeVisible();
  await expect(page.getByRole('button', { name: /Подождите \d с/ })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Разблокировать', exact: true })).toBeEnabled({ timeout: 6000 });
});

test('пароль можно показать и скрыть', async ({ page, request }) => {
  await scenario(request, { locked: true });
  await openWindow(page);
  const pw = page.getByLabel('Пароль от хранилища');
  await pw.fill('abc');
  await page.getByRole('button', { name: 'Показать пароль' }).click();
  await expect(pw).toHaveAttribute('type', 'text');
  await page.getByRole('button', { name: 'Скрыть пароль' }).click();
  await expect(pw).toHaveAttribute('type', 'password');
});
