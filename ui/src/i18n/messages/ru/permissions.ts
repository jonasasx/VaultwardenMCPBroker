import type { Dict } from '../../index';

export default {
  'permissions.title': 'Разрешения',
  'permissions.intro':
    'Здесь то, что вы разрешили кнопкой «Разрешать всегда». Для сайта разрешение действует для одного агента, одной записи и одного адреса. После отзыва брокер спросит снова.',
  'permissions.revoked': 'Разрешение отозвано: {agent}, запись «{item}». В следующий раз брокер спросит снова.',
  'permissions.revokedAll': 'Все разрешения отозваны. В следующий раз брокер спросит про каждую запись снова.',
  'permissions.notInLog': 'Не найдено в журнале',
  'permissions.revokeAll': 'Отозвать все',
  'permissions.empty.title': 'Вы пока ничего не разрешали «всегда»',
  'permissions.empty.hint': 'Когда агент попросит доступ к записи и вы выберете «Разрешать всегда», разрешение появится здесь.',
  'permissions.table.aria': 'Разрешения «всегда»',
  'permissions.table.agent': 'Агент',
  'permissions.table.item': 'Запись',
  'permissions.table.scope': 'Адрес или действие',
  'permissions.table.given': 'Когда выдано',
  'permissions.table.lastUsed': 'Последнее использование',
  'permissions.table.actions': 'Действия',
  'permissions.card.given': 'Выдано: {date}',
  'permissions.card.lastUsed': 'Последнее использование: {date}',
  'permissions.revoke': 'Отозвать',
  'permissions.revoking': 'Отзываем…',
  'permissions.revokeAria': 'Отозвать: {agent}, {item}',
  'permissions.dialog.title': 'Отозвать все разрешения?',
  'permissions.dialog.body': 'Брокер забудет все ответы «Разрешать всегда» ({count}). Агентам придётся снова спрашивать у вас про каждую запись.',
} satisfies Dict;
