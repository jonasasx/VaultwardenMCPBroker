import { useState } from 'react';
import { Link, useLocation } from 'react-router-dom';
import { AlertTriangle, BellRing, ShieldAlert, ShieldOff } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { useAction } from '@/lib/hooks';
import { t } from '@/i18n/runtime';
import { formatDateTime } from '@/lib/format';
import { useStatus } from '@/lib/StatusContext';
import { agentName } from '@/lib/texts';
import { ErrorNotice } from './ErrorNotice';
import { Button } from './ui/button';

/** "1 request", "2 requests" (the plural forms of the current language). */
export function requestsWord(n: number): string {
  return t('shell.requests', { count: n });
}

/**
 * Banners above all pages: the window was opened by an agent (SB-01), the settings files were changed outside the broker, an agent waits for an answer
 * (U-45: on any page except the home page and the wizard, where the requests are visible anyway), a live region for a screen reader (U-38).
 */
export function GlobalBanners() {
  const tr = useT();
  const { status, approvals, announcement, applyStatus, refresh } = useStatus();
  const loc = useLocation();
  const lock = useAction();
  const back = useAction();
  const [lockError, setLockError] = useState<ApiError | null>(null);
  const [backError, setBackError] = useState<ApiError | null>(null);
  if (!status) return null;
  const agent = status.window_opened_by_agent;
  const unattended = status.approval?.mode === 'allow_all';
  const until = status.approval?.until ? formatDateTime(status.approval.until) : '';
  const onHome = loc.pathname === '/' || loc.pathname === '/setup';

  /** One click: the questions come back (no code: turning a protection on needs none). */
  async function questionsBack() {
    setBackError(null);
    const res = await back.run(() => api.saveSettings({ approval_mode: 'ask' }));
    if (!res) return;
    if (res.ok) await refresh();
    else setBackError(res.error);
  }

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
      {(status.tamper_notice || agent || unattended || (approvals.length > 0 && !onHome)) && (
        <div className="mx-auto flex w-full max-w-6xl flex-col gap-2 px-4 pt-4 sm:px-6" data-testid="global-banners">
          {unattended && (
            <div
              role="status"
              data-testid="unattended-banner"
              className="flex flex-col gap-2 rounded-lg border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm sm:flex-row sm:items-center sm:justify-between"
            >
              <div className="flex items-start gap-3">
                <ShieldOff className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
                <p>
                  <span className="font-semibold">{tr('shell.banner.unattendedBold')}</span>{' '}
                  <span data-testid="unattended-until">{until ? tr('shell.banner.unattendedUntil', { time: until }) : tr('shell.banner.unattendedForever')}</span>
                </p>
              </div>
              <Button variant="outline" onClick={() => void questionsBack()} disabled={back.busy} className="shrink-0" data-testid="unattended-back">
                {tr('shell.banner.unattendedBack')}
              </Button>
            </div>
          )}
          {backError && <ErrorNotice error={backError} />}
          {status.tamper_notice && (
            <div role="alert" data-testid="tamper-banner" className="flex items-start gap-3 rounded-lg border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm">
              <ShieldAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden />
              <div>
                <p className="font-semibold">{tr('shell.banner.tamperTitle')}</p>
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
                  <span className="font-semibold">{tr('shell.banner.agentWindowBold', { agent: agentName(agent) })}</span> {tr('shell.banner.agentWindowRest')}
                </p>
              </div>
              {status.state === 'unlocked' && (
                <Button variant="outline" onClick={() => void lockNow()} disabled={lock.busy} className="shrink-0">
                  {tr('shell.banner.lockNow')}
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
                <p className="font-semibold">{tr('shell.banner.waiting', { requests: requestsWord(approvals.length) })}</p>
              </div>
              <Link
                to="/"
                className="touch-target inline-flex min-h-8 shrink-0 items-center justify-center rounded-lg bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground outline-none hover:bg-primary/80"
              >
                {tr('shell.banner.answer')}
              </Link>
            </div>
          )}
        </div>
      )}
    </>
  );
}
