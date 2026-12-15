import type { Dict } from '../../index';

export default {
  'permissions.title': 'Permissões',
  'permissions.intro':
    'Estas são as respostas que você deu com “Permitir sempre”. Para um site, a permissão vale para um agente, um item e um endereço. Depois que você a revoga, o broker pergunta novamente.',
  'permissions.revoked': 'Permissão revogada: {agent}, item “{item}”. O broker perguntará novamente da próxima vez.',
  'permissions.revokedAll': 'Todas as permissões foram revogadas. O broker perguntará sobre cada item novamente da próxima vez.',
  'permissions.notInLog': 'Não encontrado no registro',
  'permissions.revokeAll': 'Revogar todas',
  'permissions.empty.title': 'Você ainda não permitiu nada com “sempre”',
  'permissions.empty.hint': 'Quando um agente pedir para usar um item e você escolher “Permitir sempre”, a permissão aparecerá aqui.',
  'permissions.table.aria': 'Permissões de “Permitir sempre”',
  'permissions.table.agent': 'Agente',
  'permissions.table.item': 'Item',
  'permissions.table.scope': 'Endereço ou ação',
  'permissions.table.given': 'Concedida',
  'permissions.table.lastUsed': 'Último uso',
  'permissions.table.actions': 'Ações',
  'permissions.card.given': 'Concedida: {date}',
  'permissions.card.lastUsed': 'Último uso: {date}',
  'permissions.revoke': 'Revogar',
  'permissions.revoking': 'Revogando…',
  'permissions.revokeAria': 'Revogar: {agent}, {item}',
  'permissions.dialog.title': 'Revogar todas as permissões?',
  'permissions.dialog.body': 'O broker esquecerá todas as respostas “Permitir sempre” ({count}). Os agentes precisarão perguntar a você novamente sobre cada item.',
} satisfies Dict;
