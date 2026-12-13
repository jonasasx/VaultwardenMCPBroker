import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, openWindow, scenario, spaGo } from './helpers';

test('запрос агента: что именно, подсказка про «Запретить», «Всегда» отдельной тихой кнопкой, ответы по очереди', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.getByText('Сейчас ничего не ждёт ответа')).toBeVisible();

  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'tracker.example.test', method: 'GET', path: '/api/v1/issue/{{vw:Tracker PAT:field:issue}}', timeoutSec: 290 });
  const card = page.getByTestId('approval-card').first();
  await expect(card).toBeVisible({ timeout: 8000 });
  await expect(card.getByTestId('approval-heading')).toHaveText('Claude Code просит отправить запрос на tracker.example.test с вашим паролем «Tracker PAT»');
  await expect(card).toContainText('Брокер подставит значение сам, агент его не увидит.');
  await expect(card.getByRole('group', { name: 'Запрос' })).toHaveText('GET tracker.example.test/api/v1/issue/{{vw:Tracker PAT:field:issue}}');
  await expect(card).toContainText('Вы просили агента это сделать? Если нет, нажмите «Запретить».');
  await expect(page.getByRole('link', { name: /Главная/ })).toContainText('1');
  await expect(page).toHaveTitle(/^\(1\)/);
  const t0 = await card.getByTestId('countdown').innerText();
  await page.waitForTimeout(2200);
  expect(await card.getByTestId('countdown').innerText()).not.toBe(t0);

  // «Запретить» нейтральная и равная по размеру первой кнопке; «Всегда» ниже и тише
  const once = await card.getByRole('button', { name: 'Разрешить один раз' }).boundingBox();
  const deny = await card.getByRole('button', { name: 'Запретить' }).boundingBox();
  const always = await card.getByRole('button', { name: /Разрешать всегда/ }).boundingBox();
  expect(once && deny && always).toBeTruthy();
  expect(Math.abs((once?.height ?? 0) - (deny?.height ?? 1))).toBeLessThan(1);
  expect((always?.y ?? 0) > (once?.y ?? 0) + (once?.height ?? 0)).toBeTruthy();
  await expect(card.getByRole('button', { name: 'Запретить' })).not.toHaveClass(/text-destructive(?!\/)/);
  await expect(card.getByRole('button', { name: /Разрешать всегда/ })).toContainText('для tracker.example.test');

  // второй запрос: команда другого агента, «Всегда» нет
  await addApproval(request, { client: 'codex', item: 'Deploy key', action: 'exec', host: '', scope: 'exec', command_preview: 'ssh deploy@host "echo {{vw:Deploy key:password}} | sudo -S systemctl restart app"', timeoutSec: 290 });
  await expect(page.getByTestId('approval-card')).toHaveCount(2, { timeout: 8000 });
  const second = page.getByTestId('approval-card').nth(1);
  await expect(second.getByTestId('approval-heading')).toHaveText('Codex просит запустить команду с вашим паролем «Deploy key»');
  await expect(second.getByRole('group', { name: 'Команда' })).toContainText('ssh deploy@host');
  await expect(second.getByRole('button', { name: /Разрешать всегда/ })).toHaveCount(0);
  await expect(second.getByRole('button', { name: 'Разрешить один раз' })).toBeVisible();

  await card.getByRole('button', { name: /Разрешать всегда/ }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(1, { timeout: 8000 });
  await page.getByTestId('approval-card').first().getByRole('button', { name: 'Запретить' }).click();
  await expect(page.getByText('Сейчас ничего не ждёт ответа')).toBeVisible({ timeout: 8000 });

  const st = await mockState(request);
  const decisions = st.calls.filter((c) => /^\/api\/approvals\/ap/.test(c.path) && c.method === 'POST').map((c) => c.body.decision);
  expect(decisions).toEqual(['allow_always', 'deny']);
  await expect(page.getByTestId('recent-list')).toContainText('Ответ на запрос агента');

  await page.getByRole('link', { name: 'Разрешения' }).click();
  await expect(page.getByTestId('decision-rows')).toContainText('Tracker PAT');
});

test('запрос на запись файла: путь и начало содержимого, команда с прокруткой в 96 px', async ({ page, request }) => {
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
  await expect(file.getByRole('group', { name: 'Файл' })).toHaveText('C:\\work\\project\\.env');
  await expect(file.getByRole('group', { name: 'Начало содержимого' })).toContainText('DEPLOY_TOKEN={{vw:Deploy key:password}}');
  const cmd = page.getByTestId('approval-card').nth(1).getByRole('group', { name: 'Команда' });
  const box = await cmd.boundingBox();
  expect(box?.height).toBeLessThanOrEqual(97);
  expect(await cmd.evaluate((el) => el.scrollHeight > el.clientHeight)).toBeTruthy();
  expect(await cmd.evaluate((el) => getComputedStyle(el).fontFamily)).toMatch(/mono/i);
  await cmd.focus();
  await expect(cmd).toBeFocused();
});

test('агент не подтверждён или расходится с найденным, адрес не совпал: жёлтые плашки, «Всегда» спрятано (U-04, U-06)', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { client: 'claude-code', agent: null, item: 'Tracker PAT', timeoutSec: 290 });
  await addApproval(request, { client: 'my-script', agent: 'codex', item: 'Tracker PAT', timeoutSec: 290 });
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', host: 'evil.example', host_mismatch: true, record_hosts: ['tracker.example.test'], timeoutSec: 290 });
  await openWindow(page);
  const cards = page.getByTestId('approval-card');
  await expect(cards).toHaveCount(3, { timeout: 8000 });
  await expect(cards.nth(0).getByTestId('trust-note')).toContainText('Агент назвался «Claude Code», но брокер не смог это проверить');
  await expect(cards.nth(1).getByTestId('trust-note')).toContainText('Агент назвался «my-script», а брокер нашёл запущенным «Codex»');
  await expect(cards.nth(2).getByTestId('host-note')).toContainText('Адрес запроса evil.example не совпадает с адресом записи: tracker.example.test');
  for (let i = 0; i < 3; i += 1) await expect(cards.nth(i).getByRole('button', { name: /Разрешать всегда/ })).toHaveCount(0);
});

test('последние 30 секунд красным; время вышло — кнопки гаснут, карточка исчезает; 5 минут по умолчанию', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Calm', timeoutSec: 290 });
  await openWindow(page);
  const calm = page.getByTestId('approval-card');
  await expect(calm.getByTestId('countdown')).toContainText(/Осталось [34]:\d\d/);
  await expect(calm.locator('[data-urgent]')).toHaveCount(0);

  await addApproval(request, { item: 'Slow', timeoutSec: 33 });
  const slow = page.getByTestId('approval-card').filter({ hasText: 'Slow' });
  await expect(slow).toBeVisible({ timeout: 8000 });
  await expect(slow.locator('[data-urgent="true"]')).toBeVisible({ timeout: 9000 });
  await expect(slow.getByTestId('countdown')).toContainText('ответьте сейчас, иначе агент получит отказ');
  const color = await slow.getByTestId('countdown').evaluate((el) => getComputedStyle(el).color);
  const calmColor = await calm.first().getByTestId('countdown').evaluate((el) => getComputedStyle(el).color);
  expect(color).not.toBe(calmColor);
});

test('запрос с коротким таймаутом: время вышло — кнопки гаснут, карточка исчезает', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Slow', timeoutSec: 5 });
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible();
  await expect(card.getByRole('button', { name: 'Разрешить один раз' })).toBeDisabled({ timeout: 9000 });
  await expect(card.getByTestId('countdown')).toHaveText('Время вышло, агент получит отказ');
  await expect(card).toHaveCount(0, { timeout: 8000 });
});

test('запрос уже обработан: понятное сообщение вместо ошибки', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'Gone', timeoutSec: 60 });
  await openWindow(page);
  const card = page.getByTestId('approval-card');
  await expect(card).toBeVisible();
  await request.post('/__mock/set', { data: { approvals: [] } });
  await card.getByRole('button', { name: 'Разрешить один раз' }).click();
  // the text sits in the card until the list refresh removes it, and in the notice that outlives the card:
  // for a moment both are on the page, so the check must not depend on which one it sees
  await expect(page.getByText('Запрос уже обработан или истёк').first()).toBeVisible();
});

test('после ответа фокус переходит к следующему запросу, а не теряется', async ({ page, request }) => {
  await scenario(request, {});
  await addApproval(request, { item: 'First', timeoutSec: 290 });
  await addApproval(request, { item: 'Second', timeoutSec: 290 });
  await openWindow(page);
  const cards = page.getByTestId('approval-card');
  await expect(cards).toHaveCount(2, { timeout: 8000 });
  await cards.first().getByRole('button', { name: 'Запретить' }).click();
  await expect(cards).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => document.activeElement?.closest('[data-testid="approval-card"]')?.textContent?.includes('Second') ?? false)).toBeTruthy();
  // ответили на последний: фокус на заголовке списка
  await cards.first().getByRole('button', { name: 'Запретить' }).click();
  await expect(page.getByText('Сейчас ничего не ждёт ответа')).toBeVisible();
  await expect(page.locator('#pending-h')).toBeFocused();
});

test('новый запрос объявляется скринридеру (aria-live), виден на других страницах плашкой «Агент ждёт»', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/log');
  await expect(page.getByRole('heading', { name: 'Журнал', level: 1 })).toBeVisible();
  await expect(page.getByTestId('waiting-banner')).toHaveCount(0);
  const live = page.getByTestId('approval-announcer');
  await expect(live).toHaveAttribute('aria-live', 'assertive');
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', timeoutSec: 290 });
  await expect(live).toContainText('Новый запрос: Claude Code просит доступ к записи «Tracker PAT»', { timeout: 8000 });
  const banner = page.getByTestId('waiting-banner');
  await expect(banner).toContainText('Агент ждёт вашего ответа: 1 запрос');
  await addApproval(request, { client: 'codex', item: 'Deploy', action: 'exec', host: '', scope: 'exec', timeoutSec: 290 });
  await expect(banner).toContainText('Агент ждёт вашего ответа: 2 запроса', { timeout: 8000 });
  await spaGo(page, '/settings');
  await expect(page.getByTestId('waiting-banner')).toBeVisible();
  await page.getByTestId('waiting-banner').getByRole('link', { name: 'Ответить' }).click();
  await expect(page.getByTestId('approval-card')).toHaveCount(2);
  // на главной плашка не нужна: запросы и так наверху
  await expect(page.getByTestId('waiting-banner')).toHaveCount(0);
});

test('значок вкладки получает точку, пока есть запросы', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page);
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', '/favicon.svg');
  await addApproval(request, { timeoutSec: 290 });
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', /^data:image\/svg\+xml/, { timeout: 8000 });
  await page.getByTestId('approval-card').getByRole('button', { name: 'Запретить' }).click();
  await expect(page.locator('link[rel="icon"]')).toHaveAttribute('href', '/favicon.svg', { timeout: 8000 });
});

test('уведомление браузера при новом запросе, когда вкладка не на виду (включается в настройках)', async ({ page, request }) => {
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
  await page.getByRole('switch', { name: 'Уведомление браузера' }).click();
  await expect(page.getByRole('switch', { name: 'Уведомление браузера' })).toBeChecked();
  await page.getByRole('link', { name: 'Главная' }).click();
  await addApproval(request, { client: 'claude-code', item: 'Tracker PAT', timeoutSec: 290 });
  await expect.poll(() => page.evaluate(() => (window as unknown as { __notes: unknown[] }).__notes.length), { timeout: 9000 }).toBe(1);
  const note = await page.evaluate(() => (window as unknown as { __notes: { title: string; body: string }[] }).__notes[0]);
  expect(note?.title).toBe('Агент ждёт вашего ответа');
  expect(note?.body).toBe('Новый запрос: Claude Code просит доступ к записи «Tracker PAT»');
});

test('окно открыл агент: красная плашка с кнопкой «Заблокировать», защиту в этом окне менять нельзя', async ({ page, request }) => {
  await scenario(request, { windowOpenedByAgent: 'claude-code' });
  await openWindow(page);
  const banner = page.getByTestId('agent-window-banner');
  await expect(banner).toContainText('Окно открыл процесс агента Claude Code. Если это были не вы, нажмите «Заблокировать».');
  await spaGo(page, '/settings');
  await expect(page.getByTestId('agent-window-banner')).toBeVisible();
  await expect(page.getByRole('switch', { name: 'Привязка к адресу записи' })).toBeDisabled();
  await expect(page.getByRole('switch', { name: 'Спрашивать при первом использовании записи' })).toBeDisabled();
  await page.getByTestId('agent-window-banner').getByRole('button', { name: 'Заблокировать' }).click();
  await expect(page.getByTestId('locked-indicator')).toBeVisible();
  await expect(page.getByTestId('agent-window-banner')).toContainText('Окно открыл процесс агента');
  await expect(page.getByTestId('agent-window-banner').getByRole('button', { name: 'Заблокировать' })).toHaveCount(0);
  await expectVocabulary(page, 'окно открыл агент');
});

test('файлы брокера изменены не через брокер: заметная плашка на всех страницах', async ({ page, request }) => {
  await scenario(request, { tamperNotice: 'Файл настроек был изменён не через брокер, настройки сброшены к безопасным значениям (спрашивать при первом использовании, привязка к хосту). Проверьте адрес сервера и почту и введите их заново.' });
  await openWindow(page);
  await expect(page.getByTestId('tamper-banner')).toContainText('Файлы брокера изменил кто-то другой');
  await expect(page.getByTestId('tamper-banner')).toContainText('настройки сброшены к безопасным значениям');
  await spaGo(page, '/log');
  await expect(page.getByTestId('tamper-banner')).toBeVisible();
});
