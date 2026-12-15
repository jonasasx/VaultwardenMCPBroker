import { useId, useState, type ReactNode } from 'react';
import { ChevronDown } from 'lucide-react';
import { cn } from '@/lib/utils';

/** A collapsible hint ("Where do I get this?", "Forgot the password?"): a button with aria-expanded and the text under it. */
export function Hint({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  return (
    <div className={className}>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={id}
        onClick={() => setOpen((v) => !v)}
        className="touch-target inline-flex items-center gap-1 rounded text-sm text-foreground underline underline-offset-4 outline-none hover:no-underline"
      >
        {label}
        <ChevronDown className={cn('size-3.5 transition-transform', open && 'rotate-180')} aria-hidden />
      </button>
      {open && (
        <div id={id} className="mt-1 rounded-lg bg-muted px-3 py-2 text-sm text-foreground">
          {children}
        </div>
      )}
    </div>
  );
}
