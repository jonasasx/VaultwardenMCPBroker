// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
import * as React from "react"

import { cn } from "@/lib/utils"
import { CONTROL_BASE } from "@/components/ui/control"

// A multi-line field from the shared control contract (CONTROL_BASE): border/focus/font/
// theme are the same as in Input/Select by construction. Its own: the auto height (`min-h-16`) and
// the vertical paddings.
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
