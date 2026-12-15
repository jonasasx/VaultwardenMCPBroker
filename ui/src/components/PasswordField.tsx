import { forwardRef, useImperativeHandle, useRef, useState } from 'react';
import { Eye, EyeOff } from 'lucide-react';
import { useT } from '@/i18n/runtime';
import { Input } from '@/components/ui/input';

export interface PasswordFieldHandle {
  /** Reads the value at the moment of sending; the password is not kept in React state. */
  read: () => string;
  /** Clears the field and hides the password again. */
  clear: () => void;
  focus: () => void;
}

/**
 * The vault password field. The value lives only in the field itself (an uncontrolled input), so it does not reach
 * React state, the address or the console. Browser password managers must not fill in someone else's password here:
 * `autocomplete=new-password` and the marks for extensions.
 */
export const PasswordField = forwardRef<
  PasswordFieldHandle,
  { id: string; invalid?: boolean; describedBy?: string; disabled?: boolean; autoFocus?: boolean }
>(function PasswordField({ id, invalid, describedBy, disabled, autoFocus }, ref) {
  const t = useT();
  const input = useRef<HTMLInputElement>(null);
  const [shown, setShown] = useState(false);
  useImperativeHandle(
    ref,
    () => ({
      read: () => input.current?.value ?? '',
      clear: () => {
        if (input.current) input.current.value = '';
        setShown(false);
      },
      focus: () => input.current?.focus(),
    }),
    [],
  );
  return (
    <div className="relative">
      <Input
        ref={input}
        id={id}
        name="vault-master-secret"
        type={shown ? 'text' : 'password'}
        autoComplete="new-password"
        autoCapitalize="off"
        autoCorrect="off"
        spellCheck={false}
        autoFocus={autoFocus}
        disabled={disabled}
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy}
        data-lpignore="true"
        data-1p-ignore="true"
        data-bwignore="true"
        data-form-type="other"
        className="pr-11"
      />
      <button
        type="button"
        onClick={() => setShown((v) => !v)}
        aria-label={shown ? t('common.password.hide') : t('common.password.show')}
        aria-pressed={shown}
        disabled={disabled}
        className="absolute inset-y-0 right-0 flex w-10 items-center justify-center rounded-r-lg text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        {shown ? <EyeOff className="size-4" aria-hidden /> : <Eye className="size-4" aria-hidden />}
      </button>
    </div>
  );
});
