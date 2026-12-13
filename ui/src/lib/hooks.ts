import { useCallback, useEffect, useRef, useState } from 'react';
import { asApiError, type ApiError } from './api';

/**
 * Действие по кнопке: пока оно выполняется, повторный запуск игнорируется (защита от двойного нажатия),
 * а `busy` блокирует кнопки. Ошибка возвращается как `ApiError`, а не выбрасывается.
 */
export function useAction() {
  const lock = useRef(false);
  const mounted = useRef(true);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const run = useCallback(async <T,>(fn: () => Promise<T>): Promise<{ ok: true; value: T } | { ok: false; error: ApiError } | null> => {
    if (lock.current) return null;
    lock.current = true;
    setBusy(true);
    try {
      return { ok: true, value: await fn() };
    } catch (e) {
      return { ok: false, error: asApiError(e) };
    } finally {
      lock.current = false;
      if (mounted.current) setBusy(false);
    }
  }, []);
  return { run, busy };
}

export interface AsyncState<T> {
  data: T | null;
  error: ApiError | null;
  loading: boolean;
  reload: () => void;
}

/** Загрузка данных экрана: загрузка → данные или ошибка с повтором. `intervalMs` — фоновое обновление без скелетонов. */
export function useAsync<T>(load: () => Promise<T>, deps: unknown[], intervalMs?: number): AsyncState<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [loading, setLoading] = useState(true);
  const [nonce, setNonce] = useState(0);
  const loadRef = useRef(load);
  loadRef.current = load;

  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const run = async (background: boolean) => {
      if (!background) setLoading(true);
      try {
        const v = await loadRef.current();
        if (!alive) return;
        setData(v);
        setError(null);
      } catch (e) {
        if (!alive) return;
        setError(asApiError(e));
      } finally {
        if (alive) setLoading(false);
      }
      if (alive && intervalMs) timer = setTimeout(() => void run(true), intervalMs);
    };
    void run(false);
    return () => {
      alive = false;
      if (timer) clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nonce, intervalMs, ...deps]);

  const reload = useCallback(() => setNonce((n) => n + 1), []);
  return { data, error, loading, reload };
}

/** Текущее время, обновляется раз в секунду (обратный отсчёт). */
export function useNow(active = true): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [active]);
  return now;
}
