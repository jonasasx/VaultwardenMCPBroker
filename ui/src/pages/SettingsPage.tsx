import { Fragment, useEffect, useMemo, useState, type ReactNode } from 'react';
import { Loader2, Lock } from 'lucide-react';
import { LanguagePicker } from '@/components/LanguagePicker';
import { AgentsPanel } from '@/components/AgentsPanel';
import { WrapPanel } from '@/components/WrapPanel';
import { UpdatesPanel } from '@/components/UpdatesPanel';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { DANGER_BUTTON } from '@/components/danger';
import { ErrorNotice } from '@/components/ErrorNotice';
import { Cmd, ExpertBlock } from '@/components/ExpertBlock';
import { useVerify } from '@/components/VerifyDialog';
import { describedBy, Field } from '@/components/Field';
import { Hint } from '@/components/Hint';
import PageContainer from '@/components/PageContainer';
import { RiskDialog, type RiskKey } from '@/components/RiskDialog';
import { RadioGroup } from '@/components/RadioGroup';
import { PageSkeleton } from '@/components/Skeleton';
import { ErrorState, Notice } from '@/components/StateViews';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import { askNotificationPermission, loadPrefs, notificationState, savePrefs, type SignalPrefs } from '@/lib/notify';
import { normalizeServer, validateEmail, validateServer } from '@/lib/settingsForm';
import { useStatus } from '@/lib/StatusContext';
import { agentName, IDLE_CHOICES, idleLabel, retentionHelp, retentionLabel, retentionRisk } from '@/lib/texts';
import { formatDateTime } from '@/lib/format';
import type { AllowAllFor, Settings, SettingsConfirm, SettingsResponse } from '@/lib/types';

export default function SettingsPage() {
  const t = useT();
  const { data, error, loading, reload } = useAsync(() => api.settings(), []);
  if (loading && !data) {
    return (
      <PageContainer title={t('settings.title')}>
        <PageSkeleton />
      </PageContainer>
    );
  }
  if (error && !data) {
    return (
      <PageContainer title={t('settings.title')}>
        <Card>
          <CardContent>
            <ErrorState message={error.message} onRetry={reload} />
          </CardContent>
        </Card>
      </PageContainer>
    );
  }
  if (!data) return null;
  return <SettingsForm initial={data} />;
}

function SettingsForm({ initial }: { initial: SettingsResponse }) {
  const t = useT();
  const { status, applyStatus, setWarning, setUnlockNote, refresh } = useStatus();
  const [resp, setResp] = useState(initial);
  const s = resp.settings;
  const unlocked = status?.state === 'unlocked';
  const byAgent = Boolean(status?.window_opened_by_agent);

  const [server, setServer] = useState(s.server);
  const [email, setEmail] = useState(s.email);
  const [serverError, setServerError] = useState<string | null>(null);
  const [emailError, setEmailError] = useState<string | null>(null);
  const [note, setNote] = useState<{ tone: 'info' | 'error'; text: string } | null>(null);
  const [failure, setFailure] = useState<ApiError | null>(null);
  const [risk, setRisk] = useState<RiskKey | null>(null);
  const [unattendedFor, setUnattendedFor] = useState<AllowAllFor>('1h');
  const [serverConfirm, setServerConfirm] = useState<string | null>(null);
  const [prefs, setPrefs] = useState<SignalPrefs>(loadPrefs);
  const [permNote, setPermNote] = useState<string | null>(null);
  const save = useAction();
  const toggle = useAction();
  const lock = useAction();
  // changes that weaken the protection are confirmed by the operating system on the screen of the computer
  const verify = useVerify();

  useEffect(() => {
    setServer(resp.settings.server);
    setEmail(resp.settings.email);
  }, [resp.settings.server, resp.settings.email]);

  const ver = status?.verification ?? resp.verification;
  const strict = ver ? ver.strict : s.user_verification === 'ask';
  const pinned = Boolean(ver?.pinned);
  const approval = status?.approval ?? resp.approval;
  const unattended = approval?.mode === 'allow_all';
  const unattendedOptions = useMemo(
    () =>
      (['1h', '24h', '7d', 'forever'] as const).map((v) => ({ value: v, label: t(`settings.unattended.duration.${v}` as const) })),
    [t],
  );
  const retentionOptions = useMemo(() => resp.policy.choices.map((d) => ({ value: String(d), label: retentionLabel(d, true) })), [resp.policy.choices]);
  const idleOptions = useMemo(() => {
    const list = IDLE_CHOICES.includes(s.idle_lock_minutes) ? IDLE_CHOICES : [...IDLE_CHOICES, s.idle_lock_minutes].sort((a, b) => a - b);
    return list.map((m) => ({ value: String(m), label: idleLabel(m) }));
  }, [s.idle_lock_minutes]);

  async function patch(p: Partial<Settings> & SettingsConfirm, okText?: string): Promise<ApiError | null> {
    setNote(null);
    setFailure(null);
    const res = await toggle.run(() => verify.run((proof) => api.saveSettings(proof ? { ...p, verify: proof } : p)));
    if (!res) return null;
    if (res.ok) {
      setResp(res.value);
      if (okText) setNote({ tone: 'info', text: okText });
      void refresh();
      return null;
    }
    setFailure(res.error);
    return res.error;
  }

  async function saveConnection(confirmChange = false) {
    setServerError(null);
    setEmailError(null);
    setNote(null);
    setFailure(null);
    const srv = normalizeServer(server);
    const se = validateServer(srv);
    const ee = validateEmail(email);
    setServerError(se);
    setEmailError(ee);
    if (se || ee) return;
    const res = await save.run(() =>
      verify.run((proof) => api.saveSettings({ server: srv, email: email.trim(), ...(confirmChange ? { confirm_server_change: true } : {}), ...(proof ? { verify: proof } : {}) })),
    );
    if (!res) return;
    if (res.ok) {
      setResp(res.value);
      setNote({ tone: 'info', text: t('settings.vault.saved') });
      void refresh();
    } else if (res.error.code === 'confirmation_required' && res.error.field === 'server') {
      setServerConfirm(srv);
    } else if (res.error.field === 'server') setServerError(res.error.message);
    else if (res.error.field === 'email') setEmailError(res.error.message);
    else setFailure(res.error);
  }

  async function lockNow() {
    setNote(null);
    setFailure(null);
    const res = await lock.run(() => api.lock());
    if (!res) return;
    if (res.ok) {
      setWarning(null);
      setUnlockNote(null);
      applyStatus(res.value.status);
      setNote({ tone: 'info', text: t('settings.vault.locked') });
    } else setFailure(res.error);
  }

  /** Closes the risk dialog and returns focus to the switch it was opened from. */
  function closeRisk() {
    const id =
      risk === 'bind_host' ? 'set-bind' : risk === 'approval_mode' ? 'set-unattended-on' : risk === 'update_policy' ? 'set-update-auto' : risk === 'user_verification' ? 'set-user-verification' : 'set-ask';
    setRisk(null);
    setTimeout(() => document.getElementById(id)?.focus(), 0);
  }

  function setSignal(next: SignalPrefs) {
    setPrefs(next);
    savePrefs(next);
  }

  async function toggleNotification(on: boolean) {
    setPermNote(null);
    if (!on) return setSignal({ ...prefs, notification: false });
    const perm = await askNotificationPermission();
    if (perm === 'granted') setSignal({ ...prefs, notification: true });
    else {
      setSignal({ ...prefs, notification: false });
      setPermNote(
        perm === 'unsupported' ? t('settings.signal.unsupported') : t('settings.signal.denied'),
      );
    }
  }

  const dirty = normalizeServer(server) !== s.server || email.trim() !== s.email;

  return (
    <PageContainer title={t('settings.title')}>
      <div className="flex w-full max-w-3xl flex-col gap-4">
        {note && <Notice tone={note.tone}>{note.text}</Notice>}
        {failure && <ErrorNotice error={failure} />}
        {byAgent && <Notice tone="error">{t('settings.byAgentNotice')}</Notice>}
        {status?.verification?.mode === 'unavailable' && <Notice tone="warning">{t('settings.verifyUnavailable')}</Notice>}

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.vault.title')}</CardTitle>
            <CardDescription>{t('settings.vault.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <Field id="set-server" label={t('settings.vault.serverLabel')} hint={t('settings.vault.serverHint')} error={serverError}>
              <Input
                id="set-server"
                inputMode="url"
                autoComplete="off"
                spellCheck={false}
                value={server}
                disabled={unlocked}
                onChange={(e) => setServer(e.target.value)}
                aria-invalid={serverError ? true : undefined}
                aria-describedby={describedBy('set-server', true, Boolean(serverError))}
              />
            </Field>
            <Hint label={t('settings.vault.serverHelpLabel')}>{t('settings.vault.serverHelp')}</Hint>
            <Field id="set-email" label={t('settings.vault.emailLabel')} error={emailError}>
              <Input
                id="set-email"
                type="email"
                autoComplete="off"
                value={email}
                disabled={unlocked}
                onChange={(e) => setEmail(e.target.value)}
                aria-invalid={emailError ? true : undefined}
                aria-describedby={describedBy('set-email', false, Boolean(emailError))}
              />
            </Field>
            {unlocked ? (
              <div className="flex flex-col gap-2">
                <p className="text-sm text-muted-foreground">{t('settings.vault.lockFirst')}</p>
                <div>
                  <Button variant="outline" onClick={() => void lockNow()} disabled={lock.busy}>
                    {lock.busy ? <Loader2 className="size-4 animate-spin" aria-hidden /> : <Lock className="size-4" aria-hidden />}
                    {t('settings.vault.lockNow')}
                  </Button>
                </div>
              </div>
            ) : (
              <div>
                <Button onClick={() => void saveConnection()} disabled={save.busy || !dirty}>
                  {save.busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                  {t('settings.vault.save')}
                </Button>
              </div>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.protection.title')}</CardTitle>
            <CardDescription>{t('settings.protection.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-5">
            <Field id="set-retention" label={t('settings.protection.retentionLabel')} hint={`${retentionHelp()} ${retentionRisk()}`}>
              <ChoiceSelect
                id="set-retention"
                value={String(s.retention_days)}
                options={retentionOptions}
                disabled={toggle.busy}
                className="max-w-96"
                onChange={(v) => void patch({ retention_days: Number(v) })}
              />
            </Field>
            <ToggleRow
              id="set-ask"
              label={t('settings.protection.askLabel')}
              hint={t('settings.protection.askHint')}
              checked={s.ask_on_first_use}
              disabled={toggle.busy || byAgent}
              onChange={(on) => (on ? void patch({ ask_on_first_use: true }) : setRisk('ask_on_first_use'))}
            />
            <ToggleRow
              id="set-bind"
              label={t('settings.protection.bindLabel')}
              hint={t('settings.protection.bindHint')}
              checked={s.bind_host}
              disabled={toggle.busy || byAgent}
              onChange={(on) => (on ? void patch({ bind_host: true }) : setRisk('bind_host'))}
            />
            <Field id="set-idle" label={t('settings.protection.idleLabel')} hint={t('settings.protection.idleHint')}>
              <ChoiceSelect id="set-idle" value={String(s.idle_lock_minutes)} options={idleOptions} disabled={toggle.busy} className="max-w-72" onChange={(v) => void patch({ idle_lock_minutes: Number(v) })} />
            </Field>
            {resp.policy.invalid && <Notice tone="warning">{t('settings.protection.policyInvalid')}</Notice>}
          </CardContent>
        </Card>

        <Card data-testid="unattended-card">
          <CardHeader>
            <CardTitle>{t('settings.unattended.title')}</CardTitle>
            <CardDescription>{t('settings.unattended.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <p className="text-sm font-medium" data-testid="unattended-state" data-mode={unattended ? 'allow_all' : 'ask'}>
              {unattended ? t('settings.unattended.stateOn') : t('settings.unattended.stateOff')}
            </p>
            {unattended && (
              <p className="text-sm text-muted-foreground" data-testid="unattended-ends">
                {approval?.until ? t('settings.unattended.endsAt', { time: formatDateTime(approval.until) }) : t('settings.unattended.endsNever')}
              </p>
            )}
            <Notice tone="warning">{t('settings.unattended.risk')}</Notice>
            {unattended ? (
              <div>
                <Button
                  id="set-unattended-off"
                  variant="outline"
                  disabled={toggle.busy}
                  onClick={() => void patch({ approval_mode: 'ask' }, t('settings.unattended.turnedOff'))}
                >
                  {toggle.busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                  {t('settings.unattended.turnOff')}
                </Button>
              </div>
            ) : (
              <>
                <div className="flex flex-col gap-2">
                  <span className="text-sm font-medium">{t('settings.unattended.durationLabel')}</span>
                  <RadioGroup options={unattendedOptions} value={unattendedFor} onChange={setUnattendedFor} ariaLabel={t('settings.unattended.durationLabel')} disabled={toggle.busy || byAgent} />
                </div>
                <div>
                  <Button id="set-unattended-on" variant="outline" className={DANGER_BUTTON} disabled={toggle.busy || byAgent} onClick={() => setRisk('approval_mode')}>
                    {t('settings.unattended.turnOn')}
                  </Button>
                </div>
              </>
            )}
          </CardContent>
        </Card>

        <Card data-testid="user-verification-card">
          <CardHeader>
            <CardTitle>{t('settings.verification.title')}</CardTitle>
            <CardDescription>{t('settings.verification.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <ToggleRow
              id="set-user-verification"
              label={t('settings.verification.label')}
              hint={t('settings.verification.hint')}
              checked={strict}
              disabled={toggle.busy || byAgent || pinned}
              onChange={(on) => (on ? void patch({ user_verification: 'ask' }, t('settings.verification.turnedOn')) : setRisk('user_verification'))}
            />
            {pinned && <Notice tone="info">{t('settings.verification.pinned')}</Notice>}
            <p className="text-sm text-muted-foreground" data-testid="user-verification-limits">
              {t('settings.verification.limits')}
            </p>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.signal.title')}</CardTitle>
            <CardDescription>{t('settings.signal.description')}</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <ToggleRow id="set-sound" label={t('settings.signal.soundLabel')} hint={t('settings.signal.soundHint')} checked={prefs.sound} onChange={(on) => setSignal({ ...prefs, sound: on })} />
            <ToggleRow
              id="set-notify"
              label={t('settings.signal.notifyLabel')}
              hint={
                notificationState() === 'denied'
                  ? t('settings.signal.notifyHintDenied')
                  : t('settings.signal.notifyHint')
              }
              checked={prefs.notification && notificationState() === 'granted'}
              disabled={notificationState() === 'unsupported'}
              onChange={(on) => void toggleNotification(on)}
            />
            {permNote && <Notice tone="warning">{permNote}</Notice>}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.language.title')}</CardTitle>
            <CardDescription>{t('settings.language.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            <LanguagePicker />
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.agents.title')}</CardTitle>
            <CardDescription>{t('settings.agents.description')}</CardDescription>
          </CardHeader>
          <CardContent>
            <AgentsPanel />
          </CardContent>
        </Card>

        {status?.capabilities?.wrap && (
          <Card>
            <CardHeader>
              <CardTitle>{t('settings.wrap.title')}</CardTitle>
              <CardDescription>
                {t('settings.wrap.description')}
              </CardDescription>
            </CardHeader>
            <CardContent>
              <WrapPanel />
            </CardContent>
          </Card>
        )}

        {status?.capabilities?.updates && (
          <Card>
            <CardHeader>
              <CardTitle>{t('settings.updates.title')}</CardTitle>
              <CardDescription>{t('settings.updates.description')}</CardDescription>
            </CardHeader>
            <CardContent>
              <UpdatesPanel
                policy={s.update_policy ?? 'notify'}
                policyBusy={toggle.busy}
                onPolicy={(p) => (p === 'auto' ? setRisk('update_policy') : void patch({ update_policy: p }, t('settings.updates.policySaved')))}
              />
            </CardContent>
          </Card>
        )}

        <Card>
          <CardHeader>
            <CardTitle>{t('settings.about.title')}</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-2 text-sm" data-testid="about">
              <dt className="text-muted-foreground">{t('settings.about.version')}</dt>
              <dd>{status?.version ?? '—'}</dd>
              <dt className="text-muted-foreground">{t('settings.about.connected')}</dt>
              <dd>{status?.clients ?? 0}</dd>
              <dt className="text-muted-foreground">{t('settings.about.found')}</dt>
              <dd>
                {(status?.agents ?? [])
                  .filter((a) => a.found)
                  .map((a) => agentName(a.id))
                  .join(', ') || t('settings.about.foundNone')}
              </dd>
              <dt className="text-muted-foreground">{t('settings.about.limit')}</dt>
              <dd>
                {resp.policy.max_retention_days > 0 ? t('settings.about.limitDays', { count: resp.policy.max_retention_days }) : t('settings.about.limitSession')}
              </dd>
            </dl>
            <ExpertBlock>
              <p>{rich(t('settings.expert.address', { address: '{address}' }), { address: <Cmd>127.0.0.1:{status?.window.port ?? '—'}</Cmd> })}</p>
              <p>
                {rich(t('settings.expert.commands', { open: '{open}', status: '{status}', lock: '{lock}' }), {
                  open: <Cmd>vaultwarden-mcp-broker open</Cmd>,
                  status: <Cmd>vaultwarden-mcp-broker status</Cmd>,
                  lock: <Cmd>vaultwarden-mcp-broker lock</Cmd>,
                })}
              </p>
              <p>{t('settings.expert.keyStore')}</p>
            </ExpertBlock>
          </CardContent>
        </Card>
      </div>

      <RiskDialog
        kind={risk}
        onCancel={() => closeRisk()}
        apply={async () => {
          if (!risk) return null;
          const err =
            risk === 'approval_mode'
              ? await patch({ approval_mode: 'allow_all', allow_all_for: unattendedFor }, t('settings.unattended.turnedOn'))
              : risk === 'update_policy'
                ? await patch({ update_policy: 'auto' }, t('settings.updates.policySaved'))
                : risk === 'user_verification'
                  ? await patch({ user_verification: 'off' }, t('settings.verification.turnedOff'))
                  : await patch({ [risk]: false } as Partial<Settings>);
          if (!err) closeRisk();
          return err;
        }}
      />
      {verify.dialog}

      <ConfirmDialog
        open={serverConfirm !== null}
        title={t('settings.vault.changeTitle')}
        confirmLabel={t('settings.vault.changeConfirm')}
        danger
        busy={save.busy}
        onCancel={() => setServerConfirm(null)}
        onConfirm={async () => {
          setServerConfirm(null);
          await saveConnection(true);
        }}
      >
        {t('settings.vault.changeBody', { newServer: serverConfirm ?? '', oldServer: s.server })}
      </ConfirmDialog>
    </PageContainer>
  );
}

/** Renders a translated sentence with `{name}` slots filled by elements (the commands of the expert block). */
function rich(text: string, slots: Record<string, ReactNode>): ReactNode[] {
  return text.split(/(\{\w+\})/).map((part, i) => {
    const name = /^\{(\w+)\}$/.exec(part)?.[1];
    return name && name in slots ? <Fragment key={i}>{slots[name]}</Fragment> : part;
  });
}

function ToggleRow({
  id,
  label,
  hint,
  checked,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  hint: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label htmlFor={id} className="touch-target flex items-start justify-between gap-4" data-testid={`row-${id}`}>
      <span className="min-w-0">
        <span className="block text-sm font-medium">{label}</span>
        <span id={`${id}-hint`} className="mt-0.5 block text-sm text-muted-foreground">
          {hint}
        </span>
      </span>
      <Switch id={id} checked={checked} disabled={disabled} onCheckedChange={(v: boolean) => onChange(v)} aria-describedby={`${id}-hint`} />
    </label>
  );
}
