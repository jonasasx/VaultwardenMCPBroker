// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
import * as React from "react"

import { cn } from "@/lib/utils"
import { CONTROL_BASE } from "@/components/ui/control"

// Многострочное поле из общего контракта контрола (CONTROL_BASE) — бордер/фокус/шрифт/
// тема едины с Input/Select by construction. Своё: авто-высота (`min-h-16`) и
// вертикальные отступы.
function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        CONTROL_BASE,
        "min-h-16 px-3 py-2 placeholder:text-muted-foreground",
        className,
      )}
      {...props}
    />
  )
}

export { Textarea }
