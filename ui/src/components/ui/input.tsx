// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
import * as React from "react"
import { Input as InputPrimitive } from "@base-ui/react/input"

import { cn } from "@/lib/utils"
import { CONTROL_BASE } from "@/components/ui/control"

// Input собран из общего контракта контрола (CONTROL_BASE) — высота/шрифт/радиус едины
// с Select by construction. Своё: горизонтальные отступы, file/placeholder и
// расширенные disabled/aria-invalid состояния.
function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        CONTROL_BASE,
        "h-9 px-3 py-1 file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground placeholder:text-muted-foreground disabled:cursor-not-allowed disabled:bg-input/50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 dark:disabled:bg-input/80 dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40",
        className
      )}
      {...props}
    />
  )
}

export { Input }
