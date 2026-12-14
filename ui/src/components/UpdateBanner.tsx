import { useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router-dom';
import { Download, Loader2 } from 'lucide-react';
import { ErrorNotice } from '@/components/ErrorNotice';
import { Button } from '@/components/ui/button';
import { useT } from '@/i18n/runtime';
import { api, type ApiError } from '@/lib/api';
import { useAction, useAsync } from '@/lib/hooks';
import { useStatus } from '@/lib/StatusContext';
import { needsBanner } from '@/lib/updates';

/**
 * The banner on the home page: a version is out that the broker will not install by itself ("Only notify", the default, or a required update,
 * which is shown and never installed without the user). One click installs it; when the vault key lives in memory only the settings ask for the consent.
 */
export function UpdateBanner() {
  const t = useT();
  const { status } = useStatus();
  const loc = useLocation();
  const nav = useNavigate();
  const on = Boolean(status?.capabilities?.updates) && loc.pathname === '/';
  const { data, reload } = useAsync(() => (on ? api.update() : Promise.resolve(null)), [on], on ? 60_000 : undefined);
  const apply = useAction();
  const [failure, setFailure] = useState<ApiError | null>(null);
  if (!on || !data || !needsBanner(data)) return null;

  async function install() {
    setFailure(null);
    const res = await apply.run(() => api.applyUpdate(false));
    if (!res) return;
    if (res.ok) reload();
    else if (res.error.code === 'consent_required') nav('/settings');
    else setFailure(res.error);
  }

  return (
    <div className="mx-auto w-full max-w-6xl px-4 pt-4 sm:px-6">
      <div role="status" data-testid="update-banner" className="flex flex-col gap-2 rounded-lg border border-info/40 bg-info/10 px-3 py-2 text-sm sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3">
          <Download className="size-4 shrink-0" aria-hidden />
          <p>
            <span className="font-semibold">{t('updates.banner.released', { version: data.latest ?? '' })}</span> {data.forced ? t('updates.banner.forced') : t('updates.banner.install')}
          </p>
        </div>
        <div className="flex shrink-0 flex-wrap gap-2">
          <Button size="sm" onClick={() => void install()} disabled={apply.busy || data.blocked === 'approvals_pending'} data-testid="update-banner-install">
            {apply.busy ? <Loader2 className="size-4 animate-spin" aria-hidden /> : <Download className="size-4" aria-hidden />}
            {apply.busy ? t('updates.banner.installing') : t('updates.banner.installNow')}
          </Button>
          <Link to="/settings" className="touch-target inline-flex min-h-8 shrink-0 items-center justify-center rounded-lg border px-3 py-1.5 text-sm font-medium outline-none hover:bg-muted">
            {t('updates.banner.open')}
          </Link>
        </div>
      </div>
      {failure && (
        <div className="mt-2">
          <ErrorNotice error={failure} compact />
        </div>
      )}
    </div>
  );
}
