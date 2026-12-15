import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'Solicitud: {agent}, elemento «{item}»',
  'approvals.card.fillNote': 'El broker introduce el valor por sí mismo. El agente nunca lo ve.',
  'approvals.card.whatTitle': 'Qué exactamente',
  'approvals.card.expired': 'Se acabó el tiempo. Se rechazará al agente.',
  'approvals.card.timeLeftUrgent': 'Quedan {time}: responde ahora o se rechazará al agente',
  'approvals.card.timeLeft': 'Quedan {time}',
  'approvals.card.allowOnce': 'Permitir una vez',
  'approvals.card.deny': 'Denegar',
  'approvals.card.askedByYou': '¿Le pediste tú al agente que hiciera esto? Si no, elige «Denegar».',
  'approvals.card.allowAlways': 'Permitir siempre',
  'approvals.card.allowAlwaysFor': 'Permitir siempre para {target}',
  'approvals.card.allowAlwaysTitle': 'Solo para este agente, este elemento y esta dirección',
  'approvals.card.allowAlwaysNote': 'Se aplica solo a este agente, este elemento y esta dirección. Puedes revocarlo en «Permisos».',
  'approvals.card.answeredDeny': 'Denegado',
  'approvals.card.answeredAlways': 'Permitido siempre',
  'approvals.card.answeredOnce': 'Permitido una vez',
} satisfies Dict;
