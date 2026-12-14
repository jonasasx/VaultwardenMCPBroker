// An agent stopped because the vault is locked (U-11): "secret locked" refusals from the log of the last 10 minutes.
import { api } from './api';
import { agentName } from './texts';
import { isLockedRefusal } from './format';
import { useAsync } from './hooks';
import type { AuditEvent } from './types';

export const LOCKED_WINDOW_MS = 10 * 60 * 1000;

export interface Refusal {
  agent: string;
  item: string;
  t: string;
}

/** From the log events: refusals caused by the lock that are not older than 10 minutes, without repeats of agent + item. */
export function lockedRefusals(events: AuditEvent[], now = Date.now()): Refusal[] {
  const seen = new Set<string>();
  const out: Refusal[] = [];
  for (const e of events) {
    if (!isLockedRefusal(e) || now - Date.parse(e.t) > LOCKED_WINDOW_MS) continue;
    const agent = agentName(e.client && e.client !== 'unknown' ? e.client : e.agent);
    const ref = e.ref ?? '';
    const i = ref.lastIndexOf(':');
    const item = i > 0 ? ref.slice(0, i) : ref;
    const key = `${agent}\0${item}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ agent, item, t: e.t });
  }
  return out;
}

/** "Vault is locked" refusals of 10 minutes; while the vault is unlocked, it does not poll. */
export function useLockedRefusals(locked: boolean): Refusal[] {
  const { data } = useAsync(
    () => (locked ? api.audit({ since: new Date(Date.now() - LOCKED_WINDOW_MS).toISOString().replace(/\.\d{3}Z$/, 'Z'), limit: 100 }) : Promise.resolve([] as AuditEvent[])),
    [locked],
    locked ? 8000 : undefined,
  );
  return locked ? lockedRefusals(data ?? []) : [];
}
