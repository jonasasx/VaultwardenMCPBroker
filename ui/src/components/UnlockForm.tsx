import { useEffect, useReducer, useRef, useState, type FormEvent } from 'react';
import { Loader2 } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import { api } from '@/lib/api';
import { useAction, useNow } from '@/lib/hooks';
import { normalizeServer, validateEmail, validateServer } from '@/lib/settingsForm';
import { passwordHint, retentionHelp, retentionLabel, retentionRisk, retentionTitle } from '@/lib/texts';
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

/** The default period must be one of the allowed ones; otherwise the nearest smaller one is taken. */
export function pickRetention(choices: number[], preferred: number): number {
  if (choices.includes(preferred)) return preferred;
  const lower = choices.filter((c) => c <= preferred);
  return lower.length > 0 ? Math.max(...lower) : (choices[0] ?? 0);
}

/** Connect mode (the wizard): the vault address and the email are added to the password, the address is checked before the password is sent. */
export interface ConnectMode {
  /** The address saved in the settings (empty on the first run). */
  savedServer: string;
  /** The address the administrator suggests (`policy.default_server`). */
  defaultServer: string;
}

type ServerNote = { tone: 'success' | 'warning' | 'error'; text: string } | null;

/**
 * Unlocking the vault: the password and the period, a second step with a verification code when needed.
 * The password is not kept in the state: it is read from the field on submit and wiped after the answer.
 * In `connect` mode (the first run) the form includes the address and the email: before the password is sent, the
 * broker checks that a password vault answers at the address (POST /api/server/check, the password is not sent for the check).
 */
export function UnlockForm({
  server,
  email,
  choices,
  defaultRetention,
  submitLabel,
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
  /** The chosen period becomes the default one (the first run). */
  rememberRetention?: boolean;
  connect?: ConnectMode;
  onUnlocked: (r: { status: Status; warning: string | null }) => void;
}) {
  const t = useT();
  const submitText = submitLabel ?? t('unlock.submit');
  const [flow, dispatch] = useReducer(reduce, undefined, initialFlow);
  const [retention, setRetention] = useState(String(pickRetention(choices, defaultRetention)));
  const [code, setCode] = useState('');
  const [fieldError, setFieldError] = useState<string | null>(null);
  const [blockedUntil, setBlockedUntil] = useState(0);
  // connect mode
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

  const options = choices.map((d) => ({ value: String(d), label: retentionLabel(d, true) }));

  // the list of allowed periods (the policy) or the default period from the settings arrived later: the value is
  // adjusted while the person has not chosen anything
  const touched = useRef(false);
  useEffect(() => {
    setRetention((cur) => (!touched.current || !choices.includes(Number(cur)) ? String(pickRetention(choices, defaultRetention)) : cur));
  }, [choices, defaultRetention]);
  // the default address from the administrator arrives together with the status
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

  /** Checks the address before the password. `true` means the password can be sent. */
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
      if (err.field === 'server') setSrvError(err.message ?? t('unlock.server.invalid'));
      else setSrvNote({ tone: 'error', text: err.message ?? t('unlock.server.checkFailed') });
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
          <h3 className="text-base font-semibold">{t('unlock.twofactor.title')}</h3>
          <p className="mt-1 text-sm text-muted-foreground">
            {t('unlock.twofactor.why')}
          </p>
          <p className="mt-1 text-sm text-muted-foreground">
            {flow.provider === 'authenticator' ? t('unlock.twofactor.authenticatorHelp') : t('unlock.twofactor.emailHelp')}
          </p>
        </div>
        {flow.providers.length > 1 && (
          <RadioGroup
            ariaLabel={t('unlock.twofactor.methodLabel')}
            value={flow.provider}
            onChange={pickProvider}
            disabled={busy}
            options={flow.providers.map((p) => ({ value: p, label: p === 'authenticator' ? t('unlock.twofactor.methodApp') : t('unlock.twofactor.methodEmail') }))}
          />
        )}
        {flow.provider === 'email' && (
          <div className="flex flex-wrap items-center gap-3">
            <Button type="button" variant="secondary" onClick={() => void sendEmail()} disabled={busy}>
              {flow.emailSent ? t('unlock.twofactor.resendEmail') : t('unlock.twofactor.sendEmail')}
            </Button>
            {flow.emailSent && <span className="text-sm text-muted-foreground">{t('unlock.twofactor.emailSent')}</span>}
          </div>
        )}
        <Notice tone={flow.retry ? 'warning' : 'info'}>
          {flow.message.replace(/[.!?]?$/, '.')}
          {flow.retry && ` ${t('unlock.twofactor.attempt', { attempt: flow.attempt, max: MAX_TWOFACTOR_ATTEMPTS })}`}
        </Notice>
        <Field id="twofactor-code" label={t('unlock.twofactor.codeLabel')} error={fieldError ?? error?.message}>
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
            placeholder={t('unlock.twofactor.codePlaceholder')}
            className="max-w-48 text-lg tracking-widest"
          />
        </Field>
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center">
          <Button type="button" variant="ghost" onClick={() => dispatch({ type: 'set', next: backToPassword() })} disabled={busy}>
            {t('unlock.twofactor.back')}
          </Button>
          <Button type="submit" disabled={busy} className="sm:min-w-40">
            {busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
            {t('unlock.twofactor.confirm')}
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
          <p className="mt-1">{t('unlock.unsupported.hint')}</p>
        </Notice>
      ) : generalError && generalError.code === 'new_device' ? (
        <Notice tone="error">
          <p>{generalError.message}</p>
          <p className="mt-1">{t('unlock.newDevice.hint', { submit: submitText })}</p>
        </Notice>
      ) : (
        generalError && <ErrorNotice error={generalError} />
      )}
      {connect && (
        <>
          <Field
            id="connect-server"
            label={t('unlock.server.label')}
            hint={connect.defaultServer && srv === connect.defaultServer ? t('unlock.server.hintSuggested') : t('unlock.server.hintExample')}
            error={srvError}
          >
            <Input
              ref={srvInput}
              id="connect-server"
              inputMode="url"
              autoComplete="off"
              autoFocus={autoFocus}
              spellCheck={false}
              placeholder={t('unlock.server.placeholder')}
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
          <Hint label={t('unlock.server.helpLabel')}>{t('unlock.server.help')}</Hint>
          {srvNote && (
            <Notice tone={srvNote.tone === 'success' ? 'info' : srvNote.tone === 'warning' ? 'warning' : 'error'}>
              <span data-testid="server-check">{srvNote.text}</span>
              {srvNote.tone === 'warning' && (
                <span className="mt-2 block">
                  <Button type="button" variant="outline" size="sm" onClick={() => setAllowUnknown(true)}>
                    {t('unlock.server.continueAnyway')}
                  </Button>
                </span>
              )}
            </Notice>
          )}
          <Field id="connect-email" label={t('unlock.email.label')} hint={t('unlock.email.hint')} error={mailError}>
            <Input
              id="connect-email"
              type="email"
              autoComplete="off"
              placeholder={t('unlock.email.placeholder')}
              value={mail}
              onChange={(e) => setMail(e.target.value)}
              aria-invalid={mailError ? true : undefined}
              aria-describedby={describedBy('connect-email', true, Boolean(mailError))}
            />
          </Field>
        </>
      )}
      <Field id="master-password" label={t('unlock.password.label')} error={pwError} hint={passwordHint()}>
        <PasswordField
          ref={pw}
          id="master-password"
          autoFocus={connect ? false : autoFocus}
          invalid={Boolean(pwError)}
          describedBy={describedBy('master-password', true, Boolean(pwError))}
        />
      </Field>
      <div className="flex flex-col gap-1">
        <Hint label={t('unlock.password.forgotLabel')}>{t('unlock.password.forgot')}</Hint>
        <Hint label={t('unlock.password.safeLabel')}>{t('unlock.password.safe')}</Hint>
      </div>
      <Field id="retention" label={retentionTitle()} hint={`${retentionHelp()} ${retentionRisk()}`}>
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
          {blocked ? t('unlock.wait', { seconds: wait }) : checking ? t('unlock.checking') : submitText}
        </Button>
      </div>
      <ConfirmDialog
        open={confirmServer !== null}
        title={t('unlock.confirmServer.title')}
        confirmLabel={t('unlock.confirmServer.confirm')}
        cancelLabel={t('unlock.confirmServer.cancel')}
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
        {t('unlock.confirmServer.text', { url: confirmServer?.url ?? '', saved: connect?.savedServer ?? '' })}
      </ConfirmDialog>
    </form>
  );
}
