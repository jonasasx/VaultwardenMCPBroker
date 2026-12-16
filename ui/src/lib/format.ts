// Formatting of dates, times and log events for people. Dates and times use Intl in the current language.
import type { MessageKey } from '@/i18n';
import { currentLocale, t } from '@/i18n/runtime';
import { agentName, decisionLabel, placeholderLabel, scopeLabel, secretPhrase } from './texts';
import type { Approval, AuditEvent, StoredDecision } from './types';

const two = (n: number) => String(n).padStart(2, '0');

function toDate(v: string | Date): Date {
  return typeof v === 'string' ? new Date(v) : v;
}

/** English is written "19 December 2026" (day first), so the English interface formats with en-GB; the clock is 24-hour everywhere. */
function intlLocale(): string {
  const l = currentLocale();
  return l === 'en' ? 'en-GB' : l;
}

const formatters = new Map<string, Intl.DateTimeFormat>();

function dtf(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const locale = intlLocale();
  const key = `${locale}|${JSON.stringify(options)}`;
  let f = formatters.get(key);
  if (!f) {
    f = new Intl.DateTimeFormat(locale, { hourCycle: 'h23', ...options });
    formatters.set(key, f);
  }
  return f;
}

/** "19 December 2026" (local time of the browser). Russian drops the trailing year mark, the other languages follow Intl. */
export function formatDate(v: string | Date): string {
  const d = toDate(v);
  if (Number.isNaN(d.getTime())) return '';
  const parts = dtf({ day: 'numeric', month: 'long', year: 'numeric' }).formatToParts(d);
  if (currentLocale() === 'ru') {
    const last = parts[parts.length - 1];
    if (last?.type === 'literal') parts.pop();
  }
  return parts.map((p) => p.value).join('');
}

export function formatTime(v: string | Date, seconds = false): string {
  const d = toDate(v);
  if (Number.isNaN(d.getTime())) return '';
  return dtf(seconds ? { hour: '2-digit', minute: '2-digit', second: '2-digit' } : { hour: '2-digit', minute: '2-digit' }).format(d);
}

/** For the log table: "12 Dec, 18:10:09". */
export function formatStamp(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return t('format.stamp', { date: dtf({ day: 'numeric', month: 'short' }).format(d), time: formatTime(d, true) });
}

export function formatDateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return t('format.dateTime', { date: formatDate(d), time: formatTime(d) });
}

/** "1:37" from seconds. */
export function formatCountdown(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 60)}:${two(s % 60)}`;
}

function parseYmd(ymd: string): [number, number, number] | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(ymd);
  return m ? [Number(m[1]), Number(m[2]) - 1, Number(m[3])] : null;
}

/** The start of the local day of a `YYYY-MM-DD` date in RFC 3339 UTC (parameter `since`). */
export function startOfLocalDayUtc(ymd: string): string | undefined {
  const p = parseYmd(ymd);
  if (!p) return undefined;
  const d = new Date(p[0], p[1], p[2], 0, 0, 0, 0);
  if (Number.isNaN(d.getTime())) return undefined;
  return d.toISOString().replace(/\.\d{3}Z$/, 'Z');
}

/** The end of the local day of a `YYYY-MM-DD` date, inclusive, in milliseconds. */
export function endOfLocalDayMs(ymd: string): number | undefined {
  const p = parseYmd(ymd);
  if (!p) return undefined;
  return new Date(p[0], p[1], p[2], 23, 59, 59, 999).getTime();
}

/**
 * The title of an agent request (U-05): "Claude Code asks to send a request to tracker.example.test with your password "Tracker PAT"".
 * `agent` is shown in bold in the card, `rest` is the rest of the phrase.
 */
export function approvalSentence(a: Pick<Approval, 'client' | 'item' | 'action' | 'host' | 'scope'> & { agent?: string | null; fields?: string[] }): {
  agent: string;
  rest: string;
} {
  const what = secretPhrase(a.fields ?? ['password'], a.item);
  const tool = a.scope.replace(/^mcp:/, '');
  const rest =
    a.action === 'http_request'
      ? t('format.approval.http', { host: a.host || t('format.approval.siteFallback'), what })
      : a.action === 'exec'
        ? t('format.approval.exec', { what })
        : a.action === 'write_file'
          ? t('format.approval.writeFile', { what })
          : a.action === 'mcp_tool'
            ? t('format.approval.mcpTool', { tool, what })
            : t('format.approval.other', { what });
  // the agent gave no clear name and the daemon found it among the processes: name the one that was found
  const unnamed = !a.client || a.client === 'unknown';
  const name = agentName(unnamed && a.agent && a.agent !== 'unknown' ? a.agent : a.client);
  // Agent Hub starts the broker for the sessions of other agents: name both
  return { agent: runsInHub(a) ? t('format.approval.viaHub', { agent: name }) : name, rest };
}

const HUB_ID = 'agent-hub';

/** The agent called itself Claude Code, Codex or Qwen Code and the broker was started by an Agent Hub process: that is how Agent Hub works. */
function runsInHub(a: { client: string; agent?: string | null }): boolean {
  if (!a.client || a.agent !== HUB_ID) return false;
  return ['Claude Code', 'Codex', 'Qwen Code'].includes(agentName(a.client));
}

export interface TrustNote {
  kind: 'unverified' | 'mismatch';
  text: string;
}

/**
 * The agent's name is self-declared (U-04): without a confirmation by the daemon, or when they disagree, we show a
 * yellow note and hide "Always".
 */
export function agentTrustNote(a: Pick<Approval, 'client' | 'agent'>): TrustNote | null {
  const named = a.client && a.client !== 'unknown';
  const found = a.agent && a.agent !== 'unknown' ? a.agent : null;
  if (!found) {
    return {
      kind: 'unverified',
      text: named ? t('format.trust.unverifiedNamed', { name: agentName(a.client) }) : t('format.trust.unverifiedAnonymous'),
    };
  }
  if (named && agentName(found) !== agentName(a.client) && !runsInHub(a)) {
    return { kind: 'mismatch', text: t('format.trust.mismatch', { name: agentName(a.client), found: agentName(found) }) };
  }
  return null;
}

/** The text about an address that does not match (U-06). */
export function hostMismatchText(a: Pick<Approval, 'host' | 'record_hosts'>): string {
  const rec = (a.record_hosts ?? []).join(', ');
  return rec ? t('format.hostMismatch.withRecord', { host: a.host || '', hosts: rec }) : t('format.hostMismatch.noRecord', { host: a.host || '' });
}

/** "What exactly": the request or command line, the file and the start of the content. */
export interface WhatLine {
  label: string;
  text: string;
  mono: boolean;
}

export function approvalWhat(a: Approval): WhatLine[] {
  const out: WhatLine[] = [];
  if (a.action === 'http_request') {
    const line = [a.method, `${a.host ?? ''}${a.path ?? ''}`].filter(Boolean).join(' ');
    if (line) out.push({ label: t('format.what.request'), text: line, mono: true });
  } else if (a.command_preview) {
    out.push({ label: a.action === 'mcp_tool' ? t('format.what.toolCall') : t('format.what.command'), text: a.command_preview, mono: true });
  }
  if (a.file_path) out.push({ label: t('format.what.file'), text: a.file_path, mono: true });
  if (a.template_preview) out.push({ label: t('format.what.contentStart'), text: a.template_preview, mono: true });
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
  /** For the filter by result. */
  outcome: Outcome;
  /** The status of the site's answer, if there was one. */
  httpStatus: number | null;
  detail: string;
  /** Everything visible in the row, lower case: for search. */
  haystack: string;
}

export type Outcome = 'ok' | 'denied' | 'error' | 'timeout' | 'locked' | 'info';

/** The outcomes in the order the filter lists them. */
export const OUTCOMES: readonly Outcome[] = ['ok', 'denied', 'error', 'timeout', 'locked', 'info'];

const OUTCOME_KEYS = {
  ok: 'format.outcome.ok',
  denied: 'format.outcome.denied',
  error: 'format.outcome.error',
  timeout: 'format.outcome.timeout',
  locked: 'format.outcome.locked',
  info: 'format.outcome.info',
} as const satisfies Record<Outcome, MessageKey>;

export function outcomeLabel(o: Outcome): string {
  return t(OUTCOME_KEYS[o]);
}

/** A log event that is a refusal because the vault is locked (the agent stopped). Older entries have only the error text. */
export function isLockedRefusal(e: AuditEvent): boolean {
  return e.code === 'vault_locked' || e.error === 'secret locked' || e.error === 'secret vault_locked';
}

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** The item and the field of the `ref` of an event: `item:field`, or `id:<uuid>:field` for the id form. */
export function splitRef(ref: string): { item: string; field: string } {
  const cut = ref.startsWith('id:') && UUID.test(ref.slice(3, 39)) ? ref.indexOf(':', 39) : ref.indexOf(':');
  return cut < 0 ? { item: ref, field: '' } : { item: ref.slice(0, cut), field: ref.slice(cut + 1) };
}

/**
 * A refused call in words: what was not found and what the agent was told to try instead ("Item not found: “X”; closest: A, B").
 * Empty for an event that has no code of a lookup failure.
 */
export function refusalText(e: AuditEvent): string {
  const { item, field } = splitRef(e.ref ?? '');
  // the entry written where an address was refused has no item: the entry next to it has
  if (!item) return '';
  const options = (e.options ?? []).join(', ');
  const p = { item, field, options };
  switch (e.code) {
    case 'item_not_found':
      return options ? t('format.refused.itemNotFoundNear', p) : t('format.refused.itemNotFound', p);
    case 'field_not_found':
      return options ? t('format.refused.fieldNotFound', p) : t('format.refused.fieldNotFoundBare', p);
    case 'field_empty':
      return t('format.refused.fieldEmpty', p);
    case 'item_ambiguous':
      return t('format.refused.itemAmbiguous', p);
    case 'field_ambiguous':
      return t('format.refused.fieldAmbiguous', p);
    case 'host_not_allowed':
      return options ? t('format.refused.hostNotAllowed', p) : t('format.refused.hostNotAllowedBare', p);
    default:
      return '';
  }
}

function vaultAction(note: string | undefined): string {
  const n = note ?? '';
  if (n.startsWith('unlock_failed')) return t('format.vault.unlockFailed');
  if (n.startsWith('unlock')) return t('format.vault.unlocked');
  if (n === 'lock') return t('format.vault.locked');
  if (n === 'expired') return t('format.vault.expired');
  if (n === 'auth_failed') return t('format.vault.authFailed');
  if (n === 'idle_lock') return t('format.vault.idleLock');
  if (n === 'tampered') return t('format.vault.tampered');
  if (n === 'restored') return t('format.vault.restored');
  if (n.startsWith('restore')) return t('format.vault.restoreFailed');
  if (n.startsWith('retention')) return t('format.vault.retentionShortened');
  if (n === 'save_failed') return t('format.vault.saveFailed');
  return t('format.vault.other');
}

/** The human view of a log event for the table and the "Recent activity" feed. */
export function describeEvent(e: AuditEvent): EventView {
  const system = ['vault', 'daemon', 'settings', 'ipc', 'verify', 'policy'].includes(e.tool);
  const agent = system ? t('format.broker') : agentName(e.client && e.client !== 'unknown' ? e.client : e.agent);
  const used = (e.placeholders ?? []).map(placeholderLabel);
  // a call that names an item only for its address (`destination_item`) uses no value: the item, no field
  const record = (used.length > 0 ? used : e.destination_item ? [e.destination_item] : []).join(', ');
  let address = '';
  if (e.host) address = `${e.host}${e.path ?? ''}`;
  else if (e.tool === 'approval' && e.note) address = scopeLabel(e.note);

  let action = '';
  if (e.tool === 'http_request') action = e.method ? t('format.action.networkMethod', { method: e.method }) : t('format.action.network');
  else if (e.tool === 'exec') action = t('format.action.exec');
  else if (e.tool === 'write_file') action = t('format.action.writeFile');
  else if (e.tool === 'find_items') action = t('format.action.findItems');
  else if (e.tool === 'approval') action = t('format.action.approval');
  else if (e.tool === 'vault') action = vaultAction(e.note);
  else if (e.tool === 'settings') action = t('format.action.settings');
  else if (e.tool === 'ipc') action = t('format.action.ipc');
  else if (e.tool === 'verify') action = t('format.action.verify');
  else if (e.tool === 'policy') action = t('format.action.policy');
  else if (e.tool === 'daemon') action = e.note === 'stop' ? t('format.action.daemonStop') : t('format.action.daemonStart');
  if (!action) action = t('format.action.tool', { tool: e.tool });

  let result = outcomeLabel('ok');
  let tone: EventView['tone'] = 'success';
  let outcome: Outcome = 'ok';
  if (isLockedRefusal(e)) {
    result = outcomeLabel('locked');
    tone = 'warning';
    outcome = 'locked';
  } else if (e.status === 'denied' || e.decision === 'deny') {
    result = outcomeLabel('denied');
    tone = 'destructive';
    outcome = 'denied';
  } else if (e.status === 'timeout' || e.decision === 'timeout') {
    result = outcomeLabel('timeout');
    tone = 'warning';
    outcome = 'timeout';
  } else if (e.status === 'error' || e.error) {
    result = outcomeLabel('error');
    tone = 'destructive';
    outcome = 'error';
  } else if (system && e.tool !== 'vault') {
    result = t('format.result.done');
    tone = 'secondary';
    outcome = 'info';
  }
  const decisionText = e.decision ? decisionLabel(e.decision) : '';
  // an unknown decision code has no text for a person
  const decision = e.decision && decisionText !== e.decision ? decisionText : '';
  // a refusal says why: what was not found and what the agent was offered; a search says what it looked for
  const reason = refusalText(e) || (e.tool === 'find_items' ? (e.query ? t('format.findItems.query', { query: e.query }) : t('format.findItems.all')) : '');
  const httpStatus = typeof e.http_status === 'number' && e.http_status > 0 ? e.http_status : null;
  const refItem = e.ref ? splitRef(e.ref) : null;
  const refLabel = refItem ? (refItem.field ? placeholderLabel(e.ref ?? '') : refItem.item) : '';
  const recordText = record || (e.ref && (isLockedRefusal(e) || e.code) ? refLabel : '');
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
    detail: reason || (decision.toLowerCase() === result.toLowerCase() ? '' : decision),
    haystack: [agent, recordText, address, action, result, decision, reason, httpStatus ?? ''].join(' ').toLowerCase(),
  };
}

/** The last use of an "always" permission by the log: an event of the same agent, item and scope (U-29). */
export function lastUsed(d: StoredDecision, events: AuditEvent[]): string | null {
  let best: string | null = null;
  for (const e of events) {
    if (e.decision !== 'allow_always_stored' || e.client !== d.client) continue;
    if (e.destination_item !== d.item && !(e.placeholders ?? []).some((p) => p === d.item || p.startsWith(`${d.item}:`))) continue;
    const sameScope = d.scope.startsWith('http:') ? e.tool === 'http_request' && `http:${(e.host ?? '').toLowerCase()}` === d.scope : d.scope.startsWith('mcp:') ? e.tool === d.scope.slice(4) : e.tool === d.scope;
    if (!sameScope) continue;
    if (!best || Date.parse(e.t) > Date.parse(best)) best = e.t;
  }
  return best;
}
