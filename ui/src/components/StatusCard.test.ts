import { describe, expect, it } from 'vitest';
import { shorterChoices, unlockedMessage, untilText, weakenedParts } from './StatusCard';

const policy = { max_retention_days: 30, choices: [0, 1, 3, 7, 14, 30], invalid: false };

describe('карточка состояния', () => {
  it('срок текстом', () => {
    expect(untilText({ expires_at: new Date(2026, 11, 19, 10).toISOString(), memory_only: false })).toBe('до 19 декабря 2026');
    expect(untilText({ expires_at: null, memory_only: true })).toBe('до перезапуска брокера');
  });
  it('сократить можно только до более короткого срока', () => {
    expect(shorterChoices({ retention_days: 14, policy, memory_only: false })).toEqual([0, 1, 3, 7]);
    expect(shorterChoices({ retention_days: 1, policy, memory_only: false })).toEqual([0]);
    expect(shorterChoices({ retention_days: 0, policy, memory_only: true })).toEqual([]);
  });
  it('сообщение в конце разблокировки называет дату', () => {
    expect(unlockedMessage({ expires_at: new Date(2026, 11, 19, 10).toISOString(), memory_only: false })).toBe(
      'Готово: хранилище разблокировано до 19 декабря 2026. Потом брокер попросит пароль от хранилища снова.',
    );
  });
  it('метка «Защита ослаблена»: что именно ослаблено', () => {
    expect(weakenedParts(undefined)).toEqual([]);
    expect(weakenedParts({ ask_on_first_use: true, bind_host: true })).toEqual([]);
    expect(weakenedParts({ ask_on_first_use: false, bind_host: true })).toHaveLength(1);
    expect(weakenedParts({ ask_on_first_use: false, bind_host: false })).toHaveLength(2);
  });
});
