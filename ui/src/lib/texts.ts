// Window texts that depend on API data: names of agents, fields, lock reasons, retention periods, decisions.
// The other texts live next to the screens (pages/*.tsx). One glossary: docs/ui-glossary.md:
// "vault password", "agent", "item", "password from the vault". The English interface never shows
// "master password", "MCP", "Playwright", "KDF", "terminal" or "key" outside the "For advanced users" block
// (checked by e2e and texts.test.ts). Every text goes through the dictionaries and follows the current language.
import { fmt, t, tText } from '@/i18n/runtime';
import { createT, englishMessages, type MessageKey } from '@/i18n';
import type { LockReason } from './types';

const AGENT_NAMES: Record<string, string> = {
  'claude-code': 'Claude Code',
  claude: 'Claude Code',
  codex: 'Codex',
  'qwen-code': 'Qwen Code',
  qwen: 'Qwen Code',
  // Agent Hub starts the broker itself; it introduces itself under this name when it checks an item too
  'agent-hub': 'Agent Hub',
  agent_hub: 'Agent Hub',
  'agent-hub-validator': 'Agent Hub',
};

export function agentName(id: string | null | undefined): string {
  if (!id || id.toLowerCase() === 'unknown') return t('format.agent.unknown');
  return AGENT_NAMES[id.toLowerCase()] ?? id;
}

const FIELD_NAME_KEYS = {
  password: 'format.field.password',
  username: 'format.field.username',
  totp: 'format.field.totp',
  notes: 'format.field.notes',
  uri: 'format.field.uri',
} as const satisfies Record<string, MessageKey>;

const SECRET_KEYS = {
  password: 'format.secret.password',
  username: 'format.secret.username',
  totp: 'format.secret.totp',
  notes: 'format.secret.notes',
  uri: 'format.secret.uri',
} as const satisfies Record<string, MessageKey>;

type KnownField = keyof typeof FIELD_NAME_KEYS;
const isKnownField = (f: string): f is KnownField => Object.hasOwn(FIELD_NAME_KEYS, f);

export function fieldName(f: string): string {
  return isKnownField(f) ? t(FIELD_NAME_KEYS[f]) : t('format.field.other', { name: f });
}

export function fieldList(fields: string[]): string {
  return fields.length === 0 ? t('format.field.password') : fmt.list(fields.map(fieldName));
}

/** What is taken from an item, as one phrase: `your password "Tracker PAT"`. */
export function secretPhrase(fields: string[], item: string): string {
  const list = fields.length === 0 ? ['password'] : fields;
  if (list.length === 1) {
    const f = list[0] as string;
    return isKnownField(f) ? t(SECRET_KEYS[f], { item }) : t('format.secret.other', { field: f, item });
  }
  return t('format.secret.several', { item, fields: fieldList(list) });
}

/** An item and a field from the log: "Tracker example:password" -> "Tracker example (password)". */
export function placeholderLabel(p: string): string {
  const i = p.lastIndexOf(':');
  if (i <= 0) return p;
  return `${p.slice(0, i)} (${fieldName(p.slice(i + 1))})`;
}

export function scopeLabel(scope: string): string {
  if (scope.startsWith('http:')) return scope.slice(5);
  if (scope === 'exec') return t('format.scope.exec');
  if (scope === 'write_file') return t('format.scope.writeFile');
  if (scope.startsWith('mcp:')) return t('format.scope.tool', { name: scope.slice(4) });
  return scope;
}

/** What exactly "always" allows (U-29): a site is a concrete address, the rest is "any ...". */
export function scopeReach(scope: string): string | null {
  if (scope === 'exec') return t('format.scope.reach.exec');
  if (scope === 'write_file') return t('format.scope.reach.writeFile');
  if (scope.startsWith('mcp:')) return t('format.scope.reach.tool');
  return null;
}

export const LOCK_REASONS: readonly LockReason[] = ['not_unlocked', 'manual', 'expired', 'auth_failed', 'idle', 'tampered', 'server_unreachable', 'restoring'];

const LOCK_REASON_KEYS = {
  not_unlocked: 'format.lock.not_unlocked',
  manual: 'format.lock.manual',
  expired: 'format.lock.expired',
  auth_failed: 'format.lock.auth_failed',
  idle: 'format.lock.idle',
  tampered: 'format.lock.tampered',
  server_unreachable: 'format.lock.server_unreachable',
  restoring: 'format.lock.restoring',
} as const satisfies Record<LockReason, MessageKey>;

export function lockReasonText(r: LockReason): string {
  return t(LOCK_REASON_KEYS[r]);
}

/** Password retention period; the labels come from the UX review (U-15). */
export function retentionLabel(days: number, withHints = false): string {
  if (days === 0) return t('format.retention.untilRestart');
  const base = t('format.retention.days', { count: days });
  if (!withHints) return base;
  if (days === 7) return t('format.retention.recommended', { label: base });
  if (days >= 30) return t('format.retention.longer', { label: base });
  return base;
}

/** The title of the retention choice (U-14). */
export const retentionTitle = (): string => t('format.retention.title');

/** The help under the retention choice (U-14, verbatim) and the sentence about the wrong hands (U-15). */
export const retentionHelp = (): string => t('format.retention.help');
export const retentionRisk = (): string => t('format.retention.risk');

/** The hint under the password field (U-14, verbatim). */
export const passwordHint = (): string => t('format.passwordHint');

const DECISION_KEYS = {
  allow_once: 'format.decision.allow_once',
  allow_always: 'format.decision.allow_always',
  allow_always_stored: 'format.decision.allow_always_stored',
  uri_match: 'format.decision.uri_match',
  ask_off: 'format.decision.ask_off',
  allowed_auto: 'format.decision.allowed_auto',
  deny: 'format.decision.deny',
  timeout: 'format.decision.timeout',
  revoked: 'format.decision.revoked',
  no_secrets: 'format.decision.no_secrets',
} as const satisfies Record<string, MessageKey>;

/** How a decision code reads for a person; an unknown code is returned as it is. */
export function decisionLabel(d: string): string {
  return Object.hasOwn(DECISION_KEYS, d) ? tText(DECISION_KEYS[d as keyof typeof DECISION_KEYS]) : d;
}

export const IDLE_CHOICES = [0, 15, 30, 60, 120, 240, 480];

export function idleLabel(minutes: number): string {
  if (minutes === 0) return t('format.idle.off');
  if (minutes < 60) return t('format.idle.minutes', { count: minutes });
  const h = minutes / 60;
  if (Number.isInteger(h)) return t('format.idle.hours', { count: h });
  return t('format.idle.minutes', { count: minutes });
}

/**
 * Words that the English window never shows outside the "For advanced users" block (U-40). Vitest and Playwright
 * check them against the English dictionary, so these are the English definitions.
 */
export const FORBIDDEN_WORDS = /master password|MCP|Playwright|\bKDF\b|terminal/i;
export const FORBIDDEN_KEY = /(^|[^a-z])key\b/i;
/** The only place with "key" is the retention help, verbatim from the review (U-14). */
export const KEY_ALLOWED = englishText('format.retention.help');

function englishText(key: MessageKey): string {
  return createT('en', englishMessages).text(key);
}
