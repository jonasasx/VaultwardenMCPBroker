// UI kit (base-ui, cva, tailwind). Change the contract, not an instance: see docs/ui.md.
//
// Единый контракт «контрола ввода»: высота, размер/семейство шрифта, радиус,
// бордер, тень, focus-ring, disabled — ОДИН источник, из которого собираются Input и
// Select. Так они не могут разъехаться по высоте/шрифту (ровно тот класс багов, что
// ловили вручную). Горизонтальные отступы — за каждым контролом (у Select справа место
// под шеврон), всё остальное общее.
//
// text-base md:text-sm: 16px на мобайле (iOS не зумит при фокусе), 14px на десктопе —
// единый размер у поля и селектов на каждом брейкпоинте. Высота — за каждым контролом
// (Input/Select — `h-9`; Textarea — `min-h-16`), всё остальное общее.
export const CONTROL_BASE =
  "w-full min-w-0 rounded-lg border border-input bg-transparent text-base shadow-xs transition-colors outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 md:text-sm dark:bg-input/30";
