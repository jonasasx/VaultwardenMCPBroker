import { useState } from 'react';
import { Clock, KeyRound } from 'lucide-react';
import { api, type ApiError } from '@/lib/api';
import { useT } from '@/i18n/runtime';
import { agentTrustNote, approvalSentence, approvalWhat, formatCountdown, hostMismatchText } from '@/lib/format';
import { useAction } from '@/lib/hooks';
import { scopeLabel } from '@/lib/texts';
import type { Approval, DecisionChoice } from '@/lib/types';
import { cn } from '@/lib/utils';
import { ErrorNotice } from './ErrorNotice';
import { useVerify } from './VerifyDialog';
import { Notice } from './StateViews';
import { Button } from './ui/button';
import { Card, CardContent } from './ui/card';

/** The last seconds of the wait turn red (U-07). */
export const URGENT_SECONDS = 30;

/**
 * An agent request: who, what exactly it will do, with which item. Two equal answers ("Allow once", "Deny");
 * "Always allow" is a separate quiet button below, shown only where it is safe (`always_allowed`, the agent is
 * confirmed by the daemon, the address matches). The countdown is 5 minutes. Buttons are disabled while answering.
 */
export function ApprovalCard({
  approval,
  secondsLeft,
  onAnswered,
}: {
  approval: Approval;
  secondsLeft: number;
  /** The answer was sent; `message` is a note to show after the card disappears (for example, "request already handled"). */
  onAnswered: (message?: string) => void;
}) {
  const t = useT();
  const { run, busy } = useAction();
  // an answer that lets an agent in is confirmed by the operating system on the screen of the computer
  const verify = useVerify();
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const s = approvalSentence(approval);
  const trust = agentTrustNote(approval);
  const mismatch = approval.host_mismatch === true;
  const what = approvalWhat(approval);
  // under a second left: too late to answer, the daemon is about to refuse on timeout
  const expired = secondsLeft < 1;
  const urgent = !expired && secondsLeft <= URGENT_SECONDS;
  const total = approval.total_seconds ?? (Math.max(1, Math.round((Date.parse(approval.expires_at) - Date.parse(approval.created)) / 1000)) || 300);
  const pct = Math.max(0, Math.min(100, (secondsLeft / total) * 100));
  const alwaysOk = approval.always_allowed !== false && !trust && !mismatch;
  const target = approval.action === 'http_request' ? scopeLabel(approval.scope) : '';

  async function decide(d: DecisionChoice) {
    setError(null);
    const res = await run(() => (d === 'deny' ? api.decide(approval.id, d) : verify.run((proof) => api.decide(approval.id, d, proof))));
    if (!res) return;
    if (res.ok) {
      setNote(d === 'deny' ? t('approvals.card.answeredDeny') : d === 'allow_always' ? t('approvals.card.answeredAlways') : t('approvals.card.answeredOnce'));
      onAnswered();
    } else if (res.error.code === 'not_found') {
      setNote(res.error.message);
      onAnswered(res.error.message);
    } else {
      setError(res.error);
    }
  }

  return (
    <Card data-testid="approval-card" data-approval-id={approval.id} aria-label={t('approvals.card.ariaLabel', { agent: s.agent, item: approval.item })}>
      <CardContent className="flex flex-col gap-3">
        <div className="flex items-start gap-3">
          <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-warning/20 text-warning-strong">
            <KeyRound className="size-4" aria-hidden />
          </span>
          <div className="min-w-0 flex-1">
            <p className="break-words text-base leading-snug" data-testid="approval-heading">
              <strong className="font-semibold">{s.agent}</strong> {s.rest}
            </p>
            <p className="mt-1 text-sm text-muted-foreground">{t('approvals.card.fillNote')}</p>
          </div>
        </div>

        {trust && (
          <Notice tone="warning">
            <span data-testid="trust-note">{trust.text}</span>
          </Notice>
        )}
        {mismatch && (
          <Notice tone="warning">
            <span data-testid="host-note">{hostMismatchText(approval)}</span>
          </Notice>
        )}

        {what.length > 0 && (
          <section aria-label={t('approvals.card.whatTitle')} data-testid="approval-what" className="flex flex-col gap-1.5">
            <h3 className="text-sm font-medium">{t('approvals.card.whatTitle')}</h3>
            {what.map((w) => (
              <div key={w.label} className="flex flex-col gap-0.5">
                <span className="text-sm text-muted-foreground">{w.label}</span>
                <div
                  role="group"
                  aria-label={w.label}
                  tabIndex={0}
                  className={cn('max-h-24 overflow-auto whitespace-pre-wrap break-all rounded-md bg-muted px-2.5 py-1.5 text-[13px] leading-snug', w.mono && 'font-mono')}
                >
                  {w.text}
                </div>
              </div>
            ))}
          </section>
        )}

        <div className={cn('flex items-center gap-2 text-sm', urgent ? 'font-semibold text-destructive' : 'text-muted-foreground')} data-urgent={urgent ? 'true' : undefined}>
          <Clock className="size-4 shrink-0" aria-hidden />
          <span aria-live="off" data-testid="countdown">
            {expired
              ? t('approvals.card.expired')
              : urgent
                ? t('approvals.card.timeLeftUrgent', { time: formatCountdown(secondsLeft) })
                : t('approvals.card.timeLeft', { time: formatCountdown(secondsLeft) })}
          </span>
          <div className="ml-1 hidden h-1.5 min-w-8 flex-1 overflow-hidden rounded-full bg-muted sm:block" aria-hidden>
            <div className={cn('h-full rounded-full transition-[width] duration-1000 ease-linear', urgent ? 'bg-destructive' : 'bg-warning')} style={{ width: `${pct}%` }} />
          </div>
        </div>

        {note ? (
          <p role="status" className="text-sm font-medium">
            {note}
          </p>
        ) : (
          <div className="flex flex-col gap-2">
            <div className="flex flex-col gap-2 sm:flex-row">
              <Button onClick={() => void decide('allow_once')} disabled={busy || expired} className="sm:min-w-44">
                {t('approvals.card.allowOnce')}
              </Button>
              <Button variant="outline" onClick={() => void decide('deny')} disabled={busy || expired} className="sm:min-w-32">
                {t('approvals.card.deny')}
              </Button>
            </div>
            <p className="text-sm text-muted-foreground">{t('approvals.card.askedByYou')}</p>
            {alwaysOk && (
              <div>
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-auto min-h-8 whitespace-normal py-1.5 text-left text-muted-foreground"
                  onClick={() => void decide('allow_always')}
                  disabled={busy || expired}
                  title={t('approvals.card.allowAlwaysTitle')}
                >
                  {target ? t('approvals.card.allowAlwaysFor', { target }) : t('approvals.card.allowAlways')}
                </Button>
                <p className="mt-0.5 text-sm text-muted-foreground">{t('approvals.card.allowAlwaysNote')}</p>
              </div>
            )}
          </div>
        )}
        {error && <ErrorNotice error={error} compact />}
        {verify.dialog}
      </CardContent>
    </Card>
  );
}
