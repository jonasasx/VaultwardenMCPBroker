// Signing in to the window: the token from the address fragment is erased at once and exchanged for a session. Its value stays only in the memory of the tab and travels in the X-Broker-Session header.
// The token is one-time, so the exchange runs exactly once and not in a React effect (StrictMode runs effects twice).
import { api, asApiError, type ApiError } from './api';

export type InitialView = 'status' | 'unlock' | 'approvals';

export interface Boot {
  view: InitialView;
  /** Resolves when the exchange is over; an exchange error is the value, not an exception. */
  ready: Promise<ApiError | null>;
}

let boot: Boot | null = null;

export function parseHash(hash: string): { token: string | null; view: InitialView } {
  const p = new URLSearchParams(hash.replace(/^#/, ''));
  const v = p.get('view');
  return { token: p.get('token'), view: v === 'unlock' || v === 'approvals' ? v : 'status' };
}

export function bootstrapSession(): Boot {
  if (boot) return boot;
  const { token, view } = parseHash(window.location.hash);
  if (window.location.hash) {
    // the address without the token is what goes to the history and the address bar
    window.history.replaceState(null, '', window.location.pathname + window.location.search);
  }
  const ready = token
    ? api
        .session(token)
        .then(() => null)
        .catch((e: unknown) => asApiError(e))
    : Promise.resolve(null);
  boot = { view, ready };
  return boot;
}

/** For tests only. */
export function resetBootstrapForTests(): void {
  boot = null;
}
