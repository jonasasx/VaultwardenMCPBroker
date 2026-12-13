import { describe, expect, it } from 'vitest';
import {
  agentName,
  fieldList,
  FORBIDDEN_KEY,
  FORBIDDEN_WORDS,
  idleLabel,
  LOCK_REASON_TEXT,
  PASSWORD_HINT,
  RETENTION_HELP,
  RETENTION_LABEL,
  RETENTION_RISK,
  retentionLabel,
  scopeLabel,
  scopeReach,
  secretPhrase,
} from './texts';

describe('тексты', () => {
  it('сроки хранения: подписи из ревью (U-15) и склонение', () => {
    expect(retentionLabel(0, true)).toBe('Пока не перезагружу компьютер');
    expect(retentionLabel(1)).toBe('1 день');
    expect(retentionLabel(3)).toBe('3 дня');
    expect(retentionLabel(7, true)).toBe('7 дней (рекомендуем)');
    expect(retentionLabel(7)).toBe('7 дней');
    expect(retentionLabel(14, true)).toBe('14 дней');
    expect(retentionLabel(30, true)).toBe('30 дней (реже вводить пароль, менее безопасно)');
    expect(retentionLabel(21)).toBe('21 день');
    expect(retentionLabel(11)).toBe('11 дней');
  });
  it('тексты про пароль и срок: дословно из ревью (U-14), без противоречия «не запоминает»/«помнить»', () => {
    expect(PASSWORD_HINT).toBe('Это пароль, которым вы входите в хранилище. Брокер его не сохраняет и агентам не передаёт');
    expect(RETENTION_LABEL).toBe('Как долго не спрашивать пароль на этом компьютере');
    expect(RETENTION_HELP).toBe(
      'Пароль брокер не хранит, а запоминает зашифрованный ключ доступа в защищённом хранилище Windows. Пока ключ действует, ваши агенты могут пользоваться паролями без повторного ввода. Чем короче срок, тем безопаснее.',
    );
    expect(RETENTION_RISK).toMatch(/чужих руках/);
    expect(RETENTION_LABEL).not.toMatch(/помнить/);
  });
  it('названия агентов и полей', () => {
    expect(agentName('claude-code')).toBe('Claude Code');
    expect(agentName('qwen-code')).toBe('Qwen Code');
    expect(agentName('my-agent')).toBe('my-agent');
    expect(agentName('agent-hub')).toBe('Agent Hub');
    expect(agentName('agent_hub')).toBe('Agent Hub');
    expect(agentName('agent-hub-validator')).toBe('Agent Hub');
    expect(agentName('unknown')).toBe('Неизвестный агент');
    expect(fieldList(['password', 'username'])).toBe('пароль, логин');
    expect(fieldList(['token'])).toBe('поле «token»');
  });
  it('что берётся из записи, в творительном падеже', () => {
    expect(secretPhrase(['password'], 'Tracker PAT')).toBe('вашим паролем «Tracker PAT»');
    expect(secretPhrase([], 'Tracker PAT')).toBe('вашим паролем «Tracker PAT»');
    expect(secretPhrase(['username'], 'X')).toBe('вашим логином «X»');
    expect(secretPhrase(['token'], 'X')).toBe('полем «token» записи «X»');
    expect(secretPhrase(['password', 'username'], 'X')).toBe('данными записи «X» (пароль, логин)');
  });
  it('область решения «всегда» и пометка «любые»', () => {
    expect(scopeLabel('http:tracker.example.test')).toBe('tracker.example.test');
    expect(scopeLabel('exec')).toBe('запуск команд');
    expect(scopeLabel('mcp:search')).toBe('инструмент «search»');
    expect(scopeReach('exec')).toBe('Любые команды');
    expect(scopeReach('write_file')).toBe('Любые файлы');
    expect(scopeReach('http:tracker.example.test')).toBeNull();
  });
  it('причины блокировки и подписи не содержат жаргона (U-40)', () => {
    for (const t of [...Object.values(LOCK_REASON_TEXT), PASSWORD_HINT, RETENTION_LABEL, RETENTION_RISK]) {
      expect(t).not.toMatch(FORBIDDEN_WORDS);
      expect(t).not.toMatch(FORBIDDEN_KEY);
    }
    expect(Object.keys(LOCK_REASON_TEXT)).toHaveLength(7);
  });
  it('автоблокировка', () => {
    expect(idleLabel(0)).toBe('Выключена');
    expect(idleLabel(30)).toBe('Через 30 мин');
    expect(idleLabel(60)).toBe('Через 1 час');
    expect(idleLabel(240)).toBe('Через 4 часа');
    expect(idleLabel(480)).toBe('Через 8 часов');
  });
});
