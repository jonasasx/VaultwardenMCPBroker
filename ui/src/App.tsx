import { useEffect, useState } from 'react';
import { BrowserRouter, Route, Routes, useLocation } from 'react-router-dom';
import { useT } from '@/i18n/runtime';
import { PageSkeleton } from '@/components/Skeleton';
import { ErrorState, Notice } from '@/components/StateViews';
import SiteHeader from '@/components/SiteHeader';
import { GlobalBanners } from '@/components/GlobalBanners';
import { UpdateBanner } from '@/components/UpdateBanner';
import { SessionProblem } from '@/components/SessionProblem';
import { msgUnauthorized, type ApiError } from '@/lib/api';
import { bootstrapSession, type Boot } from '@/lib/session';
import { StatusProvider, useStatus } from '@/lib/StatusContext';
import HomePage from '@/pages/HomePage';
import JournalPage from '@/pages/JournalPage';
import KitPage from '@/pages/KitPage';
import PermissionsPage from '@/pages/PermissionsPage';
import SettingsPage from '@/pages/SettingsPage';
import WizardPage from '@/pages/WizardPage';

export default function App() {
  return (
    <BrowserRouter>
      <Routes>
        {/* the kit showcase does not need the broker */}
        <Route path="/kit" element={<KitShell />} />
        <Route path="*" element={<Window />} />
      </Routes>
    </BrowserRouter>
  );
}

function KitShell() {
  const t = useT();
  useEffect(() => {
    document.title = t('shell.pageTitle');
  }, [t]);
  return (
    <>
      <SiteHeader pending={0} showNav={false} />
      <KitPage />
    </>
  );
}

/** The management window: sign-in by the token from the address, then polling of the state. */
function Window() {
  const t = useT();
  const [boot] = useState<Boot>(() => bootstrapSession());
  const [exchange, setExchange] = useState<{ done: boolean; error: ApiError | null }>({ done: false, error: null });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let alive = true;
    void boot.ready.then((error) => alive && setExchange({ done: true, error }));
    return () => {
      alive = false;
    };
  }, [boot]);

  if (!exchange.done) {
    return (
      <>
        <SiteHeader pending={0} showNav={false} />
        <main className="mx-auto w-full max-w-6xl px-4 py-6 sm:px-6">
          <PageSkeleton label={t('shell.opening')} />
        </main>
      </>
    );
  }
  if (exchange.error) {
    return (
      <>
        <SiteHeader pending={0} showNav={false} />
        <SessionProblem title={t('shell.openFailed')} message={exchange.error.message} />
      </>
    );
  }
  return (
    <StatusProvider key={attempt}>
      <Shell view={boot.view} onRetry={() => setAttempt((n) => n + 1)} />
    </StatusProvider>
  );
}

function Shell({ view, onRetry }: { view: Parameters<typeof HomePage>[0]['view']; onRetry: () => void }) {
  const t = useT();
  const { status, error, loading, unauthorized, refresh } = useStatus();
  const loc = useLocation();
  const wizard = loc.pathname === '/setup';

  if (unauthorized) {
    return (
      <>
        <SiteHeader pending={0} showNav={false} />
        <SessionProblem title={t('shell.outdated')} message={msgUnauthorized()} onRetry={onRetry} />
      </>
    );
  }
  if (!status) {
    return (
      <>
        <SiteHeader pending={0} showNav={false} />
        <main className="mx-auto w-full max-w-6xl px-4 py-6 sm:px-6">
          {loading ? <PageSkeleton /> : <ErrorState message={error?.message ?? t('shell.statusFailed')} onRetry={() => void refresh()} />}
        </main>
      </>
    );
  }
  return (
    <>
      <SiteHeader pending={status.pending_approvals} showNav={!wizard} locked={status.state === 'locked' && status.configured} />
      <GlobalBanners />
      <UpdateBanner />
      {error && (
        <div className="mx-auto w-full max-w-6xl px-4 pt-4 sm:px-6" data-testid="offline-banner">
          <Notice tone="warning">
            {error.message}
            {/[.!?]$/.test(error.message) ? '' : '.'} {t('shell.offlineRetry')}
          </Notice>
        </div>
      )}
      <Routes>
        <Route path="/" element={<HomePage view={view} />} />
        <Route path="/setup" element={<WizardPage />} />
        <Route path="/log" element={<JournalPage />} />
        <Route path="/permissions" element={<PermissionsPage />} />
        <Route path="/settings" element={<SettingsPage />} />
        <Route path="*" element={<HomePage view="status" />} />
      </Routes>
    </>
  );
}
