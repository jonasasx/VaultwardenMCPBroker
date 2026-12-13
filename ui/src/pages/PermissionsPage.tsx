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
import { api, type ApiError } from '@/lib/api';
import { formatDateTime, lastUsed } from '@/lib/format';
import { useAction, useAsync } from '@/lib/hooks';
import { agentName, scopeLabel, scopeReach } from '@/lib/texts';
import type { StoredDecision } from '@/lib/types';

export default function PermissionsPage() {
  const { data, error, loading, reload } = useAsync(() => api.decisions(), []);
  // журнал нужен только для «последнего использования»; без него страница работает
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
    if (res.ok) setMessage({ tone: 'info', text: `Разрешение отозвано: ${agentName(d.client)}, запись «${d.item}». В следующий раз брокер спросит снова.` });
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
    if (res.ok) setMessage({ tone: 'info', text: 'Все разрешения отозваны. В следующий раз брокер спросит про каждую запись снова.' });
    else setFailure(res.error);
    reload();
  }

  const lastText = (d: StoredDecision) => {
    const t = used.get(d.id);
    return t ? formatDateTime(t) : log.data ? 'Не найдено в журнале' : '…';
  };

  return (
    <PageContainer
      title="Разрешения"
      actions={
        data && data.length > 0 ? (
          <Button variant="outline" className={DANGER_BUTTON} onClick={() => setRevokeAll(true)} disabled={busy}>
            Отозвать все
          </Button>
        ) : undefined
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-sm text-muted-foreground">
          Здесь то, что вы разрешили кнопкой «Разрешать всегда». Для сайта разрешение действует для одного агента, одной записи и одного адреса. После отзыва брокер спросит снова.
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
              <EmptyState title="Вы пока ничего не разрешали «всегда»">
                Когда агент попросит доступ к записи и вы выберете «Разрешать всегда», разрешение появится здесь.
              </EmptyState>
            </CardContent>
          </Card>
        ) : (
          <>
            <Card className="hidden md:block">
              <CardContent>
                <Table aria-label="Разрешения «всегда»" className="table-fixed">
                  <TableHeader>
                    <TableRow>
                      <TableHead className="w-32">Агент</TableHead>
                      <TableHead>Запись</TableHead>
                      <TableHead>Адрес или действие</TableHead>
                      <TableHead className="w-40">Когда выдано</TableHead>
                      <TableHead className="w-40">Последнее использование</TableHead>
                      <TableHead className="w-28 text-right">
                        <span className="sr-only">Действия</span>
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
                          <Button variant="outline" className={DANGER_BUTTON} size="sm" disabled={busy} onClick={() => void revoke(d)} aria-label={`Отозвать: ${agentName(d.client)}, ${d.item}`}>
                            {revoking === d.id ? 'Отзываем…' : 'Отозвать'}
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
                      <p className="text-sm text-muted-foreground">Выдано: {formatDateTime(d.created)}</p>
                      <p className="text-sm text-muted-foreground">Последнее использование: {lastText(d)}</p>
                      <Button variant="outline" className={DANGER_BUTTON} size="sm" disabled={busy} onClick={() => void revoke(d)} aria-label={`Отозвать: ${agentName(d.client)}, ${d.item}`}>
                        {revoking === d.id ? 'Отзываем…' : 'Отозвать'}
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
        title="Отозвать все разрешения?"
        confirmLabel="Отозвать все"
        danger
        busy={busy}
        onCancel={() => setRevokeAll(false)}
        onConfirm={() => void revokeEverything()}
      >
        Брокер забудет все ответы «Разрешать всегда» ({data?.length ?? 0}). Агентам придётся снова спрашивать у вас про каждую запись.
      </ConfirmDialog>
    </PageContainer>
  );
}
