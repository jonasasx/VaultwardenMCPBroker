// Тексты и правила раздела «Обновления»: чистые функции, без запросов.
import { formatDateTime } from './format';
import type { UpdateInfo, UpdatePolicy, UpdateResult } from './types';

export const POLICY_OPTIONS: { value: UpdatePolicy; label: string }[] = [
  { value: 'auto', label: 'Ставить автоматически' },
  { value: 'notify', label: 'Только сообщать' },
  { value: 'off', label: 'Не проверять' },
];

export const POLICY_HELP: Record<UpdatePolicy, string> = {
  auto: 'Брокер сам проверяет обновления, скачивает подписанную версию и ставит её, когда нет неотвеченных запросов агентов.',
  notify: 'Брокер проверяет обновления и сообщает о них. Ставить версию вы будете сами кнопкой «Обновить сейчас». Обязательные обновления ставятся сами.',
  off: 'Брокер не обращается за обновлениями. Проверить вручную можно кнопкой «Проверить сейчас».',
};

/** Строка состояния под заголовком раздела. */
export function statusLine(u: UpdateInfo): string {
  const when = u.checked_at ? ` Проверено ${formatDateTime(u.checked_at)}.` : '';
  switch (u.state) {
    case 'unchecked':
      return 'Проверка ещё не выполнялась.';
    case 'up_to_date':
      return `Установлена последняя версия.${when}`;
    case 'available':
      return u.forced ? `Доступна версия ${u.latest ?? ''}. Она обязательна: ваша версия больше не поддерживается.` : `Доступна версия ${u.latest ?? ''}.${when}`;
    case 'applying':
      return `Идёт обновление до версии ${u.latest ?? ''}. Брокер перезапустится, окно на несколько секунд потеряет связь.`;
    case 'error':
      return `Не удалось проверить обновления.${when}`;
  }
}

/** Итог последнего обновления одной фразой. */
export function resultLine(r: UpdateResult): string {
  const at = formatDateTime(r.at);
  if (r.outcome === 'applied') return `${at}: обновлено с версии ${r.from} до ${r.to}.`;
  if (r.outcome === 'rolled_back') return `${at}: обновление до версии ${r.to} не удалось, возвращена версия ${r.from}.${r.detail ? ` ${r.detail}` : ''}`;
  return `${at}: обновление до версии ${r.to} не удалось.${r.detail ? ` ${r.detail}` : ''}`;
}

/** Можно ли предложить кнопку «Обновить сейчас». */
export function canApply(u: UpdateInfo): boolean {
  return u.state === 'available' && u.blocked !== 'approvals_pending';
}

/** Нужна ли плашка на главной: версия есть, а брокер сам её не поставит. */
export function needsBanner(u: UpdateInfo | null): boolean {
  return Boolean(u && u.enabled && u.state === 'available' && (u.policy === 'notify' || u.forced));
}
