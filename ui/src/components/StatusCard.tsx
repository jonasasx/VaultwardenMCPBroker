import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { Loader2, Lock, ShieldAlert, ShieldCheck } from 'lucide-react';
import { fmt, t, useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { formatDate } from '@/lib/format';
import { useAction, useAsync } from '@/lib/hooks';
import { useLockedRefusals } from '@/lib/locked';
import { useStatus } from '@/lib/StatusContext';
import { lockReasonText, retentionLabel } from '@/lib/texts';
import type { Status } from '@/lib/types';
import { ConfirmDialog } from './ConfirmDialog';
import { ChoiceSelect } from './ChoiceSelect';
import { ErrorNotice } from './ErrorNotice';
import { Notice } from './StateViews';
import { UnlockForm } from './UnlockForm';
import { Badge } from './ui/badge';
import { Button } from './ui/button';
import { Card, CardContent } from './ui/card';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from './ui/dialog';

/** The retention period as text: "until 19 December 2026" or "until the broker restarts". */
export function untilText(s: Pick<Status, 'expires_at' | 'memory_only'>): string {
  if (s.memory_only || !s.expires_at) return t('home.status.until.restart');
  return t('home.status.until.date', { date: formatDate(s.expires_at) });
}

/** The message at the end of unlocking: until when the password is remembered (U-15). */
export function unlockedMessage(s: Pick<Status, 'expires_at' | 'memory_only'>): string {
  return t('home.status.unlockedNote', { until: untilText(s) });
}

/** The periods it can be shortened to: shorter than the current one (0 means "until restart"). */
export function shorterChoices(status: Pick<Status, 'retention_days' | 'policy' | 'memory_only'>): number[] {
  if (status.memory_only || status.retention_days === 0) return [];
  const cur = status.retention_days ?? 0;
  return status.policy.choices.filter((d) => (d === 0 ? true : d < cur));
}

/** What exactly is weakened (the "Protection weakened" label). */
export function weakenedParts(p: Status['protection']): string[] {
  if (!p) return [];
  const out: string[] = [];
  if (!p.ask_on_first_use) out.push(t('home.status.weakenedNoAsk'));
  if (!p.bind_host) out.push(t('home.status.weakenedAnyHost'));
  return out;
}

export function StatusCard({ focusUnlock }: { focusUnlock: boolean }) {
  const t = useT();
  const { status, applyStatus, setWarning, warning, unlockNote, setUnlockNote } = useStatus();
  const lockAction = useAction();
  const [lockError, setLockError] = useState<ApiError | null>(null);
  const [termOpen, setTermOpen] = useState(false);
  const card = useRef<HTMLDivElement>(null);
  // the default period from the settings: the status of a locked vault does not carry it
  const defaults = useAsync(() => (status?.state === 'locked' ? api.settings() : Promise.resolve(null)), [status?.state]);
  const refusals = useLockedRefusals(status?.state === 'locked');

  useEffect(() => {
    if (focusUnlock) card.current?.scrollIntoView?.({ block: 'center' });
  }, [focusUnlock]);

  if (!status) return null;

  if (status.state === 'unlocked') {
    const choices = shorterChoices(status);
    const weak = weakenedParts(status.protection);
    return (
      <Card ref={card} data-testid="status-card" data-state="unlocked">
        <CardContent className="flex flex-col gap-3">
          <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div className="flex min-w-0 items-center gap-3">
              <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-success/15 text-success">
                <ShieldCheck className="size-5" aria-hidden />
              </span>
              <div className="min-w-0">
                <h2 className="text-base font-semibold leading-tight">{t('home.status.unlockedTitle', { until: untilText(status) })}</h2>
                <p className="break-words text-sm text-muted-foreground">
                  {status.server} · {status.email} · {status.clients > 0 ? t('home.status.agentsOnline', { count: status.clients }) : t('home.status.noAgents')}
                </p>
              </div>
            </div>
            <div className="flex flex-col gap-2 sm:flex-row sm:shrink-0">
              <Button
                variant="outline"
                disabled={lockAction.busy}
                onClick={async () => {
                  setLockError(null);
                  const res = await lockAction.run(() => api.lock());
                  if (!res) return;
                  if (res.ok) {
                    setWarning(null);
                    setUnlockNote(null);
                    applyStatus(res.value.status);
                  } else setLockError(res.error);
                }}
              >
                {lockAction.busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                <Lock className="size-4" aria-hidden />
                {t('home.status.lockNow')}
              </Button>
              <Button variant="outline" onClick={() => setTermOpen(true)}>
                {t('home.status.shorten')}
              </Button>
            </div>
          </div>
          {unlockNote && <Notice tone="info">{unlockNote}</Notice>}
          {warning && <Notice tone="warning">{warning}</Notice>}
          {lockError && <ErrorNotice error={lockError} />}
          {weak.length > 0 && (
            <div role="status" data-testid="weakened" className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-lg border border-warning/60 bg-warning/15 px-3 py-2 text-sm">
              <Badge variant="warning">
                <ShieldAlert aria-hidden />
                {t('home.status.weakened')}
              </Badge>
              <span>{t('home.status.weakenedSentence', { parts: fmt.list(weak) })}</span>
              <Link to="/settings" className="touch-target inline-flex items-center underline underline-offset-4 outline-none hover:no-underline">
                {t('home.status.weakenedFix')}
              </Link>
            </div>
          )}
        </CardContent>
        <TermDialog open={termOpen} onClose={() => setTermOpen(false)} choices={choices} status={status} />
      </Card>
    );
  }

  const reason = status.lock_reason ?? 'not_unlocked';
  const restoring = status.restore_pending;
  return (
    <Card ref={card} data-testid="status-card" data-state="locked">
      <CardContent className="flex flex-col gap-4">
        <div className="flex items-start gap-4">
          <span className="flex size-12 shrink-0 items-center justify-center rounded-2xl bg-muted text-muted-foreground">
            {restoring ? <Loader2 className="size-6 animate-spin" aria-hidden /> : <Lock className="size-6" aria-hidden />}
          </span>
          <div className="min-w-0">
            <h2 className="text-xl font-semibold leading-tight">{restoring ? t('home.status.restoring') : t('home.status.needPassword')}</h2>
            <p className="mt-1 text-sm font-medium">{t('home.status.lockedLead')}</p>
            <p className="mt-1 text-sm text-muted-foreground" data-testid="lock-reason">
              {restoring ? t('home.status.restoringDetail') : lockReasonText(reason)}
            </p>
            {status.server && (
              <p className="mt-1 break-words text-sm text-muted-foreground">
                {status.server} · {status.email}
              </p>
            )}
          </div>
        </div>
        {refusals.length > 0 && (
          <div role="status" data-testid="agent-stopped" className="rounded-lg border border-warning/60 bg-warning/15 px-3 py-2 text-sm">
            <p className="font-semibold">{t('home.status.agentStopped')}</p>
            <ul className="mt-1 flex flex-col gap-0.5">
              {refusals.slice(0, 3).map((r) => (
                <li key={`${r.agent}-${r.item}`}>
                  {r.item ? t('home.status.agentStoppedItem', { agent: r.agent, item: r.item }) : t('home.status.agentStoppedNoItem', { agent: r.agent })}
                </li>
              ))}
            </ul>
            <p className="mt-1">{t('home.status.agentStoppedHint')}</p>
          </div>
        )}
        {!restoring && (
          <UnlockForm
            server={status.server}
            email={status.email}
            choices={status.policy.choices}
            defaultRetention={defaults.data?.settings.retention_days ?? 7}
            autoFocus={focusUnlock}
            onUnlocked={({ status: s, warning: w }) => {
              setWarning(w);
              setUnlockNote(unlockedMessage(s));
              applyStatus(s);
            }}
          />
        )}
      </CardContent>
    </Card>
  );
}

function TermDialog({ open, onClose, choices, status }: { open: boolean; onClose: () => void; choices: number[]; status: Status }) {
  const t = useT();
  const { applyStatus } = useStatus();
  const { run, busy } = useAction();
  const [value, setValue] = useState('');
  const [error, setError] = useState<ApiError | null>(null);
  const [confirmLock, setConfirmLock] = useState(false);
  const options = choices.map((d) => ({ value: String(d), label: retentionLabel(d) }));

  useEffect(() => {
    if (open) {
      // by default the period closest to the current one, not "until restart" (the sharpest)
      setValue(options[options.length - 1]?.value ?? '');
      setError(null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  async function save() {
    setError(null);
    const res = await run(() => api.setRetention(Number(value)));
    if (!res) return;
    if (res.ok) {
      applyStatus(res.value.status);
      onClose();
    } else setError(res.error);
  }

  async function lockAndRelogin() {
    const res = await run(() => api.lock());
    if (!res) return;
    if (res.ok) {
      applyStatus(res.value.status);
      setConfirmLock(false);
      onClose();
    } else setError(res.error);
  }

  return (
    <>
      <Dialog open={open} onOpenChange={(o: boolean) => !o && !busy && onClose()}>
        <DialogPopup>
          <DialogHeader>
            <DialogTitle>{t('home.term.title')}</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-4">
            <p className="text-sm">
              {t('home.term.current', { until: untilText(status) })}
            </p>
            {choices.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <label htmlFor="shorten" className="text-sm font-medium">
                  {t('home.term.label')}
                </label>
                <ChoiceSelect id="shorten" value={value} options={options} onChange={setValue} className="max-w-72" />
              </div>
            ) : (
              <Notice tone="info">{t('home.term.memoryOnly')}</Notice>
            )}
            {error && <ErrorNotice error={error} compact />}
            <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-between">
              <Button variant="ghost" onClick={() => setConfirmLock(true)} disabled={busy}>
                {t('home.term.lockAndRelogin')}
              </Button>
              <div className="flex flex-col-reverse gap-2 sm:flex-row">
                <Button variant="outline" onClick={onClose} disabled={busy}>
                  {t('home.term.cancel')}
                </Button>
                {choices.length > 0 && (
                  <Button onClick={() => void save()} disabled={busy}>
                    {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                    {t('home.status.shorten')}
                  </Button>
                )}
              </div>
            </div>
          </DialogBody>
        </DialogPopup>
      </Dialog>
      <ConfirmDialog
        open={confirmLock}
        title={t('home.lockConfirm.title')}
        confirmLabel={t('home.lockConfirm.confirm')}
        busy={busy}
        onConfirm={() => void lockAndRelogin()}
        onCancel={() => setConfirmLock(false)}
      >
        {t('home.lockConfirm.text')}
      </ConfirmDialog>
    </>
  );
}
