import { useEffect, useRef, useState } from 'react';
import { Link, Navigate } from 'react-router-dom';
import { ApprovalCard } from '@/components/ApprovalCard';
import { ListSkeleton } from '@/components/Skeleton';
import { EmptyState, ErrorState, Notice } from '@/components/StateViews';
import { StatusCard } from '@/components/StatusCard';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent } from '@/components/ui/card';
import { useT } from '@/i18n/runtime';
import { api } from '@/lib/api';
import { describeEvent } from '@/lib/format';
import { useAsync, useNow } from '@/lib/hooks';
import type { InitialView } from '@/lib/session';
import { useStatus } from '@/lib/StatusContext';

/**
 * Home (U-10): first what waits for an answer, then the status in one line and the recent actions. While the vault
 * is locked, the card with the password field goes first: without it there is nothing to answer agents with.
 */
export default function HomePage({ view }: { view: InitialView }) {
  const t = useT();
  const { status, approvals, approvalsAt, refresh } = useStatus();
  const now = useNow(approvals.length > 0);
  const pendingRef = useRef<HTMLElement>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    if (!notice) return;
    const id = setTimeout(() => setNotice(null), 8000);
    return () => clearTimeout(id);
  }, [notice]);

  useEffect(() => {
    if (view === 'approvals') pendingRef.current?.scrollIntoView?.({ block: 'start' });
  }, [view]);

  if (status && !status.configured && status.state === 'locked') return <Navigate to="/setup" replace />;
  const locked = status?.state === 'locked';

  /** After an answer the focus is kept: the next request or the list heading. */
  async function answered(message?: string) {
    if (message) setNotice(message);
    await refresh();
    requestAnimationFrame(() => {
      const next = pendingRef.current?.querySelector<HTMLElement>('[data-testid="approval-card"] button:not([disabled])');
      (next ?? headingRef.current)?.focus();
    });
  }

  const pending = (
    <section key="pending" ref={pendingRef} aria-labelledby="pending-h" className="flex min-w-0 flex-col gap-3">
      <div className="flex items-center gap-2">
        <h2 id="pending-h" ref={headingRef} tabIndex={-1} className="text-lg font-semibold outline-none">
          {t('home.pending.title')}
        </h2>
        {approvals.length > 0 && <Badge variant="warning">{approvals.length}</Badge>}
      </div>
      {notice && <Notice tone="info">{notice}</Notice>}
      {approvals.length === 0 ? (
        <Card>
          <CardContent>
            <EmptyState title={t('home.pending.emptyTitle')}>{t('home.pending.emptyText')}</EmptyState>
          </CardContent>
        </Card>
      ) : (
        approvals.map((a) => (
          <ApprovalCard key={a.id} approval={a} secondsLeft={a.seconds_left - (now - approvalsAt) / 1000} onAnswered={(m) => void answered(m)} />
        ))
      )}
    </section>
  );
  const statusCard = <StatusCard key="status" focusUnlock={view === 'unlock'} />;

  return (
    <main className="mx-auto w-full max-w-6xl px-4 py-6 sm:px-6">
      <h1 className="sr-only">{t('home.title')}</h1>
      <div className="flex flex-col gap-6">
        {locked ? (
          <>
            {statusCard}
            {approvals.length > 0 && pending}
          </>
        ) : (
          <>
            {pending}
            {statusCard}
          </>
        )}
        <RecentActions />
      </div>
    </main>
  );
}

function RecentActions() {
  const t = useT();
  const { data, error, loading, reload } = useAsync(() => api.audit({ limit: 8 }), [], 5000);
  return (
    <section aria-labelledby="recent-h" className="flex min-w-0 flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <h2 id="recent-h" className="text-lg font-semibold">
          {t('home.recent.title')}
        </h2>
        <Link to="/log" className="touch-target inline-flex items-center text-sm text-foreground underline underline-offset-4 outline-none hover:no-underline">
          {t('home.recent.viewAll')}
        </Link>
      </div>
      <Card>
        <CardContent>
          {loading && !data ? (
            <ListSkeleton rows={4} />
          ) : error && !data ? (
            <ErrorState message={error.message} onRetry={reload} />
          ) : !data || data.length === 0 ? (
            <EmptyState title={t('home.recent.emptyTitle')}>{t('home.recent.emptyText')}</EmptyState>
          ) : (
            <ul className="flex flex-col divide-y divide-border" data-testid="recent-list">
              {data.map((e, i) => {
                const v = describeEvent(e);
                return (
                  <li key={`${e.t}-${i}`} className="flex flex-col gap-0.5 py-2 first:pt-0 last:pb-0">
                    <div className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between sm:gap-2">
                      <span className="min-w-0 text-sm font-medium sm:truncate" title={`${v.agent}: ${v.action}`}>
                        {v.agent}: {v.action}
                      </span>
                      <Badge variant={v.tone} className="h-auto whitespace-normal py-0.5 text-left">
                        {v.result}
                      </Badge>
                    </div>
                    <span className="break-words text-sm text-muted-foreground sm:truncate" title={`${v.record} · ${v.address}`}>
                      {v.record !== '—' ? v.record : ''}
                      {v.record !== '—' && v.address !== '—' ? ' · ' : ''}
                      {v.address !== '—' ? v.address : ''}
                    </span>
                    <time dateTime={e.t} title={v.fullTime} className="text-sm text-muted-foreground">
                      {v.time}
                    </time>
                  </li>
                );
              })}
            </ul>
          )}
        </CardContent>
      </Card>
    </section>
  );
}
