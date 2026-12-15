// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
// A switch by the contract of the neighbouring primitives (@base-ui/react + cn); shown on KitPage.
import { Switch as SwitchPrimitive } from "@base-ui/react/switch"

import { cn } from "@/lib/utils"

function Switch({ className, ...props }: SwitchPrimitive.Root.Props) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn(
        "relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border border-transparent bg-input transition-colors outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 data-[checked]:bg-primary data-[disabled]:cursor-not-allowed data-[disabled]:opacity-50",
        className
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className="pointer-events-none block size-5 translate-x-0.5 rounded-full bg-background shadow-sm ring-1 ring-foreground/10 transition-transform data-[checked]:translate-x-[1.375rem]"
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch }
