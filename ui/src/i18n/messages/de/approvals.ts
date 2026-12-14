import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'Anfrage: {agent}, Eintrag „{item}“',
  'approvals.card.fillNote': 'Der Broker trägt den Wert selbst ein. Der Agent sieht ihn nie.',
  'approvals.card.whatTitle': 'Was genau',
  'approvals.card.expired': 'Die Zeit ist abgelaufen. Der Agent wird abgewiesen.',
  'approvals.card.timeLeftUrgent': 'Noch {time}: Antworten Sie jetzt, sonst wird der Agent abgewiesen',
  'approvals.card.timeLeft': 'Noch {time}',
  'approvals.card.allowOnce': 'Einmal erlauben',
  'approvals.card.deny': 'Ablehnen',
  'approvals.card.askedByYou': 'Haben Sie den Agent darum gebeten? Wenn nicht, wählen Sie „Ablehnen“.',
  'approvals.card.allowAlways': 'Immer erlauben',
  'approvals.card.allowAlwaysFor': 'Immer erlauben für {target}',
  'approvals.card.allowAlwaysTitle': 'Nur für diesen Agent, diesen Eintrag und diese Adresse',
  'approvals.card.allowAlwaysNote': 'Gilt nur für diesen Agent, diesen Eintrag und diese Adresse. Sie können die Erlaubnis unter „Berechtigungen“ widerrufen.',
  'approvals.card.answeredDeny': 'Abgelehnt',
  'approvals.card.answeredAlways': 'Immer erlaubt',
  'approvals.card.answeredOnce': 'Einmal erlaubt',
} satisfies Dict;
