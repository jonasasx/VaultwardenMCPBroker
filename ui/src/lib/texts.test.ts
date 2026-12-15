import { afterEach, describe, expect, it } from 'vitest';
import { chooseLocale } from '@/i18n/runtime';
import {
  agentName,
  decisionLabel,
  fieldList,
  fieldName,
  FORBIDDEN_KEY,
  FORBIDDEN_WORDS,
  idleLabel,
  KEY_ALLOWED,
  lockReasonText,
  LOCK_REASONS,
  passwordHint,
  placeholderLabel,
  retentionHelp,
  retentionLabel,
  retentionRisk,
  retentionTitle,
  scopeLabel,
  scopeReach,
  secretPhrase,
} from './texts';

describe('texts (English)', () => {
  it('retention periods: the labels from the review (U-15) and the plural', () => {
    expect(retentionLabel(0, true)).toBe('Until I restart the computer');
    expect(retentionLabel(1)).toBe('1 day');
    expect(retentionLabel(3)).toBe('3 days');
    expect(retentionLabel(7, true)).toBe('7 days (recommended)');
    expect(retentionLabel(7)).toBe('7 days');
    expect(retentionLabel(14, true)).toBe('14 days');
    expect(retentionLabel(30, true)).toBe('30 days (fewer password prompts, less secure)');
    expect(retentionLabel(21)).toBe('21 days');
  });
  it('the texts about the password and the period: verbatim from the review (U-14)', () => {
    expect(passwordHint()).toBe('This is the password you use to sign in to the vault. The broker does not save it and does not pass it to agents.');
    expect(retentionTitle()).toBe('How long not to ask for the password on this computer');
    expect(retentionHelp()).toBe(
      'The broker does not store the password. It remembers an encrypted access key in the protected storage of Windows. While the key is valid, your agents can use passwords without entering them again. The shorter the period, the safer.',
    );
    expect(KEY_ALLOWED).toBe(retentionHelp());
    expect(retentionRisk()).toMatch(/wrong hands/);
  });
  it('names of agents and fields', () => {
    expect(agentName('claude-code')).toBe('Claude Code');
    expect(agentName('qwen-code')).toBe('Qwen Code');
    expect(agentName('my-agent')).toBe('my-agent');
    expect(agentName('agent-hub')).toBe('Agent Hub');
    expect(agentName('agent_hub')).toBe('Agent Hub');
    expect(agentName('agent-hub-validator')).toBe('Agent Hub');
    expect(agentName('unknown')).toBe('Unknown agent');
    expect(agentName(null)).toBe('Unknown agent');
    expect(fieldName('totp')).toBe('one-time code');
    expect(fieldList(['password', 'username'])).toBe('password and login');
    expect(fieldList(['password', 'username', 'totp'])).toBe('password, login, and one-time code');
    expect(fieldList(['token'])).toBe('field "token"');
    expect(fieldList([])).toBe('password');
    expect(placeholderLabel('Tracker example:password')).toBe('Tracker example (password)');
  });
  it('what is taken from an item reads as one phrase', () => {
    expect(secretPhrase(['password'], 'Tracker PAT')).toBe('your password "Tracker PAT"');
    expect(secretPhrase([], 'Tracker PAT')).toBe('your password "Tracker PAT"');
    expect(secretPhrase(['username'], 'X')).toBe('your login "X"');
    expect(secretPhrase(['token'], 'X')).toBe('the field "token" of the item "X"');
    expect(secretPhrase(['password', 'username'], 'X')).toBe('the data of the item "X" (password and login)');
  });
  it('the scope of an "always" decision and the "any" note', () => {
    expect(scopeLabel('http:tracker.example.test')).toBe('tracker.example.test');
    expect(scopeLabel('exec')).toBe('running commands');
    expect(scopeLabel('mcp:search')).toBe('tool "search"');
    expect(scopeReach('exec')).toBe('Any commands');
    expect(scopeReach('write_file')).toBe('Any files');
    expect(scopeReach('http:tracker.example.test')).toBeNull();
  });
  it('lock reasons and labels have no jargon (U-40) and use the glossary words', () => {
    const texts = [...LOCK_REASONS.map(lockReasonText), passwordHint(), retentionTitle(), retentionRisk()];
    for (const t of texts) {
      expect(t).not.toMatch(FORBIDDEN_WORDS);
      expect(t).not.toMatch(FORBIDDEN_KEY);
    }
    expect(LOCK_REASONS).toHaveLength(7);
    expect(lockReasonText('not_unlocked')).toMatch(/vault password/);
    expect(lockReasonText('manual')).toMatch(/Agents cannot use items/);
    expect(texts.join(' ')).not.toMatch(/master password|terminal/i);
  });
  it('decisions: known codes read as words, an unknown one stays as it is', () => {
    expect(decisionLabel('allow_once')).toBe('allowed once');
    expect(decisionLabel('deny')).toBe('denied');
    expect(decisionLabel('something_new')).toBe('something_new');
  });
  it('idle lock', () => {
    expect(idleLabel(0)).toBe('Off');
    expect(idleLabel(15)).toBe('After 15 min');
    expect(idleLabel(30)).toBe('After 30 min');
    expect(idleLabel(60)).toBe('After 1 hour');
    expect(idleLabel(240)).toBe('After 4 hours');
    expect(idleLabel(480)).toBe('After 8 hours');
  });
});

describe('texts (Russian)', () => {
  afterEach(async () => {
    await chooseLocale(null);
  });

  it('the helpers follow the language and give back the Russian wording', async () => {
    await chooseLocale('ru');
    expect(retentionLabel(0, true)).toBe('Пока не перезагружу компьютер');
    expect([1, 3, 7, 11, 21].map((d) => retentionLabel(d))).toEqual(['1 день', '3 дня', '7 дней', '11 дней', '21 день']);
    expect(retentionLabel(7, true)).toBe('7 дней (рекомендуем)');
    expect(retentionLabel(30, true)).toBe('30 дней (реже вводить пароль, менее безопасно)');
    expect(retentionTitle()).toBe('Как долго не спрашивать пароль на этом компьютере');
    expect(passwordHint()).toBe('Это пароль, которым вы входите в хранилище. Брокер его не сохраняет и агентам не передаёт');
    expect(agentName('unknown')).toBe('Неизвестный агент');
    expect(fieldName('username')).toBe('логин');
    expect(fieldList(['password', 'username'])).toBe('пароль и логин');
    expect(secretPhrase(['password'], 'Tracker PAT')).toBe('вашим паролем «Tracker PAT»');
    expect(secretPhrase(['username'], 'X')).toBe('вашим логином «X»');
    expect(secretPhrase(['token'], 'X')).toBe('полем «token» записи «X»');
    expect(scopeLabel('exec')).toBe('запуск команд');
    expect(scopeReach('write_file')).toBe('Любые файлы');
    expect(lockReasonText('manual')).toBe('Вы заблокировали хранилище. Агенты не могут пользоваться записями.');
    expect(decisionLabel('deny')).toBe('запрещено');
    expect([0, 30, 60, 240, 480].map(idleLabel)).toEqual(['Выключена', 'Через 30 мин', 'Через 1 час', 'Через 4 часа', 'Через 8 часов']);
  });
  it('the guards stay English and do not depend on the current language', async () => {
    await chooseLocale('ru');
    expect(FORBIDDEN_WORDS.test('master password')).toBe(true);
    expect(KEY_ALLOWED).toMatch(/encrypted access key/);
  });
});
