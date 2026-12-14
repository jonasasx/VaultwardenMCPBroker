import { useCallback, useEffect, useState } from 'react';
import { Loader2 } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import type { MessageKey } from '@/i18n';
import { api, type ApiError } from '@/lib/api';
import { useAction } from '@/lib/hooks';
import { DANGER_BUTTON } from './danger';
import { ErrorNotice } from './ErrorNotice';
import { Field, describedBy } from './Field';
import { Button } from './ui/button';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from './ui/dialog';
import { Input } from './ui/input';

export type RiskKey = 'ask_on_first_use' | 'bind_host' | 'approval_mode';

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
} as const satisfies Record<RiskKey, Record<'title' | 'text' | 'confirm' | 'keep', MessageKey>>;

/** "482917" -> "482 917": the code is easier to read and to type. */
export function spacedCode(code: string): string {
  return code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
}

/**
 * The dialog that turns a protection off. The broker issues a one-time code (POST /api/settings/confirm), the window shows it and the person
 * types it back: so the protection cannot be turned off by one accidental click. The code lives 2 minutes. If an agent opened the window or
 * the session is older than 10 minutes, the daemon refuses already at the code, and the dialog says how to open the window yourself.
 */
export function RiskDialog({
  kind,
  onCancel,
  apply,
}: {
  kind: RiskKey | null;
  onCancel: () => void;
  /** Sends the change with the code; an error is returned as the value. */
  apply: (code: string) => Promise<ApiError | null>;
}) {
  const t = useT();
  const [code, setCode] = useState<string | null>(null);
  const [typed, setTyped] = useState('');
  const [refused, setRefused] = useState<ApiError | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [fresh, setFresh] = useState(false);
  const { run, busy } = useAction();

  const fetchCode = useCallback(async (again: boolean) => {
    setRefused(null);
    setCode(null);
    setTyped('');
    try {
      const r = await api.settingsConfirm();
      setCode(r.code);
      setFresh(again);
    } catch (e) {
      setRefused(e as ApiError);
    }
  }, []);

  useEffect(() => {
    if (kind) {
      setError(null);
      setFresh(false);
      void fetchCode(false);
    }
  }, [kind, fetchCode]);

  const digits = typed.replace(/\s+/g, '');
  const match = code !== null && digits === code;

  async function confirm() {
    if (!match || !code) return;
    setError(null);
    const res = await run(() => apply(code));
    if (!res) return;
    if (res.ok && res.value === null) return;
    const err = res.ok ? res.value : res.error;
    if (err && err.code === 'invalid_confirm_code') {
      await fetchCode(true);
      return;
    }
    setError(err);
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
          {refused ? (
            <ErrorNotice error={refused} />
          ) : (
            <div className="flex flex-col gap-3 rounded-lg bg-muted px-3 py-3" data-testid="risk-code-block">
              <p className="text-sm">{t('common.risk.explain')}</p>
              {fresh && <p className="text-sm font-medium">{t('common.risk.stale')}</p>}
              <p className="text-center font-mono text-3xl font-semibold tracking-[0.2em]" aria-label={t('common.risk.codeLabel')} data-testid="risk-code">
                {code ? spacedCode(code) : '…'}
              </p>
              <Field id="risk-typed" label={t('common.risk.enterCode')} error={null}>
                <Input
                  id="risk-typed"
                  inputMode="numeric"
                  autoComplete="off"
                  spellCheck={false}
                  value={typed}
                  onChange={(e) => setTyped(e.target.value)}
                  aria-describedby={describedBy('risk-typed', false, false)}
                  placeholder="000 000"
                  className="max-w-48 text-lg tracking-widest"
                />
              </Field>
            </div>
          )}
          {error && <ErrorNotice error={error} compact />}
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button variant="outline" onClick={onCancel} disabled={busy} autoFocus>
              {info ? t(info.keep) : ''}
            </Button>
            <Button variant="outline" className={DANGER_BUTTON} onClick={() => void confirm()} disabled={busy || !match || refused !== null}>
              {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
              {info ? t(info.confirm) : ''}
            </Button>
          </div>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}
