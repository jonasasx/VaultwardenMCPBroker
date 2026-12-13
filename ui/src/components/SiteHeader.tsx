import { Link, NavLink } from 'react-router-dom';
import { KeyRound, Lock } from 'lucide-react';
import { cn } from '@/lib/utils';
import ThemeToggle from './ThemeToggle';

const ITEMS = [
  { to: '/', label: 'Главная', end: true },
  { to: '/log', label: 'Журнал', end: false },
  { to: '/permissions', label: 'Разрешения', end: false },
  { to: '/settings', label: 'Настройки', end: false },
];

/**
 * Шапка: название, постоянный индикатор «Хранилище заблокировано» (U-11), разделы, переключатель темы.
 * На узком окне разделы занимают всю ширину в четыре колонки.
 */
export default function SiteHeader({ pending, showNav = true, locked = false }: { pending: number; showNav?: boolean; locked?: boolean }) {
  return (
    <header className="border-b border-border bg-card">
      <div className="mx-auto flex w-full max-w-6xl flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 pt-3 sm:px-6">
        <div className="flex items-center gap-2 pb-2">
          <span className="flex size-7 items-center justify-center rounded-lg bg-primary text-primary-foreground">
            <KeyRound className="size-4" aria-hidden />
          </span>
          <span className="text-sm font-semibold">Vaultwarden MCP Broker</span>
        </div>
        <div className="flex items-center gap-2 pb-2">
          {locked && (
            <Link
              to="/"
              data-testid="locked-indicator"
              className="touch-target inline-flex items-center gap-1 rounded-full bg-warning px-2.5 py-1 text-sm font-medium text-warning-foreground outline-none"
            >
              <Lock className="size-3.5" aria-hidden />
              Хранилище заблокировано
            </Link>
          )}
          <div className="theme-switch">
            <ThemeToggle />
          </div>
        </div>
        {showNav && (
          <nav aria-label="Разделы" className="-mb-px grid w-full grid-cols-4 gap-0 sm:flex sm:gap-1 sm:overflow-x-auto">
            {ITEMS.map((i) => (
              <NavLink
                key={i.to}
                to={i.to}
                end={i.end}
                className={({ isActive }) =>
                  cn(
                    'flex shrink-0 items-center justify-center gap-1 whitespace-nowrap border-b-2 px-1 py-2 text-sm font-medium outline-none transition-colors sm:justify-start sm:gap-1.5 sm:px-3',
                    isActive ? 'border-primary text-foreground' : 'border-transparent text-muted-foreground hover:text-foreground',
                  )
                }
              >
                {i.label}
                {i.to === '/' && pending > 0 && (
                  <span
                    aria-label={`ждут решения: ${pending}`}
                    className="inline-flex min-w-4 items-center justify-center rounded-full bg-warning px-1 text-[11px] font-semibold text-warning-foreground sm:min-w-5 sm:px-1.5 sm:text-xs"
                  >
                    {pending}
                  </span>
                )}
              </NavLink>
            ))}
          </nav>
        )}
      </div>
    </header>
  );
}
