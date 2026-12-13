import { useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Check } from 'lucide-react';
import { AgentsPanel } from '@/components/AgentsPanel';
import { Notice } from '@/components/StateViews';
import { unlockedMessage } from '@/components/StatusCard';
import { UnlockForm } from '@/components/UnlockForm';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { useStatus } from '@/lib/StatusContext';
import { cn } from '@/lib/utils';

const STEPS = ['Хранилище и пароль', 'Агенты'];

/** Мастер первого запуска: хранилище и пароль в одной форме, затем подключение агентов и проверка. */
export default function WizardPage() {
  const { status, applyStatus, setWarning, setUnlockNote } = useStatus();
  const nav = useNavigate();
  const [step, setStep] = useState(status?.configured && status.state === 'unlocked' ? 2 : 1);

  return (
    <main className="mx-auto w-full max-w-2xl px-4 py-6 sm:px-6">
      <div className="mb-4">
        <h1 className="text-xl font-semibold">Подключение брокера</h1>
        <p className="mt-1 text-sm text-muted-foreground">
          Брокер даёт агентам пользоваться паролями из вашего хранилища и не показывает им сами значения. Настройка займёт пару минут.
        </p>
      </div>
      <ol className="mb-4 flex gap-2" aria-label="Шаги настройки">
        {STEPS.map((name, i) => {
          const n = i + 1;
          const state = n < step ? 'done' : n === step ? 'current' : 'todo';
          return (
            <li key={name} className="flex min-w-0 flex-1 flex-col gap-1" aria-current={state === 'current' ? 'step' : undefined}>
              <div className={cn('h-1.5 rounded-full', state === 'todo' ? 'bg-muted' : 'bg-primary')} aria-hidden />
              <span className={cn('flex items-center gap-1 text-sm', state === 'current' ? 'font-semibold text-foreground' : 'text-muted-foreground')}>
                {state === 'done' && <Check className="size-3.5" aria-hidden />}
                {n}. {name}
              </span>
            </li>
          );
        })}
      </ol>
      <p className="sr-only" aria-live="polite">
        Шаг {step} из {STEPS.length}: {STEPS[step - 1]}
      </p>

      <Card>
        <CardContent className="flex flex-col gap-4">
          {step === 1 && status && (
            <div className="flex flex-col gap-4" data-testid="wizard-step-1">
              <div>
                <h2 className="text-lg font-semibold">Вход в хранилище паролей</h2>
                <p className="mt-1 text-sm text-muted-foreground">Укажите, где лежат ваши пароли, и введите пароль от хранилища. Перед отправкой пароля брокер проверит адрес.</p>
              </div>
              <UnlockForm
                server={status.server}
                email={status.email}
                choices={status.policy.choices}
                defaultRetention={7}
                submitLabel="Войти в хранилище"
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

/** Подключение агентов и проверка: что сделать после подключения, чтобы убедиться, что всё работает (U-20). */
function AgentsStep({ onDone }: { onDone: () => void }) {
  const { warning, unlockNote } = useStatus();
  return (
    <div className="flex flex-col gap-4" data-testid="wizard-step-2">
      <div>
        <h2 className="text-lg font-semibold">Подключение агентов</h2>
        <p className="mt-1 text-sm text-muted-foreground">Агенты, которые брокер нашёл на этом компьютере. Подключённый агент сможет пользоваться записями из хранилища через брокер.</p>
      </div>
      <Notice tone="info">{unlockNote ?? 'Хранилище разблокировано.'} Значения паролей агентам не показываются, брокер подставляет их сам.</Notice>
      {warning && <Notice tone="warning">{warning}</Notice>}
      <AgentsPanel />
      <section aria-labelledby="check-h" className="flex flex-col gap-2 rounded-lg bg-muted px-4 py-3" data-testid="wizard-check">
        <h3 id="check-h" className="text-base font-semibold">
          Проверьте, что всё работает
        </h3>
        <ol className="list-decimal pl-5 text-sm leading-relaxed">
          <li>Перезапустите агента: закройте его и откройте снова. Пока он не перезапущен, он не знает о брокере.</li>
          <li>Попросите агента сделать что-нибудь с паролем из хранилища, например: «Зайди на сайт и войди с моей записью из хранилища».</li>
          <li>Здесь, на главной странице, появится запрос. Проверьте, что именно хочет сделать агент, и нажмите «Разрешить один раз».</li>
        </ol>
      </section>
      <div>
        <Button onClick={onDone} className="sm:min-w-44">
          Перейти на главную
        </Button>
      </div>
    </div>
  );
}
