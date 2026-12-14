import { useState } from 'react';
import { Check, Copy, Loader2 } from 'lucide-react';
import type { MessageKey } from '@/i18n';
import { useT } from '@/i18n/runtime';
import { api } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import { useStatus } from '@/lib/StatusContext';
import { agentName } from '@/lib/texts';
import type { AgentInfo, ClientState, ClientView } from '@/lib/types';
import { ExpertBlock } from './ExpertBlock';
import { ListSkeleton } from './Skeleton';
import { ErrorState, Notice } from './StateViews';
import { Badge } from './ui/badge';
import { Button } from './ui/button';

// Agent Hub is connected by hand in Agent Hub itself: the window shows the state and the entry, but does not change it.
const HUB_ID = 'agent-hub';

const WANTED = ['claude-code', 'codex', 'qwen-code', 'agent-hub'];

// An agent that is not in the list goes after the known ones.
const rank = (id: string) => (WANTED.includes(id) ? WANTED.indexOf(id) : WANTED.length);

// "Found" alone looks like a success (U-20), so an agent that is not connected says what is missing.
const BADGE: Record<ClientState, { label: MessageKey; variant: 'success' | 'info' | 'warning' | 'outline' }> = {
  connected: { label: 'home.agents.state.connected', variant: 'success' },
  not_connected: { label: 'home.agents.state.notConnected', variant: 'warning' },
  repair: { label: 'home.agents.state.repair', variant: 'warning' },
  not_installed: { label: 'home.agents.state.notInstalled', variant: 'outline' },
  manual: { label: 'home.agents.state.manual', variant: 'warning' },
  unavailable: { label: 'home.agents.state.unavailable', variant: 'outline' },
};

/**
 * The agents on this computer. If the daemon can connect them (`capabilities.clients`), each has its own button;
 * otherwise the list shows who was found: such an agent only needs a restart.
 */
export function AgentsPanel() {
  const { status } = useStatus();
  if (status?.capabilities?.clients) return <ConnectList />;
  return <FoundList agents={status?.agents ?? []} />;
}

function FoundList({ agents }: { agents: AgentInfo[] }) {
  const t = useT();
  const known = new Map(agents.map((a) => [a.id, a]));
  const rows = WANTED.map((id) => known.get(id) ?? { id, name: agentName(id), found: false });
  return (
    <div className="flex flex-col gap-3" data-testid="agents-found">
      <Notice tone="info">{t('home.agents.restartHint')}</Notice>
      <ul className="flex flex-col divide-y divide-border rounded-lg border border-border" data-testid="agent-list">
        {rows.map((a) => (
          <li key={a.id} className="flex items-center justify-between gap-2 px-3 py-3">
            <span className="truncate text-sm font-medium">{agentName(a.id)}</span>
            {a.id === 'agent-hub' && a.found ? (
              <Badge variant="warning">{t('home.agents.state.manual')}</Badge>
            ) : a.found ? (
              <Badge variant="info">{t('home.agents.foundRestart')}</Badge>
            ) : (
              <Badge variant="outline">{t('home.agents.state.notInstalled')}</Badge>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

function ConnectList() {
  const { data, error, loading, reload } = useAsync(() => api.clients(), []);
  const [overrides, setOverrides] = useState<Record<string, ClientView>>({});
  if (loading && !data) return <ListSkeleton rows={4} />;
  if (error && !data) return <ErrorState message={error.message} onRetry={reload} />;
  const rows = (data ?? []).map((c) => overrides[c.id] ?? c);
  const ordered = [...rows].sort((a, b) => rank(a.id) - rank(b.id));
  return (
    <ul className="flex flex-col divide-y divide-border rounded-lg border border-border" data-testid="agent-list">
      {ordered.map((c) => (
        <ClientRow key={c.id} client={c} onChanged={(v) => setOverrides((o) => ({ ...o, [v.id]: v }))} />
      ))}
    </ul>
  );
}

function ClientRow({ client, onChanged }: { client: ClientView; onChanged: (c: ClientView) => void }) {
  const t = useT();
  const { run, busy } = useAction();
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const badge = BADGE[client.state] ?? BADGE.unavailable;

  async function act(kind: 'connect' | 'disconnect') {
    setError(null);
    setMessage(null);
    const res = await run(() => (kind === 'connect' ? api.connectClient(client.id) : api.disconnectClient(client.id)));
    if (!res) return;
    if (res.ok) {
      setMessage(res.value.message);
      onChanged(res.value.client);
    } else setError(res.error.message);
  }

  async function copy() {
    if (!client.manual) return;
    try {
      await navigator.clipboard.writeText(client.manual.text);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      setError(t('home.agents.copyFailed'));
    }
  }

  const canConnect = client.state === 'not_connected' || client.state === 'repair';
  return (
    <li className="flex flex-col gap-2 px-3 py-3" data-testid={`agent-${client.id}`}>
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="truncate text-sm font-medium">{client.name}</span>
          {client.version && <span className="text-sm text-muted-foreground">{client.version}</span>}
          <Badge variant={badge.variant}>{t(badge.label)}</Badge>
        </div>
        <div className="flex gap-2">
          {canConnect && (
            <Button size="sm" onClick={() => void act('connect')} disabled={busy}>
              {busy && <Loader2 className="size-3.5 animate-spin" aria-hidden />}
              {client.state === 'repair' ? t('home.agents.repair') : t('home.agents.connect')}
            </Button>
          )}
          {client.state === 'connected' && client.id !== HUB_ID && (
            <Button size="sm" variant="outline" onClick={() => void act('disconnect')} disabled={busy}>
              {busy && <Loader2 className="size-3.5 animate-spin" aria-hidden />}
              {t('home.agents.disconnect')}
            </Button>
          )}
        </div>
      </div>
      {client.reason && <p className="text-sm text-muted-foreground">{client.reason}</p>}
      {client.id === HUB_ID && client.state === 'connected' && (
        <p className="text-sm text-muted-foreground">{t('home.agents.hubNote')}</p>
      )}
      {client.manual && (
        <div className="flex flex-col gap-2 rounded-lg bg-muted p-3">
          <p className="text-sm font-medium">{client.manual.title}</p>
          <div>
            <Button size="sm" variant="outline" onClick={() => void copy()}>
              {copied ? <Check className="size-3.5" aria-hidden /> : <Copy className="size-3.5" aria-hidden />}
              {copied ? t('home.agents.copied') : t('home.agents.copyConfig')}
            </Button>
          </div>
          <ExpertBlock className="bg-background">
            <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-all rounded-md bg-muted p-2 text-[13px] text-foreground">{client.manual.text}</pre>
          </ExpertBlock>
        </div>
      )}
      {message && (
        <p role="status" className="text-sm font-medium">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="text-sm font-medium text-destructive">
          {error}
        </p>
      )}
    </li>
  );
}
