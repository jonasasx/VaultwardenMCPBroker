// Тексты окна, которые зависят от данных API: названия агентов, полей, причин блокировки, сроков, решений.
// Остальные тексты лежат рядом с экранами (pages/*.tsx). Единый словарь — docs/ui-glossary.md:
// «пароль от хранилища», «агент», «запись», «пароль из хранилища». Слова «мастер-пароль», «MCP», «Playwright»,
// «KDF», «терминал» и «ключ» вне блока «Для опытных» не показываем (проверяет e2e и texts.test.ts).
import type { LockReason } from './types';

const AGENT_NAMES: Record<string, string> = {
  'claude-code': 'Claude Code',
  claude: 'Claude Code',
  codex: 'Codex',
  'qwen-code': 'Qwen Code',
  qwen: 'Qwen Code',
  // Agent Hub запускает брокера сам; под этим именем он представляется и при проверке записи
  'agent-hub': 'Agent Hub',
  agent_hub: 'Agent Hub',
  'agent-hub-validator': 'Agent Hub',
  unknown: 'Неизвестный агент',
};

export function agentName(id: string | null | undefined): string {
  if (!id) return 'Неизвестный агент';
  return AGENT_NAMES[id.toLowerCase()] ?? id;
}

const FIELD_NAMES: Record<string, string> = {
  password: 'пароль',
  username: 'логин',
  totp: 'одноразовый код',
  notes: 'заметки',
  uri: 'адрес',
};

export function fieldName(f: string): string {
  return FIELD_NAMES[f] ?? `поле «${f}»`;
}

export function fieldList(fields: string[]): string {
  return fields.length === 0 ? 'пароль' : fields.map(fieldName).join(', ');
}

/** «вашим паролем «Tracker PAT»»: что именно берётся из записи, в творительном падеже. */
const FIELD_INSTRUMENTAL: Record<string, string> = {
  password: 'паролем',
  username: 'логином',
  totp: 'одноразовым кодом',
  notes: 'заметками',
  uri: 'адресом',
};

export function secretPhrase(fields: string[], item: string): string {
  const list = fields.length === 0 ? ['password'] : fields;
  if (list.length === 1) {
    const f = list[0] as string;
    const noun = FIELD_INSTRUMENTAL[f];
    return noun ? `вашим ${noun} «${item}»` : `полем «${f}» записи «${item}»`;
  }
  return `данными записи «${item}» (${fieldList(list)})`;
}

/** Запись и поле из журнала: «Tracker example:password» -> «Tracker example (пароль)». */
export function placeholderLabel(p: string): string {
  const i = p.lastIndexOf(':');
  if (i <= 0) return p;
  return `${p.slice(0, i)} (${fieldName(p.slice(i + 1))})`;
}

export function scopeLabel(scope: string): string {
  if (scope.startsWith('http:')) return scope.slice(5);
  if (scope === 'exec') return 'запуск команд';
  if (scope === 'write_file') return 'запись в файлы';
  if (scope.startsWith('mcp:')) return `инструмент «${scope.slice(4)}»`;
  return scope;
}

/** Что именно разрешено «всегда» (U-29): для сайта — конкретный адрес, для остального — «любые …». */
export function scopeReach(scope: string): string | null {
  if (scope === 'exec') return 'Любые команды';
  if (scope === 'write_file') return 'Любые файлы';
  if (scope.startsWith('mcp:')) return 'Любые вызовы этого инструмента';
  return null;
}

export const LOCK_REASON_TEXT: Record<LockReason, string> = {
  not_unlocked: 'Введите пароль от хранилища, чтобы агенты могли пользоваться записями.',
  manual: 'Вы заблокировали хранилище. Агенты не могут пользоваться записями.',
  expired: 'Срок хранения пароля истёк. Введите пароль от хранилища ещё раз.',
  auth_failed:
    'Сервер не принял сохранённый вход: возможно, вы сменили пароль от хранилища или вышли из учётной записи. Введите пароль заново.',
  idle: 'Хранилище заблокировано после долгого бездействия. Введите пароль от хранилища.',
  tampered: 'Сохранённый вход оказался повреждён и удалён. Введите пароль от хранилища заново.',
  server_unreachable: 'Сервер хранилища сейчас недоступен. Брокер повторяет попытку раз в минуту, вводить пароль не нужно.',
};

function daysWord(days: number): string {
  const mod10 = days % 10;
  const mod100 = days % 100;
  return mod10 === 1 && mod100 !== 11 ? 'день' : mod10 >= 2 && mod10 <= 4 && (mod100 < 10 || mod100 >= 20) ? 'дня' : 'дней';
}

/** Срок хранения пароля; подписи выбора — по ревью (U-15). */
export function retentionLabel(days: number, withHints = false): string {
  if (days === 0) return 'Пока не перезагружу компьютер';
  const base = `${days} ${daysWord(days)}`;
  if (!withHints) return base;
  if (days === 7) return `${base} (рекомендуем)`;
  if (days >= 30) return `${base} (реже вводить пароль, менее безопасно)`;
  return base;
}

/** Заголовок выбора срока (U-14). */
export const RETENTION_LABEL = 'Как долго не спрашивать пароль на этом компьютере';

/** Пояснение под выбором срока (U-14, дословно) и фраза про чужие руки (U-15). */
export const RETENTION_HELP =
  'Пароль брокер не хранит, а запоминает зашифрованный ключ доступа в защищённом хранилище Windows. Пока ключ действует, ваши агенты могут пользоваться паролями без повторного ввода. Чем короче срок, тем безопаснее.';
export const RETENTION_RISK =
  'Если компьютером пользуется кто-то ещё или он может оказаться в чужих руках, выбирайте короткий срок.';

/** Подпись под полем пароля (U-14, дословно). */
export const PASSWORD_HINT = 'Это пароль, которым вы входите в хранилище. Брокер его не сохраняет и агентам не передаёт';

export const DECISION_LABEL: Record<string, string> = {
  allow_once: 'разрешено один раз',
  allow_always: 'разрешено всегда',
  allow_always_stored: 'разрешено ранее («всегда»)',
  uri_match: 'адрес совпал с записью',
  ask_off: 'вопрос отключён в настройках',
  deny: 'запрещено',
  timeout: 'пользователь не ответил',
  revoked: 'разрешение отозвано',
  no_secrets: 'без записей',
};

export const IDLE_CHOICES = [0, 15, 30, 60, 120, 240, 480];

export function idleLabel(minutes: number): string {
  if (minutes === 0) return 'Выключена';
  if (minutes < 60) return `Через ${minutes} мин`;
  const h = minutes / 60;
  if (Number.isInteger(h)) return h === 1 ? 'Через 1 час' : `Через ${h} ${h < 5 ? 'часа' : 'часов'}`;
  return `Через ${minutes} мин`;
}

/** Слова, которых нет в окне вне блока «Для опытных» (U-40). Проверяют vitest и Playwright. */
export const FORBIDDEN_WORDS = /мастер-пароль|MCP|Playwright|\bKDF\b|терминал/i;
export const FORBIDDEN_KEY = /(^|[^а-яё])ключ/i;
/** Единственное место с «ключом» — подпись срока хранения, дословно из ревью (U-14). */
export const KEY_ALLOWED = RETENTION_HELP;
