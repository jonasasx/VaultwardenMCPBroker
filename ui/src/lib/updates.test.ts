import { describe, expect, it } from 'vitest';
import type { UpdateInfo } from './types';
import { canApply, needsBanner, POLICY_HELP, POLICY_OPTIONS, resultLine, statusLine } from './updates';
import { FORBIDDEN_KEY, FORBIDDEN_WORDS } from './texts';

const base: UpdateInfo = {
  enabled: true,
  current: '0.1.1',
  policy: 'auto',
  state: 'up_to_date',
  latest: null,
  forced: false,
  notes: null,
  checked_at: '2026-12-13T10:00:00Z',
  error: null,
  blocked: null,
  blocked_text: null,
  last_apply: null,
  can_rollback: false,
};

describe('раздел «Обновления»', () => {
  it('строка состояния для каждого состояния', () => {
    expect(statusLine({ ...base, state: 'unchecked', checked_at: null })).toBe('Проверка ещё не выполнялась.');
    expect(statusLine(base)).toContain('Установлена последняя версия.');
    expect(statusLine({ ...base, state: 'available', latest: '0.2.0' })).toContain('Доступна версия 0.2.0.');
    expect(statusLine({ ...base, state: 'available', latest: '0.2.0', forced: true })).toContain('обязательна');
    expect(statusLine({ ...base, state: 'applying', latest: '0.2.0' })).toContain('Идёт обновление до версии 0.2.0');
    expect(statusLine({ ...base, state: 'error' })).toContain('Не удалось проверить обновления');
  });

  it('итог обновления: готово, откат, ошибка', () => {
    const r = { at: '2026-12-13T10:00:00Z', from: '0.1.1', to: '0.2.0', detail: '' };
    expect(resultLine({ ...r, outcome: 'applied' })).toContain('обновлено с версии 0.1.1 до 0.2.0');
    expect(resultLine({ ...r, outcome: 'rolled_back', detail: 'Не запустился.' })).toMatch(/возвращена версия 0\.1\.1\. Не запустился\./);
    expect(resultLine({ ...r, outcome: 'failed' })).toContain('не удалось');
  });

  it('кнопка «Обновить сейчас»: только при доступной версии и без неотвеченных запросов', () => {
    expect(canApply(base)).toBe(false);
    expect(canApply({ ...base, state: 'available', latest: '0.2.0' })).toBe(true);
    expect(canApply({ ...base, state: 'available', latest: '0.2.0', blocked: 'approvals_pending' })).toBe(false);
    // согласие на блокировку спрашивается в диалоге: кнопка доступна
    expect(canApply({ ...base, state: 'available', latest: '0.2.0', blocked: 'consent_required' })).toBe(true);
  });

  it('плашка на главной: «Только сообщать» и обязательное обновление', () => {
    const av = { ...base, state: 'available' as const, latest: '0.2.0' };
    expect(needsBanner(null)).toBe(false);
    expect(needsBanner(av)).toBe(false);
    expect(needsBanner({ ...av, policy: 'notify' })).toBe(true);
    expect(needsBanner({ ...av, forced: true })).toBe(true);
    expect(needsBanner({ ...av, policy: 'notify', enabled: false })).toBe(false);
    expect(needsBanner({ ...base, policy: 'notify' })).toBe(false);
  });

  it('тексты не содержат запрещённых слов словаря', () => {
    const all = [...POLICY_OPTIONS.map((o) => o.label), ...Object.values(POLICY_HELP), statusLine({ ...base, state: 'available', latest: '1', forced: true })].join(' ');
    expect(all).not.toMatch(FORBIDDEN_WORDS);
    expect(all).not.toMatch(FORBIDDEN_KEY);
  });
});
