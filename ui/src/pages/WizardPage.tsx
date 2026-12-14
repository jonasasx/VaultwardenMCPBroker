import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Check } from 'lucide-react';
import { AgentsPanel } from '@/components/AgentsPanel';
import { Notice } from '@/components/StateViews';
import { unlockedMessage } from '@/components/StatusCard';
import { UnlockForm } from '@/components/UnlockForm';
import { Button } from '@/components/ui/button';
import type { MessageKey } from '@/i18n';
import { useT } from '@/i18n/runtime';
import { Card, CardContent } from '@/components/ui/card';
import { useStatus } from '@/lib/StatusContext';
import { cn } from '@/lib/utils';

const STEPS: MessageKey[] = ['wizard.step.vault', 'wizard.step.agents'];

/** The first-run wizard: the vault and the password in one form, then connecting the agents and a check. */
export default function WizardPage() {
  const t = useT();
  const { status, applyStatus, setWarning, setUnlockNote } = useStatus();
  const nav = useNavigate();
  const [step, setStep] = useState(status?.configured && status.state === 'unlocked' ? 2 : 1);

  return (
    <main className="mx-auto w-full max-w-2xl px-4 py-6 sm:px-6">
      <div className="mb-4">
        <h1 className="text-xl font-semibold">{t('wizard.title')}</h1>
        <p className="mt-1 text-sm text-muted-foreground">
          {t('wizard.intro')}
        </p>
      </div>
      <ol className="mb-4 flex gap-2" aria-label={t('wizard.stepsLabel')}>
        {STEPS.map((key, i) => {
          const n = i + 1;
          const state = n < step ? 'done' : n === step ? 'current' : 'todo';
          return (
            <li key={key} className="flex min-w-0 flex-1 flex-col gap-1" aria-current={state === 'current' ? 'step' : undefined}>
              <div className={cn('h-1.5 rounded-full', state === 'todo' ? 'bg-muted' : 'bg-primary')} aria-hidden />
              <span className={cn('flex items-center gap-1 text-sm', state === 'current' ? 'font-semibold text-foreground' : 'text-muted-foreground')}>
                {state === 'done' && <Check className="size-3.5" aria-hidden />}
                {n}. {t(key)}
              </span>
            </li>
          );
        })}
      </ol>
      <p className="sr-only" aria-live="polite">
        {t('wizard.stepAnnounce', { step, total: STEPS.length, name: t(STEPS[step - 1] as MessageKey) })}
      </p>

      <Card>
        <CardContent className="flex flex-col gap-4">
          {step === 1 && status && (
            <div className="flex flex-col gap-4" data-testid="wizard-step-1">
              <div>
                <h2 className="text-lg font-semibold">{t('wizard.vault.title')}</h2>
                <p className="mt-1 text-sm text-muted-foreground">{t('wizard.vault.text')}</p>
              </div>
              <UnlockForm
                server={status.server}
                email={status.email}
                choices={status.policy.choices}
                defaultRetention={7}
                submitLabel={t('wizard.vault.submit')}
                autoFocus
                rememberRetention
                connect={{ savedServer: status.server, defaultServer: status.policy.default_server ?? '' }}
                onUnlocked={({ status: s, warning }) => {
                  setWarning(warning);
                  setUnlockNote(unlockedMessage(s));
                  applyStatus(s);
                  setStep(2);
                }}
              />
            </div>
          )}
          {step === 2 && <AgentsStep onDone={() => nav('/', { replace: true })} />}
        </CardContent>
      </Card>
    </main>
  );
}

/** Connecting the agents and a check: what to do after connecting to make sure everything works (U-20). */
function AgentsStep({ onDone }: { onDone: () => void }) {
  const t = useT();
  const { warning, unlockNote } = useStatus();
  return (
    <div className="flex flex-col gap-4" data-testid="wizard-step-2">
      <div>
        <h2 className="text-lg font-semibold">{t('wizard.agents.title')}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t('wizard.agents.text')}</p>
      </div>
      <Notice tone="info">
        {unlockNote ?? t('wizard.agents.unlockedDefault')} {t('wizard.agents.noValues')}
      </Notice>
      {warning && <Notice tone="warning">{warning}</Notice>}
      <AgentsPanel />
      <section aria-labelledby="check-h" className="flex flex-col gap-2 rounded-lg bg-muted px-4 py-3" data-testid="wizard-check">
        <h3 id="check-h" className="text-base font-semibold">
          {t('wizard.check.title')}
        </h3>
        <ol className="list-decimal pl-5 text-sm leading-relaxed">
          <li>{t('wizard.check.restart')}</li>
          <li>{t('wizard.check.ask')}</li>
          <li>{t('wizard.check.approve')}</li>
        </ol>
      </section>
      <div>
        <Button onClick={onDone} className="sm:min-w-44">
          {t('wizard.done')}
        </Button>
      </div>
    </div>
  );
}
