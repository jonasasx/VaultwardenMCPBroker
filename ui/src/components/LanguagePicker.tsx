import { useState } from 'react';
import { LOCALES, type Locale } from '@/i18n';
import { browserLocale, chooseLocale, languageSetting, useLocale, useT } from '@/i18n/runtime';
import { api, asApiError, type ApiError } from '@/lib/api';
import { cn } from '@/lib/utils';
import { ErrorNotice } from './ErrorNotice';

const nameOf = (id: Locale): string => LOCALES.find((l) => l.id === id)?.name ?? id;

/**
 * The interface language: "System default" and the ten languages by their own names. The choice applies at once
 * and is saved in the daemon (`settings.language`); if saving fails, the previous choice comes back.
 */
export function LanguagePicker() {
  const t = useT();
  const { chosen } = useLocale();
  // One save at a time: a late failure of an older click would otherwise roll back a newer choice.
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ApiError | null>(null);

  async function choose(locale: Locale | null) {
    if (busy || locale === chosen) return;
    setBusy(true);
    setError(null);
    const previous = chosen;
    await chooseLocale(locale);
    try {
      await api.saveSettings({ language: languageSetting(locale) });
    } catch (e) {
      await chooseLocale(previous);
      setError(asApiError(e));
    } finally {
      setBusy(false);
    }
  }

  const option = (checked: boolean) =>
    cn('touch-target flex cursor-pointer items-center gap-3 rounded-lg border px-3 py-2 text-sm', checked ? 'border-primary bg-primary/5 font-medium' : 'border-[var(--control-border)] hover:bg-muted');

  return (
    <div className="flex flex-col gap-3">
      <div role="radiogroup" aria-label={t('settings.language.group')} aria-busy={busy} data-testid="language-picker" className="grid gap-2 sm:grid-cols-2">
        <label className={option(chosen === null)}>
          <input type="radio" name="ui-locale" className="size-4 accent-[var(--primary)]" checked={chosen === null} disabled={busy} onChange={() => void choose(null)} />
          <span>
            {t('settings.language.system')}
            <span className="text-muted-foreground"> · {t('settings.language.systemNow', { language: nameOf(browserLocale()) })}</span>
          </span>
        </label>
        {LOCALES.map((l) => (
          <label key={l.id} className={option(chosen === l.id)}>
            <input type="radio" name="ui-locale" className="size-4 accent-[var(--primary)]" checked={chosen === l.id} disabled={busy} onChange={() => void choose(l.id)} />
            <span lang={l.id}>{l.name}</span>
          </label>
        ))}
      </div>
      {error && <ErrorNotice error={error} />}
    </div>
  );
}
