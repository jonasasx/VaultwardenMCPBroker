import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'Запрос: {agent}, запись «{item}»',
  'approvals.card.fillNote': 'Брокер подставит значение сам, агент его не увидит.',
  'approvals.card.whatTitle': 'Что именно',
  'approvals.card.expired': 'Время вышло, агент получит отказ',
  'approvals.card.timeLeftUrgent': 'Осталось {time}: ответьте сейчас, иначе агент получит отказ',
  'approvals.card.timeLeft': 'Осталось {time}',
  'approvals.card.allowOnce': 'Разрешить один раз',
  'approvals.card.deny': 'Запретить',
  'approvals.card.askedByYou': 'Вы просили агента это сделать? Если нет, нажмите «Запретить».',
  'approvals.card.allowAlways': 'Разрешать всегда',
  'approvals.card.allowAlwaysFor': 'Разрешать всегда для {target}',
  'approvals.card.allowAlwaysTitle': 'Только для этого агента, этой записи и этого адреса',
  'approvals.card.allowAlwaysNote': 'Действует только для этого агента, этой записи и этого адреса. Отозвать можно в разделе «Разрешения».',
  'approvals.card.answeredDeny': 'Запрещено',
  'approvals.card.answeredAlways': 'Разрешено всегда',
  'approvals.card.answeredOnce': 'Разрешено один раз',
} satisfies Dict;
