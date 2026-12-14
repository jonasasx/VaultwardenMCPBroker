import { useEffect, useRef, useState } from 'react';
import { Download, Loader2, RefreshCw } from 'lucide-react';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { ErrorNotice } from '@/components/ErrorNotice';
import { RadioGroup } from '@/components/RadioGroup';
import { ErrorState, Notice } from '@/components/StateViews';
import { Button } from '@/components/ui/button';
import { useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import type { UpdateInfo, UpdatePolicy } from '@/lib/types';
import { canApply, policyHelp, policyOptions, resultLine, statusLine } from '@/lib/updates';

/**
 * The "Updates" section in the settings: version, check, update method, result of the last update.
 * While an update runs, the broker restarts: a lost connection is not an error then, the section keeps polling the daemon.
 */
export function UpdatesPanel({ policy, onPolicy, policyBusy }: { policy: UpdatePolicy; onPolicy: (p: UpdatePolicy) => void; policyBusy: boolean }) {
  const t = useT();
  const [applying, setApplying] = useState(false);
  const startedAt = useRef(0);
  const { data, error, reload } = useAsync(() => api.update(), [], applying ? 2000 : undefined);
  // the answer to a check or to "Update now": shown until the background polling brings a fresher one
  const [fresh, setFresh] = useState<UpdateInfo | null>(null);
  const [failure, setFailure] = useState<ApiError | null>(null);
  const [consent, setConsent] = useState(false);
  const check = useAction();
  const apply = useAction();

  // the update is over when a result written after the button press appears
  useEffect(() => {
    if (applying && data && data.state !== 'applying' && data.last_apply && Date.parse(data.last_apply.at) >= startedAt.current - 2000) {
      setApplying(false);
      setFresh(null);
    }
  }, [applying, data]);
  const cur = applying ? (data ?? fresh) : (fresh ?? data);
  if (!cur) {
    return error ? <ErrorState message={error.message} onRetry={reload} /> : null;
  }

  async function checkNow() {
    setFailure(null);
    const res = await check.run(() => api.checkUpdate());
    if (!res) return;
    if (res.ok) setFresh(res.value);
    else setFailure(res.error);
  }

  async function applyNow(allowLock: boolean) {
    setFailure(null);
    const res = await apply.run(() => api.applyUpdate(allowLock));
    if (!res) return;
    if (res.ok) {
      setFresh(null);
      startedAt.current = Date.now();
      setApplying(true);
    } else if (res.error.code === 'consent_required') setConsent(true);
    else setFailure(res.error);
  }

  const working = applying || cur.state === 'applying';
  const busy = check.busy || apply.busy || working;
  const shown: UpdateInfo = working && cur.state !== 'applying' ? { ...cur, state: 'applying' } : cur;

  return (
    <div className="flex flex-col gap-4" data-testid="updates">
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-2 text-sm">
        <dt className="text-muted-foreground">{t('updates.currentVersion')}</dt>
        <dd data-testid="update-current">{shown.current}</dd>
      </dl>
      <p className="text-sm" role="status" data-testid="update-status">
        {statusLine(shown)}
      </p>
      {shown.state === 'error' && shown.error && <Notice tone="error">{shown.error}</Notice>}
      {shown.state === 'available' && shown.notes && (
        <p className="whitespace-pre-line rounded-lg border bg-muted/40 px-3 py-2 text-sm" data-testid="update-notes">
          {shown.notes}
        </p>
      )}
      {shown.blocked && shown.blocked_text && shown.state === 'available' && <Notice tone="warning">{shown.blocked_text}</Notice>}
      {failure && <ErrorNotice error={failure} />}
      {shown.last_apply && !working && (
        <Notice tone={shown.last_apply.outcome === 'applied' ? 'info' : 'warning'}>
          <span data-testid="update-last">{resultLine(shown.last_apply)}</span>
        </Notice>
      )}
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" onClick={() => void checkNow()} disabled={busy}>
          {check.busy ? <Loader2 className="size-4 animate-spin" aria-hidden /> : <RefreshCw className="size-4" aria-hidden />}
          {t('updates.checkNow')}
        </Button>
        {(shown.state === 'available' || working) && (
          <Button onClick={() => (shown.blocked === 'consent_required' ? setConsent(true) : void applyNow(false))} disabled={busy || !canApply({ ...shown, state: working ? 'applying' : shown.state }) || working}>
            {apply.busy || working ? <Loader2 className="size-4 animate-spin" aria-hidden /> : <Download className="size-4" aria-hidden />}
            {t('updates.updateNow')}
          </Button>
        )}
      </div>
      {shown.blocked === 'approvals_pending' && shown.state === 'available' && <p className="text-sm text-muted-foreground">{t('updates.waitApprovals')}</p>}
      <div className="flex flex-col gap-2">
        <RadioGroup options={policyOptions()} value={policy} onChange={onPolicy} ariaLabel={t('updates.policy.label')} disabled={policyBusy} />
        <p className="text-sm text-muted-foreground" data-testid="update-policy-help">
          {policyHelp(policy)}
        </p>
      </div>
      <ConfirmDialog
        open={consent}
        title={t('updates.consent.title')}
        confirmLabel={t('updates.consent.confirm')}
        danger
        busy={apply.busy}
        onCancel={() => setConsent(false)}
        onConfirm={async () => {
          setConsent(false);
          await applyNow(true);
        }}
      >
        {t('updates.consent.text')}
      </ConfirmDialog>
    </div>
  );
}
