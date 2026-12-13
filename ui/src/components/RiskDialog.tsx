import { useCallback, useEffect, useState } from 'react';
import { Loader2 } from 'lucide-react';
import { api, type ApiError } from '@/lib/api';
import { useAction } from '@/lib/hooks';
import { DANGER_BUTTON } from './danger';
import { ErrorNotice } from './ErrorNotice';
import { Field, describedBy } from './Field';
import { Button } from './ui/button';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from './ui/dialog';
import { Input } from './ui/input';

export type RiskKey = 'ask_on_first_use' | 'bind_host';

export const RISK: Record<RiskKey, { title: string; text: string; confirm: string }> = {
  ask_on_first_use: {
    title: 'Отключить вопрос при первом использовании записи?',
    text: 'Сейчас агент не может воспользоваться записью, пока вы не разрешите. Если отключить вопрос, любой агент на этом компьютере сможет использовать любую запись из хранилища без вашего ведома. Отключайте, только если доверяете всем агентам, которые здесь работают.',
    confirm: 'Всё равно отключить',
  },
  bind_host: {
    title: 'Отключить привязку к адресу записи?',
    text: 'Сейчас брокер отдаёт пароль сетевому запросу только на сайт, который указан в записи. Если отключить привязку, агент сможет отправить пароль из записи на любой адрес, в том числе на чужой. Отключайте, только если понимаете, зачем это нужно.',
    confirm: 'Всё равно отключить',
  },
};

/** «482917» -> «482 917»: код читается и вводится проще. */
export function spacedCode(code: string): string {
  return code.length === 6 ? `${code.slice(0, 3)} ${code.slice(3)}` : code;
}

/**
 * Диалог отключения защиты. Брокер выдаёт одноразовый код (POST /api/settings/confirm), окно показывает его, а человек
 * вводит обратно: так отключение нельзя сделать одним случайным нажатием. Код живёт 2 минуты. Если окно открыл агент или
 * сессия старше 10 минут, демон откажет уже на выдаче кода, и диалог скажет, как открыть окно самому.
 */
export function RiskDialog({
  kind,
  onCancel,
  apply,
}: {
  kind: RiskKey | null;
  onCancel: () => void;
  /** Отправляет изменение с кодом; ошибка возвращается значением. */
  apply: (code: string) => Promise<ApiError | null>;
}) {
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

  const info = kind ? RISK[kind] : null;
  return (
    <Dialog open={kind !== null} onOpenChange={(o: boolean) => !o && !busy && onCancel()}>
      <DialogPopup>
        <DialogHeader>
          <DialogTitle>{info?.title ?? ''}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <p className="text-sm leading-relaxed">{info?.text}</p>
          {refused ? (
            <ErrorNotice error={refused} />
          ) : (
            <div className="flex flex-col gap-3 rounded-lg bg-muted px-3 py-3" data-testid="risk-code-block">
              <p className="text-sm">Чтобы подтвердить, что это делаете вы, введите код, который показан ниже. Код действует 2 минуты.</p>
              {fresh && <p className="text-sm font-medium">Прежний код устарел или введён неверно. Показан новый.</p>}
              <p className="text-center font-mono text-3xl font-semibold tracking-[0.2em]" aria-label="Код подтверждения" data-testid="risk-code">
                {code ? spacedCode(code) : '…'}
              </p>
              <Field id="risk-typed" label="Введите код" error={null}>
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
              Оставить включённым
            </Button>
            <Button variant="outline" className={DANGER_BUTTON} onClick={() => void confirm()} disabled={busy || !match || refused !== null}>
              {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
              {info?.confirm ?? ''}
            </Button>
          </div>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}
