import type { ReactNode } from 'react';
import { useT } from '@/i18n/runtime';

/**
 * "For advanced users": technical details and commands. Only here the words "terminal", "key", "MCP" and commands are allowed
 * (the vocabulary check in e2e skips the elements with `data-expert`).
 */
export function ExpertBlock({ children, className }: { children: ReactNode; className?: string }) {
  const t = useT();
  return (
    <details data-expert="true" className={`rounded-lg border border-border px-3 py-2 text-sm ${className ?? ''}`}>
      <summary className="cursor-pointer py-1 font-medium">{t('common.expertTitle')}</summary>
      <div className="mt-2 flex flex-col gap-2 text-muted-foreground">{children}</div>
    </details>
  );
}

export function Cmd({ children }: { children: ReactNode }) {
  return <code className="whitespace-nowrap rounded bg-muted px-1.5 py-0.5 text-[0.9em] text-foreground">{children}</code>;
}

/** Puts a command in the place of `{cmd}` of a translated sentence. */
export function withCmd(template: string, cmd: ReactNode): ReactNode {
  const parts = template.split('{cmd}');
  return parts.flatMap((part, i) => (i === 0 ? [part] : [<span key={i}>{cmd}</span>, part]));
}
