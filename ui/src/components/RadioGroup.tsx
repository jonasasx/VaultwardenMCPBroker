import { useRef, type KeyboardEvent } from 'react';
import { Check } from 'lucide-react';
import { cn } from '@/lib/utils';

export interface RadioOption<T extends string> {
  value: T;
  label: string;
}

/**
 * A choice of one of several ways (U-19, U-37): role=radiogroup, each option has role=radio and aria-checked,
 * only the selected one is in the Tab order, the arrows move between the options (WAI-ARIA), the selected one has a check mark.
 */
export function RadioGroup<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  disabled,
}: {
  options: RadioOption<T>[];
  value: T;
  onChange: (v: T) => void;
  ariaLabel: string;
  disabled?: boolean;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  function onKeyDown(e: KeyboardEvent<HTMLButtonElement>, i: number) {
    const keys: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };
    const step = keys[e.key];
    if (step === undefined) return;
    e.preventDefault();
    const next = (i + step + options.length) % options.length;
    const opt = options[next];
    if (!opt) return;
    onChange(opt.value);
    refs.current[next]?.focus();
  }

  return (
    <div role="radiogroup" aria-label={ariaLabel} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap">
      {options.map((o, i) => {
        const checked = o.value === value;
        return (
          <button
            key={o.value}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role="radio"
            aria-checked={checked}
            tabIndex={checked ? 0 : -1}
            disabled={disabled}
            onClick={() => onChange(o.value)}
            onKeyDown={(e) => onKeyDown(e, i)}
            className={cn(
              'touch-target inline-flex min-h-9 items-center justify-center gap-2 rounded-lg border px-3 py-1.5 text-sm font-medium outline-none transition-colors disabled:opacity-50',
              checked ? 'border-primary bg-primary text-primary-foreground' : 'border-[var(--control-border)] bg-background hover:bg-muted',
            )}
          >
            {checked && <Check className="size-4" aria-hidden />}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}
