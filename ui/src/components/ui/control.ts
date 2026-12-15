// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
//
// The single contract of an "input control": height, font size/family, radius,
// border, shadow, focus ring, disabled: ONE source that Input and
// Select are built from. So they cannot drift apart in height or font (exactly the class of bugs
// that used to be caught by hand). The horizontal paddings belong to each control (Select has room
// for the chevron on the right), everything else is shared.
//
// text-base md:text-sm: 16px on mobile (iOS does not zoom on focus), 14px on desktop:
// one size for the field and the selects on every breakpoint. The height belongs to each control
// (Input/Select: `h-9`; Textarea: `min-h-16`), everything else is shared.
export const CONTROL_BASE =
  "w-full min-w-0 rounded-lg border border-input bg-transparent text-base shadow-xs transition-colors outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 md:text-sm dark:bg-input/30";
