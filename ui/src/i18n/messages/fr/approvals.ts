import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'Demande : {agent}, élément « {item} »',
  'approvals.card.fillNote': 'Le broker saisit lui-même la valeur. L’agent ne la voit jamais.',
  'approvals.card.whatTitle': 'Quoi exactement',
  'approvals.card.expired': 'Le temps est écoulé. L’agent sera refusé.',
  'approvals.card.timeLeftUrgent': 'Il reste {time} : répondez maintenant, sinon l’agent sera refusé',
  'approvals.card.timeLeft': 'Il reste {time}',
  'approvals.card.allowOnce': 'Autoriser une fois',
  'approvals.card.deny': 'Refuser',
  'approvals.card.askedByYou': 'Avez-vous demandé à l’agent de faire cela ? Sinon, choisissez « Refuser ».',
  'approvals.card.allowAlways': 'Toujours autoriser',
  'approvals.card.allowAlwaysFor': 'Toujours autoriser pour {target}',
  'approvals.card.allowAlwaysTitle': 'Uniquement pour cet agent, cet élément et cette adresse',
  'approvals.card.allowAlwaysNote': 'S’applique uniquement à cet agent, cet élément et cette adresse. Vous pouvez la révoquer dans « Autorisations ».',
  'approvals.card.answeredDeny': 'Refusé',
  'approvals.card.answeredAlways': 'Toujours autorisé',
  'approvals.card.answeredOnce': 'Autorisé une fois',
} satisfies Dict;
