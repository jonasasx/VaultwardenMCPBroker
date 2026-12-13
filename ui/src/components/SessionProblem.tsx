import { LinkIcon } from 'lucide-react';
import { Cmd, ExpertBlock } from './ExpertBlock';
import { Button } from './ui/button';
import { Card, CardContent } from './ui/card';

/**
 * Окно не может работать: сессия потеряна (вкладку обновили, прошло много времени) или ссылка для входа устарела.
 * Следующий шаг один и без терминала: закрыть окно и открыть «Vaultwarden MCP Broker» из меню «Пуск» (U-33).
 */
export function SessionProblem({ title, message, onRetry }: { title: string; message: string; onRetry?: () => void }) {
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
          <p className="max-w-md text-sm text-muted-foreground">Окно откроется в браузере и войдёт само, вводить пароль для этого не нужно.</p>
          {onRetry && (
            <Button variant="outline" onClick={onRetry}>
              Проверить ещё раз
            </Button>
          )}
          <ExpertBlock className="w-full max-w-md text-left">
            <p>
              Окно можно открыть командой <Cmd>vaultwarden-mcp-broker open</Cmd>, если брокер установлен и запущен. Сессия окна живёт только в памяти вкладки: после обновления страницы или
              закрытия вкладки её нужно получить заново.
            </p>
          </ExpertBlock>
        </CardContent>
      </Card>
    </main>
  );
}
