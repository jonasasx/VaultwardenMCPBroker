import { expect, test } from '@playwright/test';
import { addApproval, expectVocabulary, mockState, noHorizontalScroll, openWindow, scenario } from './helpers';

// Раздел «Обновления» в настройках и плашка на главной. Мок: ui/mock/server.mjs, поле сценария `update`.
const CAPS = { updates: true };
const AVAILABLE = { state: 'available', latest: '0.2.0', notes: 'Исправления и подписанное обновление.', checkedAt: '2026-12-13T10:00:00Z' };

test('раздел виден только когда демон умеет обновляться', async ({ page, request }) => {
  await scenario(request, {});
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Пароль и защита', { exact: true })).toBeVisible();
  await expect(page.getByText('Обновления', { exact: true })).toHaveCount(0);
});

test('раздел: версия, статус, способ обновления, слова словаря', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, version: '0.1.1' });
  await openWindow(page, '', '/settings');
  await expect(page.getByText('Обновления', { exact: true })).toBeVisible();
  await expect(page.getByTestId('update-current')).toHaveText('0.1.1');
  await expect(page.getByTestId('update-status')).toContainText('Установлена последняя версия');
  await expect(page.getByRole('radio', { name: 'Ставить автоматически' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('button', { name: 'Обновить сейчас' })).toHaveCount(0);
  await expectVocabulary(page, 'настройки: обновления');
  await noHorizontalScroll(page);
});

test('«Проверить сейчас»: находит новую версию и показывает заметки', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { onCheck: AVAILABLE } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('update-status')).toContainText('Установлена последняя версия');
  await page.getByRole('button', { name: 'Проверить сейчас' }).click();
  await expect(page.getByTestId('update-status')).toContainText('Доступна версия 0.2.0');
  await expect(page.getByTestId('update-notes')).toContainText('Исправления');
  await expect(page.getByRole('button', { name: 'Обновить сейчас' })).toBeEnabled();
  expect((await mockState(request)).calls.some((c) => c.method === 'POST' && c.path === '/api/update/check')).toBe(true);
});

test('ошибка проверки: понятный текст, кнопка остаётся для повтора', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { checkFails: true } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Проверить сейчас' }).click();
  await expect(page.getByText('сервер релизов не отвечает')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Проверить сейчас' })).toBeEnabled();
});

test('состояние «ошибка» из демона показывается с текстом причины', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { state: 'error', error: 'Подпись списка версий не подтверждена: обновление не установлено.' } });
  await openWindow(page, '', '/settings');
  await expect(page.getByTestId('update-status')).toContainText('Не удалось проверить обновления');
  await expect(page.getByText('Подпись списка версий не подтверждена')).toBeVisible();
});

test('способ обновления сохраняется в настройках', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS });
  await openWindow(page, '', '/settings');
  await page.getByRole('radio', { name: 'Только сообщать' }).click();
  await expect(page.getByRole('radio', { name: 'Только сообщать' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByText('Способ обновления сохранён.')).toBeVisible();
  const st = await mockState(request);
  expect(st.calls.filter((c) => c.method === 'PUT' && c.path === '/api/settings').at(-1)?.body).toEqual({ update_policy: 'notify' });
  expect(st.settings.update_policy).toBe('notify');
  await expect(page.getByTestId('update-policy-help')).toContainText('Обязательные обновления ставятся сами');
});

test('«Обновить сейчас»: идёт обновление, затем итог и новая версия', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, applyMs: 1500 } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Обновить сейчас' }).click();
  await expect(page.getByTestId('update-status')).toContainText('Идёт обновление до версии 0.2.0');
  await expect(page.getByTestId('update-status')).toContainText('Установлена последняя версия', { timeout: 10_000 });
  await expect(page.getByTestId('update-last')).toContainText('обновлено с версии 0.1.0 до 0.2.0');
  await expect(page.getByTestId('update-current')).toHaveText('0.2.0');
  const apply = (await mockState(request)).calls.find((c) => c.path === '/api/update/apply');
  expect(apply?.body).toEqual({ allow_lock: false });
});

test('откат после неудачного обновления: сообщение и прежняя версия', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, applyMs: 500, applyOutcome: 'rolled_back' } });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Обновить сейчас' }).click();
  await expect(page.getByTestId('update-last')).toContainText('возвращена версия 0.1.0', { timeout: 10_000 });
  await expect(page.getByTestId('update-current')).toHaveText('0.1.0');
});

test('пароль только в памяти: обновление просит согласия на блокировку', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, memory_only: true, update: { ...AVAILABLE, applyMs: 500 } });
  await openWindow(page, '', '/settings');
  await expect(page.getByText('хранится только в памяти брокера').first()).toBeVisible();
  await page.getByRole('button', { name: 'Обновить сейчас' }).click();
  const dialog = page.getByRole('dialog', { name: 'Хранилище заблокируется' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Отмена' }).click();
  expect((await mockState(request)).calls.some((c) => c.path === '/api/update/apply')).toBe(false);
  await page.getByRole('button', { name: 'Обновить сейчас' }).click();
  await page.getByRole('dialog', { name: 'Хранилище заблокируется' }).getByRole('button', { name: 'Обновить и заблокировать' }).click();
  await expect(page.getByTestId('update-last')).toBeVisible({ timeout: 10_000 });
  const applies = (await mockState(request)).calls.filter((c) => c.path === '/api/update/apply');
  expect(applies.at(-1)?.body).toEqual({ allow_lock: true });
});

test('есть неотвеченные запросы: кнопка отключена, причина названа', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE });
  await addApproval(request, { item: 'Tracker PAT', timeoutSec: 120 });
  await openWindow(page, '', '/settings');
  await expect(page.getByRole('button', { name: 'Обновить сейчас' })).toBeDisabled();
  await expect(page.getByText('Агенты ждут вашего ответа').first()).toBeVisible();
});

test('обязательное обновление: плашка на главной со ссылкой в настройки', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: { ...AVAILABLE, forced: true } });
  await openWindow(page);
  const banner = page.getByTestId('update-banner');
  await expect(banner).toContainText('Вышла версия 0.2.0');
  await expect(banner).toContainText('обязательна');
  await banner.getByRole('link', { name: 'Открыть настройки' }).click();
  await expect(page.getByTestId('update-status')).toContainText('обязательна');
});

test('плашка на главной: «Только сообщать» показывает, «Ставить автоматически» нет', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE, settings: { update_policy: 'notify' } });
  await openWindow(page);
  await expect(page.getByTestId('update-banner')).toContainText('Установить её можно в настройках');
});

test('плашки нет при способе «Ставить автоматически»', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE });
  await openWindow(page);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.getByTestId('update-banner')).toHaveCount(0);
});

test('окно, открытое агентом: обновление отклоняется понятным текстом', async ({ page, request }) => {
  await scenario(request, { capabilities: CAPS, update: AVAILABLE, windowOpenedByAgent: 'claude-code' });
  await openWindow(page, '', '/settings');
  await page.getByRole('button', { name: 'Обновить сейчас' }).click();
  await expect(page.getByText('Это окно открыл агент, а не вы').first()).toBeVisible();
});
