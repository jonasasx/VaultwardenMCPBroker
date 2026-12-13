// Состояние брокера для всех экранов: опрос /api/status и /api/approvals раз в 3 секунды.
// Пока страница опрашивает, демон считает окно открытым и не открывает браузер сам (docs/daemon-api.md).
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, asApiError, onUnauthorized, type ApiError } from './api';
import { agentName } from './texts';
import { setFaviconDot, signalNewApproval } from './notify';
import type { Approval, Status } from './types';

export const POLL_MS = 3000;

interface StatusValue {
  status: Status | null;
  approvals: Approval[];
  /** Момент последнего ответа approvals, для обратного отсчёта (миллисекунды, Date.now()). */
  approvalsAt: number;
  /** Ошибка последнего опроса; прежние данные остаются на экране. */
  error: ApiError | null;
  /** Первый ответ ещё не пришёл. */
  loading: boolean;
  /** Сессия окна недействительна (401). */
  unauthorized: boolean;
  /** Предупреждение от последней разблокировки (ключ не записан на диск). */
  warning: string | null;
  setWarning: (w: string | null) => void;
  /** Сообщение после разблокировки: до какого числа запомнен пароль. */
  unlockNote: string | null;
  setUnlockNote: (w: string | null) => void;
  /** Текст для скринридера о новом запросе (aria-live). */
  announcement: string;
  /** Применить статус из ответа действия, не дожидаясь опроса. */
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
    document.title = n > 0 ? `(${n}) Vaultwarden MCP Broker` : 'Vaultwarden MCP Broker';
    setFaviconDot(n > 0);
  }, [approvals.length]);

  // новые запросы: сообщение скринридеру, звук, уведомление браузера
  useEffect(() => {
    const ids = new Set(approvals.map((a) => a.id));
    if (seen.current === null) {
      // первая загрузка: запросы, которые уже ждут, тоже новость для человека
      seen.current = new Set();
    }
    const fresh = approvals.filter((a) => !seen.current?.has(a.id));
    seen.current = ids;
    if (fresh.length === 0) return;
    const first = fresh[0] as Approval;
    const who = agentName(first.client !== 'unknown' ? first.client : first.agent);
    const text = `Новый запрос: ${who} просит доступ к записи «${first.item}»`;
    setAnnouncement(`${text}.${approvals.length > 1 ? ` Всего ждут ответа: ${approvals.length}.` : ''}`);
    signalNewApproval(text);
  }, [approvals]);

  const value = useMemo<StatusValue>(
    () => ({ status, approvals, approvalsAt, error, loading, unauthorized, warning, setWarning, unlockNote, setUnlockNote, announcement, applyStatus, refresh: poll }),
    [status, approvals, approvalsAt, error, loading, unauthorized, warning, unlockNote, announcement, applyStatus, poll],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useStatus(): StatusValue {
  const v = useContext(Ctx);
  if (!v) throw new Error('StatusProvider отсутствует');
  return v;
}

/** То же без исключения, когда провайдера нет (компоненты, которые работают и отдельно, например в тестах). */
export function useMaybeStatus(): StatusValue | null {
  return useContext(Ctx);
}
