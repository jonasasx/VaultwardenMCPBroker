import { useEffect, useMemo, useReducer, useRef, useState, type FormEvent } from 'react';
import { Loader2 } from 'lucide-react';
import { api } from '@/lib/api';
import { useAction, useNow } from '@/lib/hooks';
import { normalizeServer, validateEmail, validateServer } from '@/lib/settingsForm';
import { PASSWORD_HINT, RETENTION_HELP, RETENTION_LABEL, RETENTION_RISK, retentionLabel } from '@/lib/texts';
import {
  backToPassword,
  initialFlow,
  markEmailSent,
  MAX_TWOFACTOR_ATTEMPTS,
  normalizeCode,
  onEmailError,
  onUnlockError,
  onUnlockResponse,
  selectProvider,
  validateCode,
  validatePassword,
  type FlowState,
} from '@/lib/unlockFlow';
import type { Status, TwoFactorProvider } from '@/lib/types';
import { ChoiceSelect } from './ChoiceSelect';
import { ConfirmDialog } from './ConfirmDialog';
import { ErrorNotice } from './ErrorNotice';
import { describedBy, Field } from './Field';
import { Hint } from './Hint';
import { PasswordField, type PasswordFieldHandle } from './PasswordField';
import { RadioGroup } from './RadioGroup';
import { Notice } from './StateViews';
import { Button } from './ui/button';
import { Input } from './ui/input';

type Action = { type: 'set'; next: FlowState };
const reduce = (_: FlowState, a: Action): FlowState => a.next;

/** Срок по умолчанию должен входить в список допустимых; иначе берём ближайший меньший. */
export function pickRetention(choices: number[], preferred: number): number {
  if (choices.includes(preferred)) return preferred;
  const lower = choices.filter((c) => c <= preferred);
  return lower.length > 0 ? Math.max(...lower) : (choices[0] ?? 0);
}

/** Режим подключения (мастер): к паролю добавляются адрес хранилища и почта, адрес проверяется до отправки пароля. */
export interface ConnectMode {
  /** Адрес, сохранённый в настройках (пусто на первом запуске). */
  savedServer: string;
  /** Адрес, который предлагает администратор (`policy.default_server`). */
  defaultServer: string;
}

type ServerNote = { tone: 'success' | 'warning' | 'error'; text: string } | null;

/**
 * Разблокировка хранилища: пароль и срок, при необходимости второй шаг с кодом подтверждения.
 * Пароль не хранится в состоянии: читается из поля при отправке и стирается после ответа.
 * В режиме `connect` (первый запуск) форма включает адрес и почту: до отправки пароля брокер проверяет, что по адресу
 * отвечает хранилище паролей (POST /api/server/check, пароль на проверку не уходит).
 */
export function UnlockForm({
  server,
  email,
  choices,
  defaultRetention,
  submitLabel = 'Разблокировать',
  autoFocus,
  rememberRetention,
  connect,
  onUnlocked,
}: {
  server: string;
  email: string;
  choices: number[];
  defaultRetention: number;
  submitLabel?: string;
  autoFocus?: boolean;
  /** Выбранный срок становится сроком по умолчанию (первый запуск). */
  rememberRetention?: boolean;
  connect?: ConnectMode;
  onUnlocked: (r: { status: Status; warning: string | null }) => void;
}) {
  const [flow, dispatch] = useReducer(reduce, undefined, initialFlow);
  const [retention, setRetention] = useState(String(pickRetention(choices, defaultRetention)));
  const [code, setCode] = useState('');
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [blockedUntil, setBlockedUntil] = useState(0);
  // режим подключения
  const [srv, setSrv] = useState(server || connect?.defaultServer || '');
  const [mail, setMail] = useState(email);
  const [srvError, setSrvError] = useState<string | null>(null);
  const [mailError, setMailError] = useState<string | null>(null);
  const [srvNote, setSrvNote] = useState<ServerNote>(null);
  const [allowUnknown, setAllowUnknown] = useState(false);
  const [confirmServer, setConfirmServer] = useState<{ url: string; resolve: (ok: boolean) => void } | null>(null);
  const [checking, setChecking] = useState(false);
  const pw = useRef<PasswordFieldHandle>(null);
  const codeInput = useRef<HTMLInputElement>(null);
  const srvInput = useRef<HTMLInputElement>(null);
  const { run, busy } = useAction();
  const now = useNow(blockedUntil > 0);
  const blocked = blockedUntil > now;

  const options = useMemo(() => choices.map((d) => ({ value: String(d), label: retentionLabel(d, true) })), [choices]);

  // список допустимых сроков (политика) или срок по умолчанию из настроек пришли позже: значение подгоняется,
  // пока человек сам ничего не выбрал
  const touched = useRef(false);
  useEffect(() => {
    setRetention((cur) => (!touched.current || !choices.includes(Number(cur)) ? String(pickRetention(choices, defaultRetention)) : cur));
  }, [choices, defaultRetention]);
  // адрес по умолчанию от администратора приходит вместе со статусом
  const prefilled = useRef(false);
  useEffect(() => {
    if (connect && !prefilled.current && !srv && connect.defaultServer) {
      prefilled.current = true;
      setSrv(connect.defaultServer);
    }
  }, [connect, srv]);

  const finish = (r: { status: Status; warning: string | null }) => {
    if (rememberRetention) void api.saveSettings({ retention_days: Number(retention) }).catch(() => undefined);
    onUnlocked(r);
  };

  const failedBack = flow.phase === 'password' && flow.error !== null;
  useEffect(() => {
    if (flow.phase === 'twofactor') codeInput.current?.focus();
    if (failedBack) pw.current?.focus();
  }, [flow.phase, failedBack]);

  function askConfirmServer(url: string): Promise<boolean> {
    return new Promise((resolve) => setConfirmServer({ url, resolve }));
  }

  /** Проверка адреса до пароля. `true` — можно отправлять пароль. */
  async function checkServer(url: string): Promise<boolean> {
    setChecking(true);
    try {
      const r = await api.checkServer(url);
      if (!r.reachable) {
        setSrvNote({ tone: 'error', text: r.message });
        srvInput.current?.focus();
        return false;
      }
      if (r.kind === 'unknown' && !allowUnknown) {
        setSrvNote({ tone: 'warning', text: r.message });
        srvInput.current?.focus();
        return false;
      }
      setSrvNote({ tone: 'success', text: r.message });
      return true;
    } catch (e) {
      const err = e as { field?: string | null; message?: string };
      if (err.field === 'server') setSrvError(err.message ?? 'Адрес записан неверно');
      else setSrvNote({ tone: 'error', text: err.message ?? 'Не удалось проверить адрес' });
      srvInput.current?.focus();
      return false;
    } finally {
      setChecking(false);
    }
  }

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy || blocked || checking) return;
    setFieldError(null);
    if (flow.phase === 'password') {
      const password = pw.current?.read() ?? '';
      let url = server;
      let mailValue = email;
      let confirmChange = false;
      if (connect) {
        url = normalizeServer(srv);
        mailValue = mail.trim();
        const se = validateServer(url);
        const me = validateEmail(mailValue);
        setSrvError(se);
        setMailError(me);
        setSrvNote(null);
        if (se || me) {
          (se ? srvInput.current : document.getElementById('connect-email'))?.focus();
          return;
        }
      }
      const invalid = validatePassword(password);
      if (invalid) {
        setFieldError(invalid);
        pw.current?.focus();
        return;
      }
      if (connect) {
        if (!(await checkServer(url))) return;
        if (connect.savedServer && url.toLowerCase() !== connect.savedServer.replace(/\/+$/, '').toLowerCase()) {
          if (!(await askConfirmServer(url))) return;
          confirmChange = true;
        }
      }
      const res = await run(() =>
        api.unlock({
          server: url || undefined,
          email: mailValue || undefined,
          password,
          retention_days: Number(retention),
          ...(confirmChange ? { confirm_server_change: true } : {}),
        }),
      );
      pw.current?.clear();
      if (!res) return;
      if (res.ok) {
        dispatch({ type: 'set', next: onUnlockResponse(flow, res.value) });
        if (res.value.result === 'unlocked') finish({ status: res.value.status, warning: res.value.warning });
      } else {
        dispatch({ type: 'set', next: onUnlockError(flow, res.error) });
        if (res.error.retryAfter) setBlockedUntil(Date.now() + res.error.retryAfter * 1000);
      }
    } else if (flow.phase === 'twofactor') {
      const invalid = validateCode(code);
      if (invalid) {
        setFieldError(invalid);
        codeInput.current?.focus();
        return;
      }
      const res = await run(() => api.unlock({ twofactor: { provider: flow.provider, code: normalizeCode(code) } }));
      setCode('');
      if (!res) return;
      if (res.ok) {
        dispatch({ type: 'set', next: onUnlockResponse(flow, res.value) });
        if (res.value.result === 'unlocked') finish({ status: res.value.status, warning: res.value.warning });
      } else {
        dispatch({ type: 'set', next: onUnlockError(flow, res.error) });
      }
    }
  }

  async function sendEmail() {
    const res = await run(() => api.sendEmailCode());
    if (!res) return;
    if (res.ok) dispatch({ type: 'set', next: markEmailSent(flow) });
    else dispatch({ type: 'set', next: onEmailError(flow, res.error) });
  }

  function pickProvider(p: TwoFactorProvider) {
    dispatch({ type: 'set', next: selectProvider(flow, p) });
    setCode('');
    setFieldError(null);
  }

  const error = flow.phase !== 'done' ? flow.error : null;
  const wait = blocked ? Math.max(1, Math.ceil((blockedUntil - now) / 1000)) : 0;

  if (flow.phase === 'twofactor') {
    return (
      <form onSubmit={submit} autoComplete="off" noValidate className="flex flex-col gap-4" data-testid="twofactor-form">
        <div>
          <h3 className="text-base font-semibold">Код подтверждения</h3>
          <p className="mt-1 text-sm text-muted-foreground">
            Хранилище просит второй раз подтвердить, что это вы. Это защита вашей учётной записи, а не брокера. Пароль вводить заново не нужно.
          </p>
          <p className="mt-1 text-sm text-muted-foreground">
            {flow.provider === 'authenticator'
              ? 'Откройте приложение-аутентификатор на телефоне и введите шестизначный код для этого хранилища.'
              : 'Хранилище отправит код на вашу почту. Нажмите «Отправить код», затем введите его ниже.'}
          </p>
        </div>
        {flow.providers.length > 1 && (
          <RadioGroup
            ariaLabel="Способ подтверждения"
            value={flow.provider}
            onChange={pickProvider}
            disabled={busy}
            options={flow.providers.map((p) => ({ value: p, label: p === 'authenticator' ? 'Приложение-аутентификатор' : 'Код по почте' }))}
          />
        )}
        {flow.provider === 'email' && (
          <div className="flex flex-wrap items-center gap-3">
            <Button type="button" variant="secondary" onClick={() => void sendEmail()} disabled={busy}>
              {flow.emailSent ? 'Отправить код ещё раз' : 'Отправить код на почту'}
            </Button>
            {flow.emailSent && <span className="text-sm text-muted-foreground">Код отправлен. Проверьте почту.</span>}
          </div>
        )}
        <Notice tone={flow.retry ? 'warning' : 'info'}>
          {flow.message.replace(/[.!?]?$/, '.')}
          {flow.retry && ` Попытка ${flow.attempt} из ${MAX_TWOFACTOR_ATTEMPTS}.`}
        </Notice>
        <Field id="twofactor-code" label="Код" error={fieldError ?? error?.message}>
          <Input
            ref={codeInput}
            id="twofactor-code"
            name="verification-code"
            inputMode="numeric"
            autoComplete="one-time-code"
            spellCheck={false}
            value={code}
            onChange={(e) => setCode(e.target.value)}
            aria-invalid={Boolean(fieldError ?? error) || undefined}
            aria-describedby={describedBy('twofactor-code', false, Boolean(fieldError ?? error))}
            placeholder="123456"
            className="max-w-48 text-lg tracking-widest"
          />
        </Field>
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center">
          <Button type="button" variant="ghost" onClick={() => dispatch({ type: 'set', next: backToPassword() })} disabled={busy}>
            Назад к паролю
          </Button>
          <Button type="submit" disabled={busy} className="sm:min-w-40">
            {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
            Подтвердить
          </Button>
        </div>
      </form>
    );
  }

  const pwError = fieldError ?? (error && error.field === 'password' ? error.message : null);
  const generalError = error && error.field !== 'password' ? error : null;
  const sending = busy || checking;
  return (
    <form onSubmit={submit} autoComplete="off" noValidate className="flex flex-col gap-4" data-testid="unlock-form">
      {generalError && generalError.code === 'twofactor_unsupported' ? (
        <Notice tone="error">
          <p>{generalError.message}</p>
          <p className="mt-1">Что делать: войдите в хранилище в браузере, откройте настройки учётной записи, включите код из приложения-аутентификатора или код по почте и вернитесь сюда.</p>
        </Notice>
      ) : generalError && generalError.code === 'new_device' ? (
        <Notice tone="error">
          <p>{generalError.message}</p>
          <p className="mt-1">Что делать: откройте письмо от хранилища, подтвердите новое устройство и нажмите «{submitLabel}» ещё раз.</p>
        </Notice>
      ) : (
        generalError && <ErrorNotice error={generalError} />
      )}
      {connect && (
        <>
          <Field
            id="connect-server"
            label="Адрес хранилища"
            hint={connect.defaultServer && srv === connect.defaultServer ? 'Адрес предложил администратор. Если вам дали другой, замените его.' : 'Например, https://vault.example.com'}
            error={srvError}
          >
            <Input
              ref={srvInput}
              id="connect-server"
              inputMode="url"
              autoComplete="off"
              autoFocus={autoFocus}
              spellCheck={false}
              placeholder="https://vault.example.com"
              value={srv}
              onChange={(e) => {
                setSrv(e.target.value);
                setSrvNote(null);
                setAllowUnknown(false);
              }}
              aria-invalid={srvError ? true : undefined}
              aria-describedby={describedBy('connect-server', true, Boolean(srvError))}
            />
          </Field>
          <Hint label="Где это взять?">Адрес хранилища паролей вам дал администратор или он указан в приглашении. Обычно он выглядит как https://vault.example.com. Если адреса нет, спросите у администратора.</Hint>
          {srvNote && (
            <Notice tone={srvNote.tone === 'success' ? 'info' : srvNote.tone === 'warning' ? 'warning' : 'error'}>
              <span data-testid="server-check">{srvNote.text}</span>
              {srvNote.tone === 'warning' && (
                <span className="mt-2 block">
                  <Button type="button" variant="outline" size="sm" onClick={() => setAllowUnknown(true)}>
                    Всё равно продолжить
                  </Button>
                </span>
              )}
            </Notice>
          )}
          <Field id="connect-email" label="Почта учётной записи" hint="Та, с которой вы входите в хранилище." error={mailError}>
            <Input
              id="connect-email"
              type="email"
              autoComplete="off"
              placeholder="name@example.com"
              value={mail}
              onChange={(e) => setMail(e.target.value)}
              aria-invalid={mailError ? true : undefined}
              aria-describedby={describedBy('connect-email', true, Boolean(mailError))}
            />
          </Field>
        </>
      )}
      <Field id="master-password" label="Пароль от хранилища" error={pwError} hint={PASSWORD_HINT}>
        <PasswordField
          ref={pw}
          id="master-password"
          autoFocus={connect ? false : autoFocus}
          invalid={Boolean(pwError)}
          describedBy={describedBy('master-password', true, Boolean(pwError))}
        />
      </Field>
      <div className="flex flex-col gap-1">
        <Hint label="Забыли пароль?">Брокер не знает пароль и не может его восстановить. Обратитесь к администратору хранилища: он поможет сбросить доступ.</Hint>
        <Hint label="Почему здесь безопасно вводить пароль?">
          Эта страница открыта самим брокером на вашем компьютере и недоступна из сети. Пароль уходит только на сервер вашего хранилища и нигде не сохраняется: ни в окне, ни в журнале.
        </Hint>
      </div>
      <Field id="retention" label={RETENTION_LABEL} hint={`${RETENTION_HELP} ${RETENTION_RISK}`}>
        <ChoiceSelect
          id="retention"
          value={retention}
          options={options}
          onChange={(v) => {
            touched.current = true;
            setRetention(v);
          }}
          className="max-w-96"
        />
      </Field>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center">
        <Button type="submit" disabled={sending || blocked} className="sm:min-w-44">
          {sending && <Loader2 className="size-4 animate-spin" aria-hidden />}
          {blocked ? `Подождите ${wait} с` : checking ? 'Проверяем адрес…' : submitLabel}
        </Button>
      </div>
      <ConfirmDialog
        open={confirmServer !== null}
        title="Пароль будет отправлен на другой адрес"
        confirmLabel="Отправить пароль на новый адрес"
        cancelLabel="Отмена"
        danger
        onCancel={() => {
          confirmServer?.resolve(false);
          setConfirmServer(null);
        }}
        onConfirm={() => {
          confirmServer?.resolve(true);
          setConfirmServer(null);
        }}
      >
        Вы меняете адрес хранилища: пароль от хранилища уйдёт на «{confirmServer?.url}», а не на «{connect?.savedServer}». Продолжайте, только если этот адрес вам дал администратор.
      </ConfirmDialog>
    </form>
  );
}
