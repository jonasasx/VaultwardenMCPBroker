import { afterEach, describe, expect, it } from 'vitest';
import { createT, loadMessages } from '@/i18n';
import { initLocale } from '@/i18n/runtime';
import type { UpdateInfo } from './types';
import { canApply, jobRunning, needsBanner, policyHelp, policyOptions, resultLine, statusLine } from './updates';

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
  job: null,
};

// words the plain interface text must not contain (docs/ui-glossary.md)
const FORBIDDEN = /master password|MCP|Playwright|\bKDF\b|terminal/i;

describe('Updates section', () => {
  afterEach(() => initLocale('en'));

  it('the state line for every state', () => {
    expect(statusLine({ ...base, state: 'unchecked', checked_at: null })).toBe('No check has been made yet.');
    expect(statusLine(base)).toContain('You have the latest version.');
    expect(statusLine(base)).toContain('Checked 13 December 2026');
    expect(statusLine({ ...base, state: 'up_to_date', checked_at: null })).toBe('You have the latest version.');
    expect(statusLine({ ...base, state: 'available', latest: '0.2.0' })).toContain('Version 0.2.0 is available.');
    expect(statusLine({ ...base, state: 'available', latest: '0.2.0', forced: true })).toContain('It is required');
    expect(statusLine({ ...base, state: 'applying', latest: '0.2.0' })).toContain('Updating to version 0.2.0');
    expect(statusLine({ ...base, state: 'error' })).toContain('Could not check for updates');
  });

  it('the result of an update: done, rolled back, failed', () => {
    const r = { at: '2026-12-13T10:00:00Z', from: '0.1.1', to: '0.2.0', detail: '' };
    expect(resultLine({ ...r, outcome: 'applied' })).toContain('updated from version 0.1.1 to 0.2.0');
    expect(resultLine({ ...r, outcome: 'rolled_back', detail: 'It did not start.' })).toMatch(/version 0\.1\.1 was restored\. It did not start\./);
    expect(resultLine({ ...r, outcome: 'failed' })).toContain('failed');
  });

  it('"Update now" is offered only for an available version and no waiting requests', () => {
    expect(canApply(base)).toBe(false);
    expect(canApply({ ...base, state: 'available', latest: '0.2.0' })).toBe(true);
    expect(canApply({ ...base, state: 'available', latest: '0.2.0', blocked: 'approvals_pending' })).toBe(false);
    // the consent to the lock is asked in a dialog: the button is available
    expect(canApply({ ...base, state: 'available', latest: '0.2.0', blocked: 'consent_required' })).toBe(true);
  });

  it('the banner on the home page: "Only notify" and a required update', () => {
    const av = { ...base, state: 'available' as const, latest: '0.2.0' };
    expect(needsBanner(null)).toBe(false);
    expect(needsBanner(av)).toBe(false);
    expect(needsBanner({ ...av, policy: 'notify' })).toBe(true);
    expect(needsBanner({ ...av, forced: true })).toBe(true);
    expect(needsBanner({ ...av, policy: 'notify', enabled: false })).toBe(false);
    expect(needsBanner({ ...base, policy: 'notify' })).toBe(false);
  });

  it('a running job: the state line says what is going on, a finished one changes nothing', () => {
    const job = { id: 1, started_at: '2026-12-13T10:00:00Z', finished_at: null, error: null };
    const check = { ...base, job: { ...job, kind: 'check' as const, phase: 'running' as const } };
    const apply = { ...base, state: 'available' as const, latest: '0.2.0', job: { ...job, kind: 'apply' as const, phase: 'running' as const } };
    expect(statusLine(check)).toBe('Checking for updates…');
    expect(statusLine(apply)).toBe('Downloading version 0.2.0 and verifying its signature…');
    expect(jobRunning(check)).toBe(true);
    expect(jobRunning(check, 'apply')).toBe(false);
    expect(jobRunning(apply, 'apply')).toBe(true);
    expect(jobRunning(null)).toBe(false);
    const done = { ...base, job: { ...job, kind: 'check' as const, phase: 'done' as const, finished_at: '2026-12-13T10:00:02Z' } };
    expect(jobRunning(done)).toBe(false);
    expect(statusLine(done)).toContain('You have the latest version.');
  });

  it('the glossary terms and no forbidden words', () => {
    expect(policyOptions().map((o) => o.label)).toEqual(['Only notify', 'Install automatically', 'Do not check']);
    const all = [...policyOptions().map((o) => o.label), policyHelp('auto'), policyHelp('notify'), policyHelp('off'), statusLine({ ...base, state: 'available', latest: '1', forced: true })].join(' ');
    expect(all).not.toMatch(FORBIDDEN);
  });

  it('Russian: texts, version and date in the language of the window', async () => {
    await initLocale('ru');
    expect(statusLine({ ...base, state: 'available', latest: '0.2.0' })).toBe('Доступна версия 0.2.0. Проверено 13 декабря 2026, 10:00.');
    expect(policyOptions().map((o) => o.label)).toEqual(['Только сообщать', 'Ставить автоматически', 'Не проверять']);
    expect(resultLine({ at: '2026-12-13T10:00:00Z', from: '0.1.1', to: '0.2.0', detail: 'Не запустился.', outcome: 'rolled_back' })).toMatch(
      /возвращена версия 0\.1\.1\. Не запустился\.$/,
    );
  });

  it('Russian: plural forms of the number of agents', async () => {
    const t = createT('ru', await loadMessages('ru'));
    expect([1, 2, 5, 21, 11].map((count) => t('home.status.agentsOnline', { count }))).toEqual([
      'на связи 1 агент',
      'на связи 2 агента',
      'на связи 5 агентов',
      'на связи 21 агент',
      'на связи 11 агентов',
    ]);
  });
});
