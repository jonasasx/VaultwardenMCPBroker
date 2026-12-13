import { useEffect, useState } from 'react';
import { Sun, Moon, Monitor } from 'lucide-react';
import { cn } from '../lib/utils';

type ThemeMode = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'theme';

/** Системная тема хранится отсутствием ключа — так совпадает с бутстрап-скриптом в index.html,
 *  который читает localStorage синхронно до первой отрисовки (без flash-of-wrong-theme). */
function loadStoredMode(): ThemeMode {
  const stored = localStorage.getItem(STORAGE_KEY);
  return stored === 'light' || stored === 'dark' ? stored : 'system';
}

function applyMode(mode: ThemeMode) {
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const dark = mode === 'dark' || (mode === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', dark);
}

const OPTIONS: { value: ThemeMode; label: string; icon: typeof Sun }[] = [
  { value: 'light', label: 'Светлая', icon: Sun },
  { value: 'dark', label: 'Тёмная', icon: Moon },
  { value: 'system', label: 'Системная', icon: Monitor },
];

export default function ThemeToggle() {
  const [mode, setMode] = useState<ThemeMode>(loadStoredMode);

  useEffect(() => {
    applyMode(mode);
    if (mode !== 'system') return;
    // Живое переключение, если сменилась системная тема, а вкладка осталась открыта.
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
          title={opt.label}
          aria-label={opt.label}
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
