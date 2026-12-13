import { expect, test } from '@playwright/test';
import { CODE, expectVocabulary, mockState, openWindow, PASSWORD, scenario, watchConsole } from './helpers';

const FIRST_RUN = { locked: true, configured: false, server: '', email: '', lock_reason: 'not_unlocked' };

test('мастер: хранилище и пароль в одной форме, проверка адреса до пароля, затем агенты и «Проверьте»', async ({ page, request }) => {
  const bad = watchConsole(page);
  await scenario(request, FIRST_RUN);
  await openWindow(page);

  await expect(page.getByRole('heading', { name: 'Подключение брокера', level: 1 })).toBeVisible();
  await expect(page).toHaveURL(/\/setup$/);
  expect(await page.evaluate(() => location.hash)).toBe('');
  // два шага, а не три
  await expect(page.getByRole('list', { name: 'Шаги настройки' }).getByRole('listitem')).toHaveText(['1. Хранилище и пароль', '2. Агенты']);
  await expect(page.getByRole('heading', { name: 'Вход в хранилище паролей' })).toBeVisible();

  // ошибки полей в одной форме
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByText('Введите адрес хранилища')).toBeVisible();
  await expect(page.getByText('Введите почту')).toBeVisible();
  await page.getByLabel('Адрес хранилища').fill('http://vault.example.com');
  await page.getByLabel('Почта учётной записи').fill('user');
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByText('Адрес сервера должен начинаться с https://')).toBeVisible();
  await expect(page.getByText('Почта записана неверно')).toBeVisible();

  // пустой пароль не отправляется и адрес не проверяется
  await page.getByLabel('Адрес хранилища').fill('vault.example.com');
  await page.getByLabel('Почта учётной записи').fill('user@example.com');
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByText('Введите пароль от хранилища', { exact: true })).toBeVisible();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/server/check')).toHaveLength(0);

  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByLabel('Как долго не спрашивать пароль на этом компьютере').click();
  await page.getByRole('option', { name: '14 дней' }).click();
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();

  // шаг 2: агенты, без «скоро»
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
  await expect(page.getByText('Скоро')).toHaveCount(0);
  await expect(page.getByText('Подключение агентов кнопкой появится')).toHaveCount(0);
  const list = page.getByTestId('agent-list');
  await expect(list.getByText('Claude Code')).toBeVisible();
  await expect(list.getByText('Claude Code').locator('xpath=ancestor::li')).toContainText('Найден, перезапустите агента');
  await expect(page.getByRole('button', { name: 'Подключить' })).toHaveCount(0);
  // Agent Hub подключают вручную: без кнопки, статус говорит о ручном шаге
  await expect(list.getByText('Agent Hub').locator('xpath=ancestor::li')).toContainText('Нужен ручной шаг');
  // блок «Проверьте»
  const check = page.getByTestId('wizard-check');
  await expect(check).toContainText('Проверьте, что всё работает');
  await expect(check).toContainText('Перезапустите агента');
  await expect(check).toContainText('нажмите «Разрешить один раз»');
  await expect(page.getByText(/Готово: хранилище разблокировано до/)).toBeVisible();

  const st = await mockState(request);
  // адрес проверен до пароля: сначала check, потом unlock; на проверку пароль не уходил
  const paths = st.calls.map((c) => c.path);
  expect(paths.indexOf('/api/server/check')).toBeGreaterThanOrEqual(0);
  expect(paths.indexOf('/api/server/check')).toBeLessThan(paths.indexOf('/api/unlock'));
  expect(JSON.stringify(st.calls.find((c) => c.path === '/api/server/check')?.body)).not.toContain(PASSWORD);
  expect(st.calls.find((c) => c.path === '/api/server/check')?.body).toEqual({ server: 'https://vault.example.com' });
  expect(st.calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ server: 'https://vault.example.com', email: 'user@example.com', retention_days: 14 });
  await expectVocabulary(page, 'мастер, шаг 2');

  await page.getByRole('button', { name: 'Перейти на главную' }).click();
  await expect(page.getByRole('heading', { name: /Хранилище разблокировано до/ })).toBeVisible();
  expect(bad).toEqual([]);
});

test('мастер: адрес предзаполнен из политики администратора, подсказка «Где это взять?»', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, policy: { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false, default_server: 'https://vault.example.com' } });
  await openWindow(page);
  await expect(page.getByLabel('Адрес хранилища')).toHaveValue('https://vault.example.com');
  await expect(page.getByText('Адрес предложил администратор')).toBeVisible();
  await page.getByRole('button', { name: 'Где это взять?' }).click();
  await expect(page.getByText('Адрес хранилища паролей вам дал администратор')).toBeVisible();
  // если адрес не задан, поле пустое
  await scenario(request, FIRST_RUN);
  await page.goto('/#token=good-token');
  await expect(page.getByLabel('Адрес хранилища')).toHaveValue('');
});

test('мастер: недоступный адрес и адрес, не похожий на хранилище, останавливают до отправки пароля', async ({ page, request }) => {
  await scenario(request, FIRST_RUN);
  await openWindow(page);
  await page.getByLabel('Адрес хранилища').fill('https://down.example.com');
  await page.getByLabel('Почта учётной записи').fill('user@example.com');
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByTestId('server-check')).toContainText('Сервер не отвечает. Проверьте адрес и подключение к сети');
  await expect(page.getByLabel('Адрес хранилища')).toBeFocused();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);

  await page.getByLabel('Адрес хранилища').fill('https://weird.example.com');
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByTestId('server-check')).toContainText('Сервер отвечает, но не похож на хранилище паролей');
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Всё равно продолжить' }).click();
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
});

test('мастер: смена сохранённого адреса требует подтверждения, пароль до него не уходит', async ({ page, request }) => {
  await scenario(request, { locked: true, configured: true, server: 'https://vault.example.com', email: 'user@example.com' });
  await openWindow(page, '', '/setup');
  await expect(page.getByLabel('Адрес хранилища')).toHaveValue('https://vault.example.com');
  await page.getByLabel('Адрес хранилища').fill('https://other.example.com');
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  const dlg = page.getByRole('dialog');
  await expect(dlg).toContainText('Вы меняете адрес хранилища: пароль от хранилища уйдёт на «https://other.example.com», а не на «https://vault.example.com»');
  await expect(page.getByRole('button', { name: 'Отмена' })).toBeFocused();
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Отмена' }).click();
  await expect(dlg).toHaveCount(0);
  expect((await mockState(request)).calls.filter((c) => c.path === '/api/unlock')).toHaveLength(0);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await page.getByRole('button', { name: 'Отправить пароль на новый адрес' }).click();
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
  expect((await mockState(request)).calls.find((c) => c.path === '/api/unlock')?.body).toMatchObject({ server: 'https://other.example.com', confirm_server_change: true });
});

test('мастер: подключение агентов кнопками, когда демон их умеет', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, capabilities: { clients: true, wrap: false } });
  await openWindow(page);
  await page.getByLabel('Адрес хранилища').fill('https://vault.example.com');
  await page.getByLabel('Почта учётной записи').fill('user@example.com');
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();
  // найдены два агента: у каждого кнопка и честный статус; у ненайденного кнопки нет
  await expect(page.getByRole('button', { name: 'Подключить' })).toHaveCount(2);
  await expect(page.getByTestId('agent-claude-code')).toContainText('Найден, не подключён');
  await page.getByTestId('agent-list').getByRole('listitem').filter({ hasText: 'Claude Code' }).getByRole('button', { name: 'Подключить' }).click();
  const claude = page.getByTestId('agent-claude-code');
  await expect(claude.getByText('Подключён', { exact: true })).toBeVisible();
  await expect(claude).toContainText('Claude Code подключён. Перезапустите агента');
  await expect(claude.getByRole('button', { name: 'Отключить' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Подключить' })).toHaveCount(1);
  await expect(page.getByTestId('agent-qwen-code')).toContainText('Не найден');
  const hub = page.getByTestId('agent-agent-hub');
  await expect(hub).toContainText('Нужен ручной шаг');
  await expect(hub).toContainText('подтвердите добавление в самом Agent Hub');
  await expect(hub).toContainText('"mode": "per-session"');
  await expect(hub.getByRole('button', { name: 'Подключить' })).toHaveCount(0);
  await claude.getByRole('button', { name: 'Отключить' }).click();
  await expect(claude.getByRole('button', { name: 'Подключить' })).toBeVisible();
});

test('2FA в мастере: зачем просят код, неверный код и повтор, «Назад к паролю»', async ({ page, request }) => {
  await scenario(request, { ...FIRST_RUN, twofactor: { providers: ['authenticator'], code: CODE } });
  await openWindow(page);
  await page.getByLabel('Адрес хранилища').fill('https://vault.example.com');
  await page.getByLabel('Почта учётной записи').fill('user@example.com');
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();

  await expect(page.getByRole('heading', { name: 'Код подтверждения' })).toBeVisible();
  await expect(page.getByText('Хранилище просит второй раз подтвердить, что это вы. Это защита вашей учётной записи, а не брокера.')).toBeVisible();
  await expect(page.getByText('Откройте приложение-аутентификатор')).toBeVisible();
  await expect(page.getByLabel('Код', { exact: true })).toBeFocused();
  await expect(page.getByLabel('Пароль от хранилища')).toHaveCount(0);

  await page.getByLabel('Код', { exact: true }).fill('abc');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Код состоит только из цифр')).toBeVisible();
  await page.getByLabel('Код', { exact: true }).fill('000000');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Код не подошёл. Введите код ещё раз. Попытка 2 из 3.')).toBeVisible();
  await expect(page.getByLabel('Код', { exact: true })).toHaveValue('');

  // «Назад» ведёт к паролю
  await page.getByRole('button', { name: 'Назад к паролю' }).click();
  await expect(page.getByLabel('Пароль от хранилища')).toBeVisible();
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Войти в хранилище' }).click();
  await page.getByLabel('Код', { exact: true }).fill(CODE);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: 'Подключение агентов' })).toBeVisible();

  const st = await mockState(request);
  expect(st.calls.filter((c) => c.path === '/api/unlock' && 'password' in c.body)).toHaveLength(2);
  expect(st.calls.filter((c) => c.path === '/api/unlock' && !('password' in c.body))).toHaveLength(2);
});

test('2FA: способ выбирается стрелками, у каждого radio есть aria-checked, код по почте, три неверных кода возвращают к паролю', async ({ page, request }) => {
  await scenario(request, { locked: true, twofactor: { providers: ['authenticator', 'email'], code: CODE } });
  await openWindow(page);
  await page.getByLabel('Пароль от хранилища').fill(PASSWORD);
  await page.getByRole('button', { name: 'Разблокировать' }).click();
  const group = page.getByRole('radiogroup', { name: 'Способ подтверждения' });
  await expect(group).toBeVisible();
  const radios = group.getByRole('radio');
  await expect(radios).toHaveCount(2);
  for (let i = 0; i < 2; i += 1) expect(['true', 'false']).toContain(await radios.nth(i).getAttribute('aria-checked'));
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'true');
  // в порядке Tab только выбранный
  await expect(radios.nth(0)).toHaveAttribute('tabindex', '0');
  await expect(radios.nth(1)).toHaveAttribute('tabindex', '-1');
  await radios.nth(0).focus();
  await page.keyboard.press('ArrowRight');
  await expect(radios.nth(1)).toBeFocused();
  await expect(radios.nth(1)).toHaveAttribute('aria-checked', 'true');
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'false');
  await expect(radios.nth(1)).toHaveText('Код по почте');
  await page.keyboard.press('ArrowLeft');
  await expect(radios.nth(0)).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('ArrowDown');
  await expect(radios.nth(1)).toHaveAttribute('aria-checked', 'true');

  await page.getByRole('button', { name: 'Отправить код на почту' }).click();
  await expect(page.getByText('Код отправлен. Проверьте почту.')).toBeVisible();
  expect((await mockState(request)).emailSent).toBe(1);

  for (const n of [2, 3]) {
    await page.getByLabel('Код', { exact: true }).fill('111111');
    await page.keyboard.press('Enter');
    await expect(page.getByText(new RegExp(`Попытка ${n} из 3`))).toBeVisible();
  }
  await page.getByLabel('Код', { exact: true }).fill('111111');
  await page.keyboard.press('Enter');
  // после третьей неудачи снова пароль и понятное сообщение
  await expect(page.getByLabel('Пароль от хранилища')).toBeVisible();
  await expect(page.getByText('Код не подошёл три раза. Введите пароль от хранилища заново, брокер запросит новый код.')).toBeVisible();
  await expectVocabulary(page, '2FA');
});
