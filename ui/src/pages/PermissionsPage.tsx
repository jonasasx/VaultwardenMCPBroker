import { useMemo, useState } from 'react';
import PageContainer from '@/components/PageContainer';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { ErrorNotice } from '@/components/ErrorNotice';
import { ListSkeleton } from '@/components/Skeleton';
import { EmptyState, ErrorState, Notice } from '@/components/StateViews';
import { DANGER_BUTTON } from '@/components/danger';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { formatDateTime, lastUsed } from '@/lib/format';
import { useAction, useAsync } from '@/lib/hooks';
import { agentName, scopeLabel, scopeReach } from '@/lib/texts';
import type { StoredDecision } from '@/lib/types';

export default function PermissionsPage() {
  const t = useT();
  const { data, error, loading, reload } = useAsync(() => api.decisions(), []);
  // the log is needed only for "last used"; the page works without it
  const log = useAsync(() => api.audit({ limit: 1000 }), [], 30_000);
  const { run, busy } = useAction();
  const [revoking, setRevoking] = useState<string | null>(null);
  const [message, setMessage] = useState<{ tone: 'info' | 'error'; text: string } | null>(null);
  const [failure, setFailure] = useState<ApiError | null>(null);
  const [revokeAll, setRevokeAll] = useState(false);

  const used = useMemo(() => {
    const m = new Map<string, string | null>();
    for (const d of data ?? []) m.set(d.id, log.data ? lastUsed(d, log.data) : null);
    return m;
  }, [data, log.data]);

  async function revoke(d: StoredDecision) {
    setRevoking(d.id);
    setMessage(null);
    setFailure(null);
    const res = await run(() => api.revokeDecision(d.id));
    setRevoking(null);
    if (!res) return;
    if (res.ok) setMessage({ tone: 'info', text: t('permissions.revoked', { agent: agentName(d.client), item: d.item }) });
    else setFailure(res.error);
    reload();
  }

  async function revokeEverything() {
    setMessage(null);
    setFailure(null);
    const res = await run(async () => {
      for (const d of data ?? []) await api.revokeDecision(d.id);
    });
    setRevokeAll(false);
    if (!res) return;
    if (res.ok) setMessage({ tone: 'info', text: t('permissions.revokedAll') });
    else setFailure(res.error);
    reload();
  }

  const lastText = (d: StoredDecision) => {
    const at = used.get(d.id);
    return at ? formatDateTime(at) : log.data ? t('permissions.notInLog') : '…';
  };

  return (
    <PageContainer
      title={t('permissions.title')}
      actions={
        data && data.length > 0 ? (
          <Button variant="outline" className={DANGER_BUTTON} onClick={() => setRevokeAll(true)} disabled={busy}>
            {t('permissions.revokeAll')}
          </Button>
        ) : undefined
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-sm text-muted-foreground">
          {t('permissions.intro')}
        </p>
        {message && <Notice tone={message.tone}>{message.text}</Notice>}
        {failure && <ErrorNotice error={failure} />}
        {loading && !data ? (
          <ListSkeleton rows={4} />
        ) : error && !data ? (
          <Card>
            <CardContent>
              <ErrorState message={error.message} onRetry={reload} />
            </CardContent>
          </Card>
        ) : !data || data.length === 0 ? (
          <Card>
            <CardContent>
              <EmptyState title={t('permissions.empty.title')}>
                {t('permissions.empty.hint')}
              </EmptyState>
            </CardContent>
          </Card>
        ) : (
          <>
            <Card className="hidden md:block">
              <CardContent>
                <Table aria-label={t('permissions.table.aria')} className="table-fixed">
                  <TableHeader>
                    <TableRow>
                      <TableHead className="w-32">{t('permissions.table.agent')}</TableHead>
                      <TableHead>{t('permissions.table.item')}</TableHead>
                      <TableHead>{t('permissions.table.scope')}</TableHead>
                      <TableHead className="w-40">{t('permissions.table.given')}</TableHead>
                      <TableHead className="w-40">{t('permissions.table.lastUsed')}</TableHead>
                      <TableHead className="w-28 text-right">
                        <span className="sr-only">{t('permissions.table.actions')}</span>
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody data-testid="decision-rows">
                    {data.map((d) => (
                      <TableRow key={d.id}>
                        <TableCell className="align-middle">{agentName(d.client)}</TableCell>
                        <TableCell className="break-words align-middle">{d.item}</TableCell>
                        <TableCell className="break-all align-middle">
                          {scopeLabel(d.scope)}
                          {scopeReach(d.scope) && (
                            <Badge variant="warning" className="ml-2 h-auto whitespace-normal py-0.5">
                              {scopeReach(d.scope)}
                            </Badge>
                          )}
                        </TableCell>
                        <TableCell className="align-middle text-muted-foreground">{formatDateTime(d.created)}</TableCell>
                        <TableCell className="align-middle text-muted-foreground" data-testid="last-used">
                          {lastText(d)}
                        </TableCell>
                        <TableCell className="text-right align-middle">
                          <Button variant="outline" className={DANGER_BUTTON} size="sm" disabled={busy} onClick={() => void revoke(d)} aria-label={t('permissions.revokeAria', { agent: agentName(d.client), item: d.item })}>
                            {revoking === d.id ? t('permissions.revoking') : t('permissions.revoke')}
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </CardContent>
            </Card>
            <ul className="flex flex-col gap-2 md:hidden" data-testid="decision-cards">
              {data.map((d) => (
                <li key={d.id}>
                  <Card size="sm">
                    <CardContent className="flex flex-col gap-2">
                      <p className="break-words text-sm font-medium">{d.item}</p>
                      <p className="text-sm">{agentName(d.client)}</p>
                      <p className="break-all text-sm text-muted-foreground">
                        {scopeLabel(d.scope)}
                        {scopeReach(d.scope) && (
                          <Badge variant="warning" className="ml-2 h-auto whitespace-normal py-0.5">
                            {scopeReach(d.scope)}
                          </Badge>
                        )}
                      </p>
                      <p className="text-sm text-muted-foreground">{t('permissions.card.given', { date: formatDateTime(d.created) })}</p>
                      <p className="text-sm text-muted-foreground">{t('permissions.card.lastUsed', { date: lastText(d) })}</p>
                      <Button variant="outline" className={DANGER_BUTTON} size="sm" disabled={busy} onClick={() => void revoke(d)} aria-label={t('permissions.revokeAria', { agent: agentName(d.client), item: d.item })}>
                        {revoking === d.id ? t('permissions.revoking') : t('permissions.revoke')}
                      </Button>
                    </CardContent>
                  </Card>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
      <ConfirmDialog
        open={revokeAll}
        title={t('permissions.dialog.title')}
        confirmLabel={t('permissions.revokeAll')}
        danger
        busy={busy}
        onCancel={() => setRevokeAll(false)}
        onConfirm={() => void revokeEverything()}
      >
        {t('permissions.dialog.body', { count: data?.length ?? 0 })}
      </ConfirmDialog>
    </PageContainer>
  );
}
