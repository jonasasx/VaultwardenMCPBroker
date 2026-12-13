import { useState } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { AlertTriangle, BellRing, ShieldAlert } from 'lucide-react';
import { api, type ApiError } from '@/lib/api';
import { useAction } from '@/lib/hooks';
import { useStatus } from '@/lib/StatusContext';
import { agentName } from '@/lib/texts';
import { ErrorNotice } from './ErrorNotice';
import { Button } from './ui/button';

/** «1 запрос», «2 запроса», «5 запросов». */
export function requestsWord(n: number): string {
  const mod10 = n % 10;
  const mod100 = n % 100;
  const w = mod10 === 1 && mod100 !== 11 ? 'запрос' : mod10 >= 2 && mod10 <= 4 && (mod100 < 10 || mod100 >= 20) ? 'запроса' : 'запросов';
  return `${n} ${w}`;
}

/**
 * Плашки над всеми страницами: окно открыл агент (SB-01), файлы настроек изменены не через брокер, агент ждёт ответа
 * (U-45: на любой странице, кроме главной и мастера, где запросы и так видны), живая область для скринридера (U-38).
 */
export function GlobalBanners() {
  const { status, approvals, announcement, applyStatus } = useStatus();
  const loc = useLocation();
  const lock = useAction();
  const [lockError, setLockError] = useState<ApiError | null>(null);
  if (!status) return null;
  const agent = status.window_opened_by_agent;
  const onHome = loc.pathname === '/' || loc.pathname === '/setup';

  async function lockNow() {
    setLockError(null);
    const res = await lock.run(() => api.lock());
    if (!res) return;
    if (res.ok) applyStatus(res.value.status);
    else setLockError(res.error);
  }

  return (
    <>
      <div role="status" aria-live="assertive" className="sr-only" data-testid="approval-announcer">
        {announcement}
      </div>
      {(status.tamper_notice || agent || (approvals.length > 0 && !onHome)) && (
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-2 px-4 pt-4 sm:px-6" data-testid="global-banners">
          {status.tamper_notice && (
            <div role="alert" data-testid="tamper-banner" className="flex items-start gap-3 rounded-lg border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm">
              <ShieldAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
              <div>
                <p className="font-semibold">Файлы брокера изменил кто-то другой</p>
                <p>{status.tamper_notice}</p>
              </div>
            </div>
          )}
          {agent && (
            <div
              role="alert"
              data-testid="agent-window-banner"
              className="flex flex-col gap-2 rounded-lg border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm sm:flex-row sm:items-center sm:justify-between"
            >
              <div className="flex items-start gap-3">
                <AlertTriangle className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
                <p>
                  <span className="font-semibold">Окно открыл процесс агента {agentName(agent)}.</span> Если это были не вы, нажмите «Заблокировать». Менять защиту в этом окне нельзя.
                </p>
              </div>
              {status.state === 'unlocked' && (
                <Button variant="outline" onClick={() => void lockNow()} disabled={lock.busy} className="shrink-0">
                  Заблокировать
                </Button>
              )}
            </div>
          )}
          {lockError && <ErrorNotice error={lockError} />}
          {approvals.length > 0 && !onHome && (
            <div
              role="status"
              data-testid="waiting-banner"
              className="flex flex-col gap-2 rounded-lg border border-warning/60 bg-warning/15 px-3 py-2 text-sm sm:flex-row sm:items-center sm:justify-between"
            >
              <div className="flex items-center gap-3">
                <BellRing className="size-4 shrink-0 text-warning-strong" aria-hidden />
                <p className="font-semibold">Агент ждёт вашего ответа: {requestsWord(approvals.length)}</p>
              </div>
              <Link
                to="/"
                className="touch-target inline-flex min-h-8 shrink-0 items-center justify-center rounded-lg bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground outline-none hover:bg-primary/80"
              >
                Ответить
              </Link>
            </div>
          )}
        </div>
      )}
    </>
  );
}
