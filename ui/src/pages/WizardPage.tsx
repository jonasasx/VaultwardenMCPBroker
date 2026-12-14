import { useState } from 'react';
import { RadioGroup } from '@/components/RadioGroup';
import { RiskDialog } from '@/components/RiskDialog';
import { useVerify } from '@/components/VerifyDialog';
import { api, type ApiError } from '@/lib/api';
import type { AllowAllFor } from '@/lib/types';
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

const STEPS: MessageKey[] = ['wizard.step.vault', 'wizard.step.agents', 'wizard.step.requests', 'wizard.step.updates'];

/** The first-run wizard: the vault and the password in one form, then connecting the agents and a check, the handling of requests and of updates. */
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
          {step === 2 && <AgentsStep onDone={() => setStep(3)} />}
          {step === 3 && <RequestsStep onDone={() => setStep(4)} />}
          {step === 4 && <UpdatesStep onDone={() => nav('/', { replace: true })} />}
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
        <Button onClick={onDone} className="sm:min-w-44" data-testid="wizard-next">
          {t('wizard.next')}
        </Button>
      </div>
    </div>
  );
}

/**
 * How requests are handled: ask for every one (the default of the product) or never ask (the unattended mode). "Never ask" is a
 * weakening of the protection, so it goes through the same risk dialog and code as in the settings.
 */
function RequestsStep({ onDone }: { onDone: () => void }) {
  const t = useT();
  const { status, refresh } = useStatus();
  const [choice, setChoice] = useState<'ask' | 'never'>(status?.approval_default === 'allow_all' ? 'never' : 'ask');
  const [howLong, setHowLong] = useState<AllowAllFor>('1h');
  const [risk, setRisk] = useState(false);
  // "Never ask me" is confirmed by the operating system on the screen of the computer
  const verify = useVerify();
  const options = [
    { value: 'ask' as const, label: t('wizard.requests.ask') },
    { value: 'never' as const, label: t('wizard.requests.never') },
  ];
  const durations = (['1h', '24h', '7d', 'forever'] as const).map((v) => ({ value: v, label: t(`settings.unattended.duration.${v}` as const) }));

  async function apply(): Promise<ApiError | null> {
    try {
      await verify.run((proof) => api.saveSettings({ approval_mode: 'allow_all', allow_all_for: howLong, ...(proof ? { verify: proof } : {}) }));
    } catch (e) {
      return e as ApiError;
    }
    await refresh();
    setRisk(false);
    onDone();
    return null;
  }

  return (
    <div className="flex flex-col gap-4" data-testid="wizard-step-3">
      <div>
        <h2 className="text-lg font-semibold">{t('wizard.requests.title')}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t('wizard.requests.text')}</p>
      </div>
      {status?.approval_default === 'allow_all' && <Notice tone="warning">{t('wizard.requests.defaultNotice')}</Notice>}
      <RadioGroup options={options} value={choice} onChange={setChoice} ariaLabel={t('wizard.requests.group')} />
      {choice === 'ask' ? (
        <p className="text-sm text-muted-foreground" data-testid="wizard-ask-hint">
          {t('wizard.requests.askHint')}
        </p>
      ) : (
        <div className="flex flex-col gap-3" data-testid="wizard-never">
          <p className="text-sm text-muted-foreground">{t('wizard.requests.neverHint')}</p>
          <Notice tone="warning">{t('settings.unattended.risk')}</Notice>
          <div className="flex flex-col gap-2">
            <span className="text-sm font-medium">{t('settings.unattended.durationLabel')}</span>
            <RadioGroup options={durations} value={howLong} onChange={setHowLong} ariaLabel={t('settings.unattended.durationLabel')} />
          </div>
        </div>
      )}
      <div>
        <Button onClick={() => (choice === 'ask' ? onDone() : setRisk(true))} className="sm:min-w-44">
          {t('wizard.next')}
        </Button>
      </div>
      <RiskDialog kind={risk ? 'approval_mode' : null} onCancel={() => setRisk(false)} apply={apply} />
      {verify.dialog}
    </div>
  );
}

/**
 * How updates are handled: tell me (the default, installing is one click) or install automatically. Automatic installation is a weakening of
 * the protection (code that the user has not seen runs next to the vault), so it goes through the same risk dialog and the same confirmation as the
 * unattended mode.
 */
function UpdatesStep({ onDone }: { onDone: () => void }) {
  const t = useT();
  const { refresh } = useStatus();
  const [choice, setChoice] = useState<'notify' | 'auto'>('notify');
  const [risk, setRisk] = useState(false);
  const verify = useVerify();
  const options = [
    { value: 'notify' as const, label: t('updates.policy.notify') },
    { value: 'auto' as const, label: t('updates.policy.auto') },
  ];

  async function save(policy: 'notify' | 'auto'): Promise<ApiError | null> {
    try {
      await verify.run((proof) => api.saveSettings({ update_policy: policy, ...(proof ? { verify: proof } : {}) }));
    } catch (e) {
      return e as ApiError;
    }
    await refresh();
    return null;
  }

  async function finish() {
    if (choice === 'auto') {
      setRisk(true);
      return;
    }
    // "notify" is what a fresh installation has already; it is written so that a copy that was set to "auto" before follows the choice
    const err = await save('notify');
    if (!err) onDone();
  }

  return (
    <div className="flex flex-col gap-4" data-testid="wizard-step-4">
      <div>
        <h2 className="text-lg font-semibold">{t('wizard.updates.title')}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t('wizard.updates.text')}</p>
      </div>
      <RadioGroup options={options} value={choice} onChange={setChoice} ariaLabel={t('wizard.updates.group')} />
      <p className="text-sm text-muted-foreground" data-testid="wizard-updates-hint">
        {choice === 'notify' ? t('wizard.updates.notifyHint') : t('wizard.updates.autoHint')}
      </p>
      <div>
        <Button onClick={() => void finish()} className="sm:min-w-44">
          {t('wizard.done')}
        </Button>
      </div>
      <RiskDialog
        kind={risk ? 'update_policy' : null}
        onCancel={() => setRisk(false)}
        apply={async () => {
          const err = await save('auto');
          if (!err) {
            setRisk(false);
            onDone();
          }
          return err;
        }}
      />
      {verify.dialog}
    </div>
  );
}
