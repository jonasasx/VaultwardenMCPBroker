import { useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import type { ApiError } from '@/lib/api';
import { needsSupport, supportDetails } from '@/lib/support';
import { useMaybeStatus } from '@/lib/StatusContext';
import { Button } from './ui/button';

/**
 * An action error. If the user cannot fix it alone (an internal error, no connection), there is a button under the text:
 * "Copy details for support" (U-34): the version, the time, the code and the request, no secrets.
 */
export function ErrorNotice({ error, compact }: { error: Pick<ApiError, 'code' | 'status' | 'message' | 'request'>; compact?: boolean }) {
  const t = useT();
  const status = useMaybeStatus()?.status;
  const [copied, setCopied] = useState(false);
  const [failed, setFailed] = useState(false);
  const support = needsSupport(error);

  async function copy() {
    try {
      await navigator.clipboard.writeText(supportDetails(error, status?.version));
      setCopied(true);
      setFailed(false);
      setTimeout(() => setCopied(false), 2500);
    } catch {
      setFailed(true);
    }
  }

  return (
    <div role="alert" className={compact ? 'flex flex-col gap-1' : 'flex flex-col gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2'}>
      <p className="text-sm font-medium">{error.message}</p>
      {support && (
        <div className="flex flex-wrap items-center gap-2">
          <Button type="button" size="sm" variant="outline" onClick={() => void copy()}>
            {copied ? <Check className="size-3.5" aria-hidden /> : <Copy className="size-3.5" aria-hidden />}
            {copied ? t('common.support.copied') : t('common.support.copy')}
          </Button>
          {failed && <span className="text-sm text-muted-foreground">{t('common.support.copyFailed', { code: error.code })}</span>}
        </div>
      )}
    </div>
  );
}
