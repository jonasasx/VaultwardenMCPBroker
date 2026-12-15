import { useEffect, useState } from 'react';
import { Sun, Moon, Monitor } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import { cn } from '../lib/utils';

type ThemeMode = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'theme';

/** The system theme is stored as the absence of the key: it matches the bootstrap script theme-init.js,
 *  which reads localStorage synchronously before the first paint (no flash of the wrong theme). */
function loadStoredMode(): ThemeMode {
  const stored = localStorage.getItem(STORAGE_KEY);
  return stored === 'light' || stored === 'dark' ? stored : 'system';
}

function applyMode(mode: ThemeMode) {
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const dark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', dark);
}

const OPTIONS = [
  { value: 'light', label: 'shell.theme.light', icon: Sun },
  { value: 'dark', label: 'shell.theme.dark', icon: Moon },
  { value: 'system', label: 'shell.theme.system', icon: Monitor },
] as const satisfies readonly { value: ThemeMode; label: string; icon: typeof Sun }[];

export default function ThemeToggle() {
  const t = useT();
  const [mode, setMode] = useState<ThemeMode>(loadStoredMode);

  useEffect(() => {
    applyMode(mode);
    if (mode !== 'system') return;
    // Live switching when the system theme changed while the tab stayed open.
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => applyMode('system');
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, [mode]);

  function select(next: ThemeMode) {
    setMode(next);
    if (next === 'system') localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, next);
  }

  return (
    <div className="inline-flex gap-0.5 rounded-full bg-secondary p-1">
      {OPTIONS.map((opt) => (
        <button
          key={opt.value}
          type="button"
          title={t(opt.label)}
          aria-label={t(opt.label)}
          onClick={() => select(opt.value)}
          className={cn(
            'flex size-6 items-center justify-center rounded-full transition-colors',
            mode === opt.value ? 'bg-background text-foreground shadow-sm' : 'text-muted-foreground hover:text-foreground',
          )}
        >
          <opt.icon className="size-3.5" />
        </button>
      ))}
    </div>
  );
}
