import type { Dict } from '../../index';

export default {
  'permissions.title': 'Autorisations',
  'permissions.intro':
    'Ce sont les réponses que vous avez données avec « Toujours autoriser ». Pour un site web, une autorisation couvre un agent, un élément et une adresse. Une fois révoquée, le broker redemande.',
  'permissions.revoked': 'Autorisation révoquée : {agent}, élément « {item} ». Le broker redemandera la prochaine fois.',
  'permissions.revokedAll': 'Toutes les autorisations ont été révoquées. Le broker redemandera pour chaque élément la prochaine fois.',
  'permissions.notInLog': 'Introuvable dans le journal',
  'permissions.revokeAll': 'Tout révoquer',
  'permissions.empty.title': 'Vous n’avez encore rien autorisé « toujours »',
  'permissions.empty.hint': 'Lorsqu’un agent demande à utiliser un élément et que vous choisissez « Toujours autoriser », l’autorisation apparaît ici.',
  'permissions.table.aria': 'Autorisations « Toujours autoriser »',
  'permissions.table.agent': 'Agent',
  'permissions.table.item': 'Élément',
  'permissions.table.scope': 'Adresse ou action',
  'permissions.table.given': 'Accordée',
  'permissions.table.lastUsed': 'Dernière utilisation',
  'permissions.table.actions': 'Actions',
  'permissions.card.given': 'Accordée : {date}',
  'permissions.card.lastUsed': 'Dernière utilisation : {date}',
  'permissions.revoke': 'Révoquer',
  'permissions.revoking': 'Révocation…',
  'permissions.revokeAria': 'Révoquer : {agent}, {item}',
  'permissions.dialog.title': 'Révoquer toutes les autorisations ?',
  'permissions.dialog.body': 'Le broker oubliera toutes les réponses « Toujours autoriser » ({count}). Les agents devront vous redemander pour chaque élément.',
} satisfies Dict;
