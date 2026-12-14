import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from '@/components/ui/select';

export interface Choice {
  value: string;
  label: string;
}

/** A choice from a list (the non-native Select of the kit) with a label for screen readers. */
export function ChoiceSelect({
  id,
  value,
  options,
  onChange,
  ariaLabel,
  disabled,
  className,
}: {
  id?: string;
  value: string;
  options: Choice[];
  onChange: (v: string) => void;
  ariaLabel?: string;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <Select items={options} value={value} onValueChange={(v: string | null) => v !== null && onChange(v)} disabled={disabled}>
      <SelectTrigger id={id} aria-label={ariaLabel} className={className}>
        <SelectValue />
      </SelectTrigger>
      <SelectPopup>
        {options.map((o) => (
          <SelectItem key={o.value} value={o.value}>
            {o.label}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}
