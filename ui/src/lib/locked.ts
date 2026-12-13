// Агент остановился из-за заблокированного хранилища (U-11): отказы «secret locked» из журнала за последние 10 минут.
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

/** Из событий журнала: отказы из-за блокировки не старше 10 минут, без повторов агент+запись. */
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

/** Отказы «хранилище заблокировано» за 10 минут; пока хранилище разблокировано, не опрашивает. */
export function useLockedRefusals(locked: boolean): Refusal[] {
  const { data } = useAsync(
    () => (locked ? api.audit({ since: new Date(Date.now() - LOCKED_WINDOW_MS).toISOString().replace(/\.\d{3}Z$/, 'Z'), limit: 100 }) : Promise.resolve([] as AuditEvent[])),
    [locked],
    locked ? 8000 : undefined,
  );
  return locked ? lockedRefusals(data ?? []) : [];
}
