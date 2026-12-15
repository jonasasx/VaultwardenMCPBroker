// The broker state for all screens: /api/status and /api/approvals are polled every 3 seconds.
// While the page polls, the daemon considers the window open and does not open the browser itself (docs/daemon-api.md).
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { applyDaemonLanguage, useT } from '@/i18n/runtime';
import { api, asApiError, onUnauthorized, type ApiError } from './api';
import { agentName } from './texts';
import { setFaviconDot, signalNewApproval } from './notify';
import type { Approval, Status } from './types';

export const POLL_MS = 3000;

interface StatusValue {
  status: Status | null;
  approvals: Approval[];
  /** The moment of the last approvals answer, for the countdown (milliseconds, Date.now()). */
  approvalsAt: number;
  /** The error of the last poll; the previous data stay on the screen. */
  error: ApiError | null;
  /** The first answer has not arrived yet. */
  loading: boolean;
  /** The window session is not valid (401). */
  unauthorized: boolean;
  /** The warning from the last unlock (the key was not written to the disk). */
  warning: string | null;
  setWarning: (w: string | null) => void;
  /** The message after an unlock: until which date the password is remembered. */
  unlockNote: string | null;
  setUnlockNote: (w: string | null) => void;
  /** The text for a screen reader about a new request (aria-live). */
  announcement: string;
  /** Applies the status from an action answer without waiting for the poll. */
  applyStatus: (s: Status) => void;
  refresh: () => Promise<void>;
}

const Ctx = createContext<StatusValue | null>(null);

export function StatusProvider({ children, enabled = true }: { children: ReactNode; enabled?: boolean }) {
  const [status, setStatus] = useState<Status | null>(null);
  const [approvals, setApprovals] = useState<Approval[]>([]);
  const [approvalsAt, setApprovalsAt] = useState(() => Date.now());
  const [error, setError] = useState<ApiError | null>(null);
  const [loading, setLoading] = useState(true);
  const [unauthorized, setUnauthorized] = useState(false);
  const [warning, setWarning] = useState<string | null>(null);
  const [unlockNote, setUnlockNote] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState('');
  const t = useT();
  const seen = useRef<Set<string> | null>(null);
  const alive = useRef(true);
  const stopped = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const inflight = useRef<Promise<void> | null>(null);

  const poll = useCallback(async () => {
    if (inflight.current) return inflight.current;
    const p = (async () => {
      try {
        const [s, a] = await Promise.all([api.status(), api.approvals()]);
        if (!alive.current) return;
        setStatus(s);
        void applyDaemonLanguage(s.language);
        setApprovals(a);
        setApprovalsAt(Date.now());
        setError(null);
      } catch (e) {
        if (!alive.current) return;
        const err = asApiError(e);
        if (err.status === 401) stopped.current = true;
        else setError(err);
      } finally {
        if (alive.current) setLoading(false);
        inflight.current = null;
      }
    })();
    inflight.current = p;
    return p;
  }, []);

  useEffect(() => {
    alive.current = true;
    stopped.current = false;
    const off = onUnauthorized(() => {
      stopped.current = true;
      setUnauthorized(true);
    });
    if (!enabled) return () => off();
    const loop = async () => {
      await poll();
      if (alive.current && !stopped.current) timer.current = setTimeout(() => void loop(), POLL_MS);
    };
    void loop();
    return () => {
      alive.current = false;
      off();
      if (timer.current) clearTimeout(timer.current);
    };
  }, [poll, enabled]);

  const applyStatus = useCallback((s: Status) => setStatus(s), []);

  useEffect(() => {
    const n = approvals.length;
    document.title = n > 0 ? t('shell.pageTitleWaiting', { count: n }) : t('shell.pageTitle');
    setFaviconDot(n > 0);
  }, [approvals.length, t]);

  // new requests: a message for the screen reader, a sound, a browser notification
  useEffect(() => {
    const ids = new Set(approvals.map((a) => a.id));
    if (seen.current === null) {
      // the first load: requests that are already waiting are news for the person too
      seen.current = new Set();
    }
    const fresh = approvals.filter((a) => !seen.current?.has(a.id));
    seen.current = ids;
    if (fresh.length === 0) return;
    const first = fresh[0] as Approval;
    const who = agentName(first.client !== 'unknown' ? first.client : first.agent);
    const text = t('shell.announce.newRequest', { agent: who, item: first.item });
    setAnnouncement(`${text}.${approvals.length > 1 ? ` ${t('shell.announce.total', { count: approvals.length })}` : ''}`);
    signalNewApproval(text);
    // the language is not a trigger: only a change of the request list announces
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [approvals]);

  const value = useMemo<StatusValue>(
    () => ({ status, approvals, approvalsAt, error, loading, unauthorized, warning, setWarning, unlockNote, setUnlockNote, announcement, applyStatus, refresh: poll }),
    [status, approvals, approvalsAt, error, loading, unauthorized, warning, unlockNote, announcement, applyStatus, poll],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStatus(): StatusValue {
  const v = useContext(Ctx);
  if (!v) throw new Error('StatusProvider is missing');
  return v;
}

/** The same without an exception when there is no provider (components that also work alone, for example in tests). */
export function useMaybeStatus(): StatusValue | null {
  return useContext(Ctx);
}
