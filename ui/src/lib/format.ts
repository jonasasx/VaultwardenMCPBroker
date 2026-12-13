// Форматирование дат, времени и событий журнала для людей.
import { agentName, DECISION_LABEL, placeholderLabel, scopeLabel, secretPhrase } from './texts';
import type { Approval, AuditEvent, StoredDecision } from './types';

const MONTHS_GEN = ['января', 'февраля', 'марта', 'апреля', 'мая', 'июня', 'июля', 'августа', 'сентября', 'октября', 'ноября', 'декабря'];
const MONTHS_SHORT = ['янв', 'фев', 'мар', 'апр', 'мая', 'июн', 'июл', 'авг', 'сен', 'окт', 'ноя', 'дек'];

const two = (n: number) => String(n).padStart(2, '0');

function toDate(v: string | Date): Date {
  return typeof v === 'string' ? new Date(v) : v;
}

/** «19 декабря 2026» (местное время браузера, без «г.»). */
export function formatDate(v: string | Date): string {
  const d = toDate(v);
  if (Number.isNaN(d.getTime())) return '';
  return `${two(d.getDate())} ${MONTHS_GEN[d.getMonth()]} ${d.getFullYear()}`;
}

export function formatTime(v: string | Date, seconds = false): string {
  const d = toDate(v);
  if (Number.isNaN(d.getTime())) return '';
  return `${two(d.getHours())}:${two(d.getMinutes())}${seconds ? `:${two(d.getSeconds())}` : ''}`;
}

/** Для таблицы журнала: «12 дек, 18:10:09». */
export function formatStamp(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return `${two(d.getDate())} ${MONTHS_SHORT[d.getMonth()]}, ${formatTime(d, true)}`;
}

export function formatDateTime(iso: string): string {
  return `${formatDate(iso)}, ${formatTime(iso)}`;
}

/** «1:37» из секунд. */
export function formatCountdown(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${two(s % 60)}`;
}

function parseYmd(ymd: string): [number, number, number] | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(ymd);
  return m ? [Number(m[1]), Number(m[2]) - 1, Number(m[3])] : null;
}

/** Начало локальных суток даты `YYYY-MM-DD` в RFC 3339 UTC (параметр `since`). */
export function startOfLocalDayUtc(ymd: string): string | undefined {
  const p = parseYmd(ymd);
  if (!p) return undefined;
  const d = new Date(p[0], p[1], p[2], 0, 0, 0, 0);
  if (Number.isNaN(d.getTime())) return undefined;
  return d.toISOString().replace(/\.\d{3}Z$/, 'Z');
}

/** Конец локальных суток даты `YYYY-MM-DD` включительно, в миллисекундах. */
export function endOfLocalDayMs(ymd: string): number | undefined {
  const p = parseYmd(ymd);
  if (!p) return undefined;
  return new Date(p[0], p[1], p[2], 23, 59, 59, 999).getTime();
}

/**
 * Заголовок запроса агента (U-05): «Claude Code просит отправить запрос на tracker.example.test с вашим паролем «Tracker PAT»».
 * `agent` выделяется в карточке жирным, `rest` — остальная фраза.
 */
export function approvalSentence(a: Pick<Approval, 'client' | 'item' | 'action' | 'host' | 'scope'> & { agent?: string | null; fields?: string[] }): {
  agent: string;
  rest: string;
} {
  const what = secretPhrase(a.fields ?? ['password'], a.item);
  const tool = a.scope.replace(/^mcp:/, '');
  const rest =
    a.action === 'http_request'
      ? `просит отправить запрос на ${a.host || 'сайт'} с ${what}`
      : a.action === 'exec'
        ? `просит запустить команду с ${what}`
        : a.action === 'write_file'
          ? `просит записать файл с ${what}`
          : a.action === 'mcp_tool'
            ? `просит вызвать инструмент «${tool}» с ${what}`
            : `просит использовать ${what}`;
  // агент назвался неопределённо, а демон его узнал по процессам: называем найденного
  const unnamed = !a.client || a.client === 'unknown';
  const name = agentName(unnamed && a.agent && a.agent !== 'unknown' ? a.agent : a.client);
  // Agent Hub запускает брокера для сессий других агентов: называем обоих
  return { agent: runsInHub(a) ? `${name} (через Agent Hub)` : name, rest };
}

const HUB_ID = 'agent-hub';

/** Агент назвался Claude Code, Codex или Qwen Code, а брокера запустил процесс Agent Hub: так и устроен Agent Hub. */
function runsInHub(a: { client: string; agent?: string | null }): boolean {
  if (!a.client || a.agent !== HUB_ID) return false;
  return ['Claude Code', 'Codex', 'Qwen Code'].includes(agentName(a.client));
}

export interface TrustNote {
  kind: 'unverified' | 'mismatch';
  text: string;
}

/**
 * Имя агента самозаявленное (U-04): без подтверждения демоном или при расхождении показываем жёлтую плашку,
 * а «Всегда» прячем.
 */
export function agentTrustNote(a: Pick<Approval, 'client' | 'agent'>): TrustNote | null {
  const named = a.client && a.client !== 'unknown';
  const found = a.agent && a.agent !== 'unknown' ? a.agent : null;
  if (!found) {
    return {
      kind: 'unverified',
      text: named
        ? `Агент назвался «${agentName(a.client)}», но брокер не смог это проверить. Если вы не просили агента об этом, нажмите «Запретить».`
        : 'Агент не назвался, и брокер не смог его определить. Если вы не просили об этом, нажмите «Запретить».',
    };
  }
  if (named && agentName(found) !== agentName(a.client) && !runsInHub(a)) {
    return {
      kind: 'mismatch',
      text: `Агент назвался «${agentName(a.client)}», а брокер нашёл запущенным «${agentName(found)}». Если вы не просили об этом, нажмите «Запретить».`,
    };
  }
  return null;
}

/** Текст о несовпадении адреса (U-06). */
export function hostMismatchText(a: Pick<Approval, 'host' | 'record_hosts'>): string {
  const rec = (a.record_hosts ?? []).join(', ');
  return rec
    ? `Адрес запроса ${a.host || ''} не совпадает с адресом записи: ${rec}. Разрешайте, только если вы это ожидали.`
    : `Адрес запроса ${a.host || ''} не совпадает с адресом записи. Разрешайте, только если вы это ожидали.`;
}

/** «Что именно»: строка запроса или команды, файл и начало содержимого. */
export interface WhatLine {
  label: string;
  text: string;
  mono: boolean;
}

export function approvalWhat(a: Approval): WhatLine[] {
  const out: WhatLine[] = [];
  if (a.action === 'http_request') {
    const line = [a.method, `${a.host ?? ''}${a.path ?? ''}`].filter(Boolean).join(' ');
    if (line) out.push({ label: 'Запрос', text: line, mono: true });
  } else if (a.command_preview) {
    out.push({ label: a.action === 'mcp_tool' ? 'Вызов инструмента' : 'Команда', text: a.command_preview, mono: true });
  }
  if (a.file_path) out.push({ label: 'Файл', text: a.file_path, mono: true });
  if (a.template_preview) out.push({ label: 'Начало содержимого', text: a.template_preview, mono: true });
  return out;
}

export interface EventView {
  time: string;
  fullTime: string;
  agent: string;
  record: string;
  address: string;
  action: string;
  result: string;
  tone: 'success' | 'destructive' | 'warning' | 'secondary';
  /** Для фильтра по результату. */
  outcome: Outcome;
  /** Статус ответа сайта, если был. */
  httpStatus: number | null;
  detail: string;
  /** Всё видимое в строке в нижнем регистре: для поиска. */
  haystack: string;
}

export type Outcome = 'ok' | 'denied' | 'error' | 'timeout' | 'locked' | 'info';

export const OUTCOME_LABEL: Record<Outcome, string> = {
  ok: 'Выполнено',
  denied: 'Отказано',
  error: 'Ошибка',
  timeout: 'Пользователь не ответил',
  locked: 'Хранилище было заблокировано',
  info: 'Служебные события',
};

/** Событие журнала — отказ из-за заблокированного хранилища (агент остановился). */
export function isLockedRefusal(e: AuditEvent): boolean {
  return e.error === 'secret locked';
}

const TOOL_ACTION: Record<string, string> = {
  http_request: 'Запрос по сети',
  exec: 'Запуск команды',
  write_file: 'Запись в файл',
};

function vaultAction(note: string | undefined): string {
  const n = note ?? '';
  if (n.startsWith('unlock_failed')) return 'Неудачная попытка разблокировки';
  if (n.startsWith('unlock')) return 'Хранилище разблокировано';
  if (n === 'lock') return 'Хранилище заблокировано';
  if (n === 'expired') return 'Срок хранения пароля истёк';
  if (n === 'auth_failed') return 'Сервер не принял сохранённый вход';
  if (n === 'idle_lock') return 'Блокировка после бездействия';
  if (n === 'tampered') return 'Сохранённый вход повреждён';
  if (n === 'restored') return 'Вход восстановлен после перезапуска';
  if (n.startsWith('restore')) return 'Не удалось восстановить вход после перезапуска';
  if (n.startsWith('retention')) return 'Срок хранения сокращён';
  if (n === 'save_failed') return 'Пароль не удалось запомнить на диске';
  return 'Хранилище';
}

/** Человеческое представление события журнала для таблицы и ленты «Последние действия». */
export function describeEvent(e: AuditEvent): EventView {
  const system = ['vault', 'daemon', 'settings', 'ipc'].includes(e.tool);
  const agent = system ? 'Брокер' : agentName(e.client && e.client !== 'unknown' ? e.client : e.agent);
  const record = (e.placeholders ?? []).map(placeholderLabel).join(', ');
  let address = '';
  if (e.host) address = `${e.host}${e.path ?? ''}`;
  else if (e.tool === 'approval' && e.note) address = scopeLabel(e.note);

  let action = TOOL_ACTION[e.tool] ?? '';
  if (e.tool === 'http_request' && e.method) action = `Запрос по сети (${e.method})`;
  if (e.tool === 'approval') action = 'Ответ на запрос агента';
  if (e.tool === 'vault') action = vaultAction(e.note);
  if (e.tool === 'settings') action = 'Изменение настроек';
  if (e.tool === 'ipc') action = 'Отказ постороннему процессу';
  if (e.tool === 'daemon') action = e.note === 'stop' ? 'Брокер остановлен' : 'Брокер запущен';
  if (!action) action = `Вызов «${e.tool}»`;

  let result = 'Выполнено';
  let tone: EventView['tone'] = 'success';
  let outcome: Outcome = 'ok';
  if (isLockedRefusal(e)) {
    result = 'Хранилище было заблокировано';
    tone = 'warning';
    outcome = 'locked';
  } else if (e.status === 'denied' || e.decision === 'deny') {
    result = 'Отказано';
    tone = 'destructive';
    outcome = 'denied';
  } else if (e.status === 'timeout' || e.decision === 'timeout') {
    result = 'Пользователь не ответил';
    tone = 'warning';
    outcome = 'timeout';
  } else if (e.status === 'error' || e.error) {
    result = 'Ошибка';
    tone = 'destructive';
    outcome = 'error';
  } else if (system && e.tool !== 'vault') {
    result = 'Готово';
    tone = 'secondary';
    outcome = 'info';
  }
  const decision = e.decision ? (DECISION_LABEL[e.decision] ?? '') : '';
  const httpStatus = typeof e.http_status === 'number' && e.http_status > 0 ? e.http_status : null;
  const recordText = record || (isLockedRefusal(e) && e.ref ? placeholderLabel(e.ref) : '');
  return {
    time: formatStamp(e.t),
    fullTime: formatDateTime(e.t),
    agent,
    record: recordText || '—',
    address: address || '—',
    action,
    result,
    tone,
    outcome,
    httpStatus,
    detail: decision.toLowerCase() === result.toLowerCase() ? '' : decision,
    haystack: [agent, recordText, address, action, result, decision, httpStatus ?? ''].join(' ').toLowerCase(),
  };
}

/** Последнее использование разрешения «всегда» по журналу: событие того же агента, записи и области (U-29). */
export function lastUsed(d: StoredDecision, events: AuditEvent[]): string | null {
  let best: string | null = null;
  for (const e of events) {
    if (e.decision !== 'allow_always_stored' || e.client !== d.client) continue;
    if (!(e.placeholders ?? []).some((p) => p === d.item || p.startsWith(`${d.item}:`))) continue;
    const sameScope = d.scope.startsWith('http:') ? e.tool === 'http_request' && `http:${(e.host ?? '').toLowerCase()}` === d.scope : d.scope.startsWith('mcp:') ? e.tool === d.scope.slice(4) : e.tool === d.scope;
    if (!sameScope) continue;
    if (!best || Date.parse(e.t) > Date.parse(best)) best = e.t;
  }
  return best;
}
