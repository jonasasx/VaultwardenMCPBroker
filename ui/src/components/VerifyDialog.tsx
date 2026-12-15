import { useCallback, useRef, useState, type ReactNode } from 'react';
import { Loader2 } from 'lucide-react';
import { t as translate, useT } from '@/i18n/runtime';
import { ApiError, asApiError } from '@/lib/api';
import type { VerifyChallenge, VerifyProof } from '@/lib/types';
import { Field, describedBy } from './Field';
import { Button } from './ui/button';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from './ui/dialog';
import { Input } from './ui/input';

/** A request that has been waiting this long is waiting for the person: the system asks for a PIN, a finger or a password. */
export const WAIT_NOTICE_MS = 800;

type Phase = { kind: 'idle' } | { kind: 'waiting' } | { kind: 'code'; left: number | null; error: string | null };

export interface Verifier {
  /**
   * Runs a request that may need the verification of the person (docs/user-verification.md). The operating system asks while the request
   * waits (the dialog says so); when the machine can only show a code, the dialog takes it and the request is repeated with the proof.
   * A refusal comes as an `ApiError` with the daemon's text.
   */
  run: <T>(call: (proof?: VerifyProof) => Promise<T>) => Promise<T>;
  /** The dialogs: put them anywhere on the page that uses `run`. */
  dialog: ReactNode;
}

/** The hook behind every action that the daemon wants the person to confirm on the screen of the computer. */
export function useVerify(): Verifier {
  const [phase, setPhase] = useState<Phase>({ kind: 'idle' });
  const answer = useRef<((code: string | null) => void) | null>(null);

  const ask = useCallback(
    (c: VerifyChallenge, error: string | null) =>
      new Promise<string | null>((resolve) => {
        answer.current = resolve;
        setPhase({ kind: 'code', left: c.left ?? null, error });
      }),
    [],
  );

  const run = useCallback(
    async <T,>(call: (proof?: VerifyProof) => Promise<T>): Promise<T> => {
      let proof: VerifyProof | undefined;
      let error: string | null = null;
      for (;;) {
        const timer = setTimeout(() => setPhase((p) => (p.kind === 'idle' ? { kind: 'waiting' } : p)), WAIT_NOTICE_MS);
        try {
          return await call(proof);
        } catch (e) {
          const err = asApiError(e);
          const again = err.verify !== null && (err.code === 'verification_required' || err.code === 'invalid_verification_code');
          if (!again || !err.verify) throw err;
          error = err.code === 'invalid_verification_code' ? err.message : null;
          clearTimeout(timer);
          setPhase({ kind: 'idle' });
          const code = await ask(err.verify, error);
          if (code === null) throw new ApiError(0, 'verification_cancelled', translate('common.verify.cancelled'));
          proof = { id: err.verify.id, code };
        } finally {
          clearTimeout(timer);
          setPhase((p) => (p.kind === 'waiting' ? { kind: 'idle' } : p));
        }
      }
    },
    [ask],
  );

  function finish(code: string | null) {
    setPhase({ kind: 'idle' });
    const f = answer.current;
    answer.current = null;
    f?.(code);
  }

  const dialog = (
    <>
      <WaitingDialog open={phase.kind === 'waiting'} />
      <CodeDialog open={phase.kind === 'code'} left={phase.kind === 'code' ? phase.left : null} error={phase.kind === 'code' ? phase.error : null} onSubmit={(c) => finish(c)} onCancel={() => finish(null)} />
    </>
  );
  return { run, dialog };
}

/** "Confirm on this computer": shown while the operating system asks the person. It closes by itself when the answer comes. */
function WaitingDialog({ open }: { open: boolean }) {
  const t = useT();
  return (
    <Dialog open={open} onOpenChange={() => {}}>
      <DialogPopup>
        <DialogHeader>
          <DialogTitle>{t('common.verify.waitingTitle')}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex items-start gap-3" data-testid="verify-waiting">
          <Loader2 className="mt-0.5 size-5 shrink-0 animate-spin text-muted-foreground" aria-hidden />
          <p className="text-sm leading-relaxed" role="status">
            {t('common.verify.waitingText')}
          </p>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}

/** The code that a dialog on the screen of the computer shows. The code is never in the answer of the daemon, so it cannot be filled in for the person. */
function CodeDialog({ open, left, error, onSubmit, onCancel }: { open: boolean; left: number | null; error: string | null; onSubmit: (code: string) => void; onCancel: () => void }) {
  const t = useT();
  const [typed, setTyped] = useState('');
  const digits = typed.replace(/\s+/g, '');
  return (
    <Dialog
      open={open}
      onOpenChange={(o: boolean) => {
        if (!o) {
          setTyped('');
          onCancel();
        }
      }}
    >
      <DialogPopup>
        <DialogHeader>
          <DialogTitle>{t('common.verify.codeTitle')}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4" data-testid="verify-code-dialog">
          <p className="text-sm leading-relaxed">{t('common.verify.codeText')}</p>
          <Field id="verify-code" label={t('common.verify.codeLabel')} error={error} hint={left !== null && error === null ? t('common.verify.triesLeft', { count: left }) : undefined}>
            <Input
              id="verify-code"
              inputMode="numeric"
              autoComplete="off"
              spellCheck={false}
              autoFocus
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              aria-invalid={error ? true : undefined}
              aria-describedby={describedBy('verify-code', left !== null && error === null, Boolean(error))}
              placeholder="000000"
              className="max-w-48 text-lg tracking-widest"
              onKeyDown={(e) => {
                if (e.key === 'Enter' && digits) {
                  setTyped('');
                  onSubmit(digits);
                }
              }}
            />
          </Field>
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button
              variant="outline"
              onClick={() => {
                setTyped('');
                onCancel();
              }}
            >
              {t('common.cancel')}
            </Button>
            <Button
              disabled={!digits}
              onClick={() => {
                setTyped('');
                onSubmit(digits);
              }}
            >
              {t('common.verify.submit')}
            </Button>
          </div>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}
