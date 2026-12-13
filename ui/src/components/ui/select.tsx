// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
//
// Не нативный <select>: поповер нативного select не следует теме страницы надёжно — Chromium
// рисует список опций светлым фоном независимо от `color-scheme` — ни унаследованный, ни явно
// объявленный на select `color-scheme` не помогает. Base UI Select рисует
// поповер обычным DOM-элементом — тема берётся из тех же CSS-токенов, что и весь остальной UI.
import * as React from "react"
import { Select as SelectPrimitive } from "@base-ui/react/select"
import { Check, ChevronDown } from "lucide-react"

import { cn } from "@/lib/utils"
import { CONTROL_BASE } from "@/components/ui/control"

function Select({ ...props }: SelectPrimitive.Root.Props<any>) {
  return <SelectPrimitive.Root data-slot="select" {...props} />
}

// Поле выбора собрано из того же контракта, что Input (CONTROL_BASE): высота, шрифт и радиус
// у них не расходятся. Шеврон — часть триггера; значение — <SelectValue />.
function SelectTrigger({ className, children, ...props }: SelectPrimitive.Trigger.Props) {
  return (
    <SelectPrimitive.Trigger
      data-slot="select-trigger"
      className={cn(CONTROL_BASE, "flex h-9 w-full items-center justify-between gap-2 px-3 text-left", className)}
      {...props}
    >
      {children}
      <ChevronDown className="size-4 shrink-0 text-muted-foreground" aria-hidden />
    </SelectPrimitive.Trigger>
  )
}

function SelectValue({ className, ...props }: SelectPrimitive.Value.Props) {
  return <SelectPrimitive.Value data-slot="select-value" className={cn("truncate", className)} {...props} />
}

function SelectPopup({ className, children, ...props }: SelectPrimitive.Popup.Props) {
  return (
    <SelectPrimitive.Portal data-slot="select-portal">
      <SelectPrimitive.Positioner data-slot="select-positioner" className="z-50" sideOffset={4}>
        <SelectPrimitive.Popup
          data-slot="select-popup"
          className={cn(
            "min-w-[10rem] rounded-md border border-border bg-card p-1 text-card-foreground shadow-lg transition-[opacity,transform] data-closed:scale-95 data-closed:opacity-0 data-open:scale-100 data-open:opacity-100",
            className
          )}
          {...props}
        >
          {children}
        </SelectPrimitive.Popup>
      </SelectPrimitive.Positioner>
    </SelectPrimitive.Portal>
  )
}

function SelectItem({ className, children, ...props }: SelectPrimitive.Item.Props) {
  return (
    <SelectPrimitive.Item
      data-slot="select-item"
      className={cn(
        "relative flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-none select-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-50",
        className
      )}
      {...props}
    >
      <SelectPrimitive.ItemIndicator className="absolute left-2 flex size-4 items-center justify-center">
        <Check className="size-3.5" />
      </SelectPrimitive.ItemIndicator>
      <SelectPrimitive.ItemText className="pl-5">{children}</SelectPrimitive.ItemText>
    </SelectPrimitive.Item>
  )
}

export { Select, SelectTrigger, SelectValue, SelectPopup, SelectItem, SelectPrimitive }
