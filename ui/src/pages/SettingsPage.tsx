import { useEffect, useMemo, useState } from 'react';
import { Loader2, Lock } from 'lucide-react';
import { AgentsPanel } from '@/components/AgentsPanel';
import { WrapPanel } from '@/components/WrapPanel';
import { UpdatesPanel } from '@/components/UpdatesPanel';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { ErrorNotice } from '@/components/ErrorNotice';
import { Cmd, ExpertBlock } from '@/components/ExpertBlock';
import { describedBy, Field } from '@/components/Field';
import { Hint } from '@/components/Hint';
import PageContainer from '@/components/PageContainer';
import { RiskDialog, type RiskKey } from '@/components/RiskDialog';
import { PageSkeleton } from '@/components/Skeleton';
import { ErrorState, Notice } from '@/components/StateViews';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { api, type ApiError } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import { askNotificationPermission, loadPrefs, notificationState, savePrefs, type SignalPrefs } from '@/lib/notify';
import { normalizeServer, validateEmail, validateServer } from '@/lib/settingsForm';
import { useStatus } from '@/lib/StatusContext';
import { agentName, IDLE_CHOICES, idleLabel, RETENTION_HELP, RETENTION_RISK, retentionLabel } from '@/lib/texts';
import type { Settings, SettingsResponse } from '@/lib/types';

export default function SettingsPage() {
  const { data, error, loading, reload } = useAsync(() => api.settings(), []);
  if (loading && !data) {
    return (
      <PageContainer title="Настройки">
        <PageSkeleton />
      </PageContainer>
    );
  }
  if (error && !data) {
    return (
      <PageContainer title="Настройки">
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
  const [serverConfirm, setServerConfirm] = useState<string | null>(null);
  const [prefs, setPrefs] = useState<SignalPrefs>(loadPrefs);
  const [permNote, setPermNote] = useState<string | null>(null);
  const save = useAction();
  const toggle = useAction();
  const lock = useAction();

  useEffect(() => {
    setServer(resp.settings.server);
    setEmail(resp.settings.email);
  }, [resp.settings.server, resp.settings.email]);

  const retentionOptions = useMemo(() => resp.policy.choices.map((d) => ({ value: String(d), label: retentionLabel(d, true) })), [resp.policy.choices]);
  const idleOptions = useMemo(() => {
    const list = IDLE_CHOICES.includes(s.idle_lock_minutes) ? IDLE_CHOICES : [...IDLE_CHOICES, s.idle_lock_minutes].sort((a, b) => a - b);
    return list.map((m) => ({ value: String(m), label: idleLabel(m) }));
  }, [s.idle_lock_minutes]);

  async function patch(p: Partial<Settings>, okText?: string): Promise<ApiError | null> {
    setNote(null);
    setFailure(null);
    const res = await toggle.run(() => api.saveSettings(p));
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
    const res = await save.run(() => api.saveSettings({ server: srv, email: email.trim(), ...(confirmChange ? { confirm_server_change: true } : {}) }));
    if (!res) return;
    if (res.ok) {
      setResp(res.value);
      setNote({ tone: 'info', text: 'Хранилище сохранено. Чтобы им пользоваться, разблокируйте его на главной странице.' });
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
      setNote({ tone: 'info', text: 'Хранилище заблокировано. Чтобы продолжить, введите пароль от хранилища на главной странице.' });
    } else setFailure(res.error);
  }

  /** Закрывает окно риска и возвращает фокус на переключатель, с которого оно открылось. */
  function closeRisk() {
    const id = risk === 'bind_host' ? 'set-bind' : 'set-ask';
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
        perm === 'unsupported' ? 'Этот браузер не умеет показывать уведомления.' : 'Браузер не разрешил уведомления. Разрешите их для этой страницы в настройках сайта в адресной строке и включите снова.',
      );
    }
  }

  const dirty = normalizeServer(server) !== s.server || email.trim() !== s.email;

  return (
    <PageContainer title="Настройки">
      <div className="flex w-full max-w-3xl flex-col gap-4">
        {note && <Notice tone={note.tone}>{note.text}</Notice>}
        {failure && <ErrorNotice error={failure} />}
        {byAgent && <Notice tone="error">Это окно открыл процесс агента, поэтому менять защиту здесь нельзя. Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск».</Notice>}

        <Card>
          <CardHeader>
            <CardTitle>Хранилище</CardTitle>
            <CardDescription>Откуда брокер берёт пароли и токены для агентов.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <Field id="set-server" label="Адрес хранилища" hint="Например, https://vault.example.com" error={serverError}>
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
            <Hint label="Где взять адрес хранилища?">Адрес вам дал администратор или он указан в приглашении в хранилище. Если его нет, спросите у администратора.</Hint>
            <Field id="set-email" label="Почта учётной записи" error={emailError}>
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
                <p className="text-sm text-muted-foreground">Чтобы сменить адрес или почту, сначала заблокируйте хранилище. Брокер забудет пароль: агенты не смогут пользоваться записями, пока вы не введёте его снова.</p>
                <div>
                  <Button variant="outline" onClick={() => void lockNow()} disabled={lock.busy}>
                    {lock.busy ? <Loader2 className="size-4 animate-spin" aria-hidden /> : <Lock className="size-4" aria-hidden />}
                    Заблокировать сейчас
                  </Button>
                </div>
              </div>
            ) : (
              <div>
                <Button onClick={() => void saveConnection()} disabled={save.busy || !dirty}>
                  {save.busy && <Loader2 className="size-4 animate-spin" aria-hidden />}
                  Сохранить
                </Button>
              </div>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Пароль и защита</CardTitle>
            <CardDescription>Как долго не спрашивать пароль и когда агентам нужно ваше разрешение.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-5">
            <Field id="set-retention" label="Срок хранения пароля по умолчанию" hint={`${RETENTION_HELP} ${RETENTION_RISK}`}>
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
              label="Спрашивать при первом использовании записи"
              hint="Брокер спросит вас, прежде чем агент впервые воспользуется записью. Для сайта, адрес которого совпадает с адресом записи, вопрос не задаётся: пароль уходит только на этот адрес."
              checked={s.ask_on_first_use}
              disabled={toggle.busy || byAgent}
              onChange={(on) => (on ? void patch({ ask_on_first_use: true }) : setRisk('ask_on_first_use'))}
            />
            <ToggleRow
              id="set-bind"
              label="Привязка к адресу записи"
              hint="Пароль уходит в сеть только на сайт, указанный в записи."
              checked={s.bind_host}
              disabled={toggle.busy || byAgent}
              onChange={(on) => (on ? void patch({ bind_host: true }) : setRisk('bind_host'))}
            />
            <Field id="set-idle" label="Автоблокировка при бездействии" hint="Хранилище заблокируется, если агенты не пользовались записями указанное время.">
              <ChoiceSelect id="set-idle" value={String(s.idle_lock_minutes)} options={idleOptions} disabled={toggle.busy} className="max-w-72" onChange={(v) => void patch({ idle_lock_minutes: Number(v) })} />
            </Field>
            {resp.policy.invalid && <Notice tone="warning">Файл ограничений администратора повреждён, пока доступен только срок «Пока не перезагружу компьютер».</Notice>}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle>Сигнал о новых запросах</CardTitle>
            <CardDescription>Если окно закрыто, брокер сам покажет уведомление Windows «Агент ждёт вашего ответа». Здесь настраивается сигнал, пока вкладка с окном открыта.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <ToggleRow id="set-sound" label="Звук при новом запросе" hint="Два коротких сигнала." checked={prefs.sound} onChange={(on) => setSignal({ ...prefs, sound: on })} />
            <ToggleRow
              id="set-notify"
              label="Уведомление браузера"
              hint={
                notificationState() === 'denied'
                  ? 'Браузер запретил уведомления для этой страницы. Разрешите их в настройках сайта.'
                  : 'Показывается, когда вкладка не на виду. Браузер спросит разрешение.'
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
            <CardTitle>Агенты</CardTitle>
            <CardDescription>Какие агенты на этом компьютере подключены к брокеру.</CardDescription>
          </CardHeader>
          <CardContent>
            <AgentsPanel />
          </CardContent>
        </Card>

        {status?.capabilities?.wrap && (
          <Card>
            <CardHeader>
              <CardTitle>Защитить ввод паролей в браузере агента</CardTitle>
              <CardDescription>
                Если агент управляет браузером, брокер может подставлять пароли в страницы сам, не показывая их агенту. Агент подхватит изменение после перезапуска.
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
              <CardTitle>Обновления</CardTitle>
              <CardDescription>Новые версии брокера приходят с подписью разработчика: неподписанный файл брокер не установит.</CardDescription>
            </CardHeader>
            <CardContent>
              <UpdatesPanel policy={s.update_policy ?? 'auto'} policyBusy={toggle.busy} onPolicy={(p) => void patch({ update_policy: p }, 'Способ обновления сохранён.')} />
            </CardContent>
          </Card>
        )}

        <Card>
          <CardHeader>
            <CardTitle>О программе</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-2 text-sm" data-testid="about">
              <dt className="text-muted-foreground">Версия</dt>
              <dd>{status?.version ?? '—'}</dd>
              <dt className="text-muted-foreground">Агентов на связи</dt>
              <dd>{status?.clients ?? 0}</dd>
              <dt className="text-muted-foreground">Найдены на компьютере</dt>
              <dd>
                {(status?.agents ?? [])
                  .filter((a) => a.found)
                  .map((a) => agentName(a.id))
                  .join(', ') || 'не найдены'}
              </dd>
              <dt className="text-muted-foreground">Ограничение администратора</dt>
              <dd>
                {resp.policy.max_retention_days > 0 ? `пароль можно запомнить не больше чем на ${resp.policy.max_retention_days} дн.` : 'пароль запоминается только до перезапуска брокера'}
              </dd>
            </dl>
            <ExpertBlock>
              <p>
                Адрес окна: <Cmd>127.0.0.1:{status?.window.port ?? '—'}</Cmd>. Окно доступно только с этого компьютера, а его сессия живёт в памяти вкладки.
              </p>
              <p>
                Открыть окно из командной строки: <Cmd>vaultwarden-mcp-broker open</Cmd>. Состояние: <Cmd>vaultwarden-mcp-broker status</Cmd>. Заблокировать: <Cmd>vaultwarden-mcp-broker lock</Cmd>.
              </p>
              <p>Брокер хранит не пароль, а зашифрованный ключ доступа в защищённом хранилище Windows; срок его жизни задаётся выше.</p>
            </ExpertBlock>
          </CardContent>
        </Card>
      </div>

      <RiskDialog
        kind={risk}
        onCancel={() => closeRisk()}
        apply={async (code) => {
          if (!risk) return null;
          const err = await patch({ [risk]: false, confirm_code: code } as Partial<Settings>);
          if (!err) closeRisk();
          return err;
        }}
      />

      <ConfirmDialog
        open={serverConfirm !== null}
        title="Пароль будет отправляться на другой адрес"
        confirmLabel="Сменить адрес"
        danger
        busy={save.busy}
        onCancel={() => setServerConfirm(null)}
        onConfirm={async () => {
          setServerConfirm(null);
          await saveConnection(true);
        }}
      >
        Вы меняете адрес хранилища: пароль от хранилища будет отправляться на «{serverConfirm}», а не на «{s.server}». Продолжайте, только если этот адрес вам дал администратор.
      </ConfirmDialog>
    </PageContainer>
  );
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
