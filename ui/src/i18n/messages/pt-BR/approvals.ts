import type { Dict } from '../../index';

export default {
  'approvals.card.ariaLabel': 'Solicitação: {agent}, item “{item}”',
  'approvals.card.fillNote': 'O broker preenche o valor por conta própria. O agente nunca o vê.',
  'approvals.card.whatTitle': 'O que exatamente',
  'approvals.card.expired': 'O tempo acabou. O agente será recusado.',
  'approvals.card.timeLeftUrgent': 'Restam {time}: responda agora ou o agente será recusado',
  'approvals.card.timeLeft': 'Restam {time}',
  'approvals.card.allowOnce': 'Permitir uma vez',
  'approvals.card.deny': 'Negar',
  'approvals.card.askedByYou': 'Foi você quem pediu ao agente para fazer isso? Se não, escolha “Negar”.',
  'approvals.card.allowAlways': 'Permitir sempre',
  'approvals.card.allowAlwaysFor': 'Permitir sempre para {target}',
  'approvals.card.allowAlwaysTitle': 'Somente para este agente, este item e este endereço',
  'approvals.card.allowAlwaysNote': 'Vale apenas para este agente, este item e este endereço. Você pode revogar em “Permissões”.',
  'approvals.card.answeredDeny': 'Negado',
  'approvals.card.answeredAlways': 'Sempre permitido',
  'approvals.card.answeredOnce': 'Permitido uma vez',
} satisfies Dict;
