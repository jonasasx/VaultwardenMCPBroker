import type { ReactNode } from 'react';
import { useT } from '@/i18n/runtime';
import { Button } from '@/components/ui/button';
import { DANGER_BUTTON } from './danger';
import { Dialog, DialogBody, DialogHeader, DialogPopup, DialogTitle } from '@/components/ui/dialog';

/** A confirmation window. The focus is on the safe answer ("Cancel"), Esc closes it. */
export function ConfirmDialog({
  open,
  title,
  children,
  confirmLabel,
  cancelLabel,
  danger,
  busy,
  error,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  children: ReactNode;
  confirmLabel: string;
  cancelLabel?: string;
  danger?: boolean;
  busy?: boolean;
  error?: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const t = useT();
  return (
    <Dialog open={open} onOpenChange={(o: boolean) => !o && !busy && onCancel()}>
      <DialogPopup>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="text-sm leading-relaxed">{children}</div>
          {error && (
            <p role="alert" className="text-sm font-medium text-destructive">
              {error}
            </p>
          )}
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button variant="outline" onClick={onCancel} disabled={busy} autoFocus>
              {cancelLabel ?? t('common.cancel')}
            </Button>
            <Button variant={danger ? 'outline' : 'default'} className={danger ? DANGER_BUTTON : undefined} onClick={onConfirm} disabled={busy}>
              {confirmLabel}
            </Button>
          </div>
        </DialogBody>
      </DialogPopup>
    </Dialog>
  );
}
