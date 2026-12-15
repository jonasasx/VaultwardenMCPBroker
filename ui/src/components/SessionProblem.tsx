import { LinkIcon } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import { Cmd, ExpertBlock, withCmd } from './ExpertBlock';
import { Button } from './ui/button';
import { Card, CardContent } from './ui/card';

/**
 * The window cannot work: the session is lost (the tab was refreshed, a long time passed) or the sign-in link expired.
 * There is one next step and it needs no terminal: close the window and open "Vaultwarden MCP Broker" from the Start menu (U-33).
 */
export function SessionProblem({ title, message, onRetry }: { title: string; message: string; onRetry?: () => void }) {
  const t = useT();
  return (
    <main className="mx-auto flex min-h-[60vh] w-full max-w-xl items-center px-4 py-10">
      <Card className="w-full" data-testid="session-problem">
        <CardContent className="flex flex-col items-center gap-4 py-6 text-center">
          <span className="flex size-12 items-center justify-center rounded-full bg-muted text-muted-foreground">
            <LinkIcon className="size-5" aria-hidden />
          </span>
          <h1 className="text-lg font-semibold">{title}</h1>
          <p role="alert" className="max-w-md text-sm">
            {message}
          </p>
          <p className="max-w-md text-sm text-muted-foreground">{t('shell.session.reopenHint')}</p>
          {onRetry && (
            <Button variant="outline" onClick={onRetry}>
              {t('shell.session.retry')}
            </Button>
          )}
          <ExpertBlock className="w-full max-w-md text-left">
            <p>{withCmd(t('shell.session.expertOpen'), <Cmd>vaultwarden-mcp-broker open</Cmd>)}</p>
            <p>{t('shell.session.expertNote')}</p>
          </ExpertBlock>
        </CardContent>
      </Card>
    </main>
  );
}
