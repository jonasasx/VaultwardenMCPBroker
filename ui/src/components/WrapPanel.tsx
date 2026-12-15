import { useState } from 'react';
import { useT } from '@/i18n/runtime';
import { api } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import { ExpertBlock } from './ExpertBlock';
import { ListSkeleton } from './Skeleton';
import { EmptyState, ErrorState, Notice } from './StateViews';
import { Switch } from './ui/switch';

/**
 * "Protect password entry in the agent's browser": a switch per agent tool, everything is off by default.
 * The launch commands of the tools (technical names) are in "For advanced users".
 */
export function WrapPanel() {
  const t = useT();
  const { data, error, loading, reload } = useAsync(() => api.wrapList(), []);
  const { run, busy } = useAction();
  const [note, setNote] = useState<{ tone: 'info' | 'error'; text: string } | null>(null);

  if (loading && !data) return <ListSkeleton rows={2} />;
  if (error && !data) return <ErrorState message={error.message} onRetry={reload} />;
  if (!data || data.length === 0) return <EmptyState title={t('home.wrap.emptyTitle')} />;

  async function toggle(id: string, enabled: boolean) {
    setNote(null);
    const res = await run(() => api.wrapSet(id, enabled));
    if (!res) return;
    setNote(res.ok ? { tone: 'info', text: res.value.message } : { tone: 'error', text: res.error.message });
    reload();
  }

  return (
    <div className="flex flex-col gap-3" data-testid="wrap-list">
      {note && <Notice tone={note.tone}>{note.text}</Notice>}
      <ul className="flex flex-col divide-y divide-border rounded-lg border border-border">
        {data.map((s) => (
          <li key={s.id}>
            <label htmlFor={`wrap-${s.id}`} className="flex min-h-11 items-start justify-between gap-4 px-3 py-3">
              <span className="min-w-0">
                <span className="block text-sm font-medium">{s.label}</span>
                <span className="block text-sm text-muted-foreground">{s.agent_name}</span>
                {!s.supported && s.reason && <span className="block text-sm text-muted-foreground">{s.reason}</span>}
              </span>
              <Switch id={`wrap-${s.id}`} checked={s.wrapped} disabled={busy || !s.supported} onCheckedChange={(v: boolean) => void toggle(s.id, v)} />
            </label>
          </li>
        ))}
      </ul>
      <ExpertBlock>
        <p>{t('home.wrap.expertIntro')}</p>
        <ul className="flex flex-col gap-1">
          {data.map((s) => (
            <li key={s.id} className="break-all">
              {s.agent_name}: {s.command}
            </li>
          ))}
        </ul>
      </ExpertBlock>
    </div>
  );
}
