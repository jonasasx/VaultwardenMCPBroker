import type { ReactNode } from 'react';

/**
 * «Для опытных»: технические подробности и команды. Только здесь допустимы слова «терминал», «ключ», «MCP» и команды
 * (проверка словаря в e2e пропускает элементы с `data-expert`).
 */
export function ExpertBlock({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <details data-expert="true" className={`rounded-lg border border-border px-3 py-2 text-sm ${className ?? ''}`}>
      <summary className="cursor-pointer py-1 font-medium">Для опытных</summary>
      <div className="mt-2 flex flex-col gap-2 text-muted-foreground">{children}</div>
    </details>
  );
}

export function Cmd({ children }: { children: ReactNode }) {
  return <code className="whitespace-nowrap rounded bg-muted px-1.5 py-0.5 text-[0.9em] text-foreground">{children}</code>;
}
