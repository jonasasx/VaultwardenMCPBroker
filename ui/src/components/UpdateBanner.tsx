import { Link, useLocation } from 'react-router-dom';
import { Download } from 'lucide-react';
import { api } from '@/lib/api';
import { useAsync } from '@/lib/hooks';
import { useStatus } from '@/lib/StatusContext';
import { needsBanner } from '@/lib/updates';

/** Плашка на главной: вышла версия, которую брокер сам не поставит (способ «Только сообщать» или обязательное обновление). */
export function UpdateBanner() {
  const { status } = useStatus();
  const loc = useLocation();
  const on = Boolean(status?.capabilities?.updates) && loc.pathname === '/';
  const { data } = useAsync(() => (on ? api.update() : Promise.resolve(null)), [on], on ? 60_000 : undefined);
  if (!on || !data || !needsBanner(data)) return null;
  return (
    <div className="mx-auto w-full max-w-6xl px-4 pt-4 sm:px-6">
      <div role="status" data-testid="update-banner" className="flex flex-col gap-2 rounded-lg border border-info/40 bg-info/10 px-3 py-2 text-sm sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-center gap-3">
          <Download className="size-4 shrink-0" aria-hidden />
          <p>
            <span className="font-semibold">Вышла версия {data.latest}.</span> {data.forced ? 'Она обязательна: ваша версия больше не поддерживается.' : 'Установить её можно в настройках.'}
          </p>
        </div>
        <Link to="/settings" className="touch-target inline-flex min-h-8 shrink-0 items-center justify-center rounded-lg bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground outline-none hover:bg-primary/80">
          Открыть настройки
        </Link>
      </div>
    </div>
  );
}
