import { useEffect, useState } from 'react';
import { Loader2 } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import type { MessageKey } from '@/i18n';
import type { ApiError } from '@/lib/api';
import { useAction } from '@/lib/hooks';
import { useMaybeStatus } from '@/lib/StatusContext';
import { DANGER_BUTTON } from './danger';
import { ErrorNotice } from './ErrorNotice';
import { Notice } from './StateViews';
import { Button } from './ui/button';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from './ui/dialog';

export type RiskKey = 'ask_on_first_use' | 'bind_host' | 'approval_mode' | 'update_policy' | 'user_verification';

/** The dictionary keys of the texts of each risky switch. */
export const RISK_KEYS = {
  ask_on_first_use: {
    title: 'common.risk.askOnFirstUse.title',
    text: 'common.risk.askOnFirstUse.text',
    confirm: 'common.risk.askOnFirstUse.confirm',
    keep: 'common.risk.keep',
  },
  bind_host: {
    title: 'common.risk.bindHost.title',
    text: 'common.risk.bindHost.text',
    confirm: 'common.risk.bindHost.confirm',
    keep: 'common.risk.keep',
  },
  approval_mode: {
    title: 'common.risk.unattended.title',
    text: 'common.risk.unattended.text',
    confirm: 'common.risk.unattended.confirm',
    keep: 'common.risk.unattended.keep',
  },
  update_policy: {
    title: 'common.risk.updateAuto.title',
    text: 'common.risk.updateAuto.text',
    confirm: 'common.risk.updateAuto.confirm',
    keep: 'common.risk.updateAuto.keep',
  },
  user_verification: {
    title: 'common.risk.userVerification.title',
    text: 'common.risk.userVerification.text',
    confirm: 'common.risk.userVerification.confirm',
    keep: 'common.risk.keep',
  },
} as const satisfies Record<RiskKey, Record<'title' | 'text' | 'confirm' | 'keep', MessageKey>>;

/**
 * The dialog that turns a protection off: what it costs, then the confirmation of the person. The confirmation is not made here: `apply` sends the
 * change, and the daemon has the operating system ask the person on the screen of the computer (Windows Hello, the password, or a dialog
 * with a code that is typed into the window that `apply` opens). A page cannot answer for him, and an agent that holds a window session cannot
 * either (docs/user-verification.md).
 */
export function RiskDialog({
  kind,
  onCancel,
  apply,
}: {
  kind: RiskKey | null;
  onCancel: () => void;
  /** Sends the change; an error is returned as the value, `null` is done. */
  apply: () => Promise<ApiError | null>;
}) {
  const t = useT();
  const status = useMaybeStatus()?.status;
  const [error, setError] = useState<ApiError | null>(null);
  const { run, busy } = useAction();
  // the daemon reports `off` unless the strict mode is on, so the notes about the question of the system show in the strict mode only
  const mode = status?.verification?.mode;

  useEffect(() => {
    if (kind) setError(null);
  }, [kind]);

  async function confirm() {
    setError(null);
    const res = await run(() => apply());
    if (!res) return;
    if (res.ok && res.value === null) return;
    setError(res.ok ? res.value : res.error);
  }

  const info = kind ? RISK_KEYS[kind] : null;
  return (
    <Dialog open={kind !== null} onOpenChange={(o: boolean) => !o && !busy && onCancel()}>
      <DialogPopup>
        <DialogHeader>
          <DialogTitle>{info ? t(info.title) : ''}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <p className="text-sm leading-relaxed">{info ? t(info.text) : ''}</p>
          {mode === 'system' && <p className="text-sm text-muted-foreground" data-testid="risk-verify-note">{t('common.risk.verifySystem')}</p>}
          {mode === 'challenge' && <p className="text-sm text-muted-foreground" data-testid="risk-verify-note">{t('common.risk.verifyChallenge')}</p>}
          {mode === 'unavailable' && <Notice tone="warning">{t('common.risk.verifyUnavailable')}</Notice>}
          {error && <ErrorNotice error={error} compact />}
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button variant="outline" onClick={onCancel} disabled={busy} autoFocus>
              {info ? t(info.keep) : ''}
            </Button>
            <Button variant="outline" className={DANGER_BUTTON} onClick={() => void confirm()} disabled={busy}>
              {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
              {info ? t(info.confirm) : ''}
            </Button>
          </div>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}
