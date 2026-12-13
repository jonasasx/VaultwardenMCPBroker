import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { Loader2, Lock, ShieldAlert, ShieldCheck } from 'lucide-react';
import { api, type ApiError } from '@/lib/api';
import { formatDate } from '@/lib/format';
import { useAction, useAsync } from '@/lib/hooks';
import { useLockedRefusals } from '@/lib/locked';
import { useStatus } from '@/lib/StatusContext';
import { LOCK_REASON_TEXT, retentionLabel } from '@/lib/texts';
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

/** Срок хранения: «до 19 декабря 2026» или «до перезапуска брокера». */
export function untilText(s: Pick<Status, 'expires_at' | 'memory_only'>): string {
  if (s.memory_only || !s.expires_at) return 'до перезапуска брокера';
  return `до ${formatDate(s.expires_at)}`;
}

/** Сообщение в конце разблокировки: до какого числа пароль запомнен (U-15). */
export function unlockedMessage(s: Pick<Status, 'expires_at' | 'memory_only'>): string {
  return `Готово: хранилище разблокировано ${untilText(s)}. Потом брокер попросит пароль от хранилища снова.`;
}

/** Сроки, на которые можно сократить: короче текущего (0 — «до перезапуска»). */
export function shorterChoices(status: Pick<Status, 'retention_days' | 'policy' | 'memory_only'>): number[] {
  if (status.memory_only || status.retention_days === 0) return [];
  const cur = status.retention_days ?? 0;
  return status.policy.choices.filter((d) => (d === 0 ? true : d < cur));
}

/** Что именно ослаблено, по-русски (метка «Защита ослаблена»). */
export function weakenedParts(p: Status['protection']): string[] {
  if (!p) return [];
  const out: string[] = [];
  if (!p.ask_on_first_use) out.push('брокер не спрашивает вас, когда агент берёт запись впервые');
  if (!p.bind_host) out.push('пароль можно отправить на любой адрес, а не только на адрес записи');
  return out;
}

export function StatusCard({ focusUnlock }: { focusUnlock: boolean }) {
  const { status, applyStatus, setWarning, warning, unlockNote, setUnlockNote } = useStatus();
  const lockAction = useAction();
  const [lockError, setLockError] = useState<ApiError | null>(null);
  const [termOpen, setTermOpen] = useState(false);
  const card = useRef<HTMLDivElement>(null);
  // срок по умолчанию из настроек: у заблокированного хранилища в статусе его нет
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
                <h2 className="text-base font-semibold leading-tight">Хранилище разблокировано {untilText(status)}</h2>
                <p className="break-words text-sm text-muted-foreground">
                  {status.server} · {status.email} · {status.clients > 0 ? `агентов на связи: ${status.clients}` : 'агенты сейчас не подключены'}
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
                Заблокировать сейчас
              </Button>
              <Button variant="outline" onClick={() => setTermOpen(true)}>
                Сократить срок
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
                Защита ослаблена
              </Badge>
              <span>{weak.join('; ')}.</span>
              <Link to="/settings" className="touch-target inline-flex items-center underline underline-offset-4 outline-none hover:no-underline">
                Включить защиту в настройках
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
            <h2 className="text-xl font-semibold leading-tight">{restoring ? 'Восстанавливаем доступ к хранилищу…' : 'Нужен пароль от хранилища'}</h2>
            <p className="mt-1 text-sm font-medium">Хранилище заблокировано: агенты не могут пользоваться записями, их запросы отклоняются.</p>
            <p className="mt-1 text-sm text-muted-foreground" data-testid="lock-reason">
              {restoring ? 'Брокер проверяет сохранённый вход на сервере. Это займёт несколько секунд.' : LOCK_REASON_TEXT[reason]}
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
            <p className="font-semibold">Агент остановился</p>
            <ul className="mt-1 flex flex-col gap-0.5">
              {refusals.slice(0, 3).map((r) => (
                <li key={`${r.agent}-${r.item}`}>
                  {r.agent} не смог получить пароль{r.item ? ` для «${r.item}»` : ''}: хранилище заблокировано.
                </li>
              ))}
            </ul>
            <p className="mt-1">Введите пароль от хранилища, затем попросите агента повторить.</p>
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
  const { applyStatus } = useStatus();
  const { run, busy } = useAction();
  const [value, setValue] = useState('');
  const [error, setError] = useState<ApiError | null>(null);
  const [confirmLock, setConfirmLock] = useState(false);
  const options = choices.map((d) => ({ value: String(d), label: retentionLabel(d) }));

  useEffect(() => {
    if (open) {
      // по умолчанию — ближайший к нынешнему срок, а не «до перезапуска» (самый резкий)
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
            <DialogTitle>Сократить срок хранения пароля</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-4">
            <p className="text-sm">
              Сейчас пароль запомнен {untilText(status)}. Здесь срок можно только сократить. Чтобы продлить его, заблокируйте хранилище и введите пароль заново: там же выбирается новый срок.
            </p>
            {choices.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <label htmlFor="shorten" className="text-sm font-medium">
                  Запомнить пароль не дольше (срок считается от последнего ввода пароля)
                </label>
                <ChoiceSelect id="shorten" value={value} options={options} onChange={setValue} className="max-w-72" />
              </div>
            ) : (
              <Notice tone="info">Пароль запомнен только до перезапуска брокера. Короче срока нет.</Notice>
            )}
            {error && <ErrorNotice error={error} compact />}
            <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-between">
              <Button variant="ghost" onClick={() => setConfirmLock(true)} disabled={busy}>
                Заблокировать и ввести пароль заново
              </Button>
              <div className="flex flex-col-reverse gap-2 sm:flex-row">
                <Button variant="outline" onClick={onClose} disabled={busy}>
                  Отмена
                </Button>
                {choices.length > 0 && (
                  <Button onClick={() => void save()} disabled={busy}>
                    {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                    Сократить срок
                  </Button>
                )}
              </div>
            </div>
          </DialogBody>
        </DialogPopup>
      </Dialog>
      <ConfirmDialog
        open={confirmLock}
        title="Заблокировать хранилище?"
        confirmLabel="Заблокировать"
        busy={busy}
        onConfirm={() => void lockAndRelogin()}
        onCancel={() => setConfirmLock(false)}
      >
        Агенты не смогут пользоваться записями, пока вы снова не введёте пароль от хранилища. Там же можно выбрать новый срок.
      </ConfirmDialog>
    </>
  );
}
