import type { Dict } from '../../index';

export default {
  'permissions.title': 'Permisos',
  'permissions.intro':
    'Estas son las respuestas que diste con «Permitir siempre». Para un sitio web, un permiso abarca un agente, un elemento y una dirección. Después de revocarlo, el broker vuelve a preguntar.',
  'permissions.revoked': 'Permiso revocado: {agent}, elemento «{item}». El broker volverá a preguntar la próxima vez.',
  'permissions.revokedAll': 'Todos los permisos revocados. El broker volverá a preguntar por cada elemento la próxima vez.',
  'permissions.notInLog': 'No se encuentra en el registro',
  'permissions.revokeAll': 'Revocar todos',
  'permissions.empty.title': 'Todavía no has permitido nada «siempre»',
  'permissions.empty.hint': 'Cuando un agente pida usar un elemento y elijas «Permitir siempre», el permiso aparecerá aquí.',
  'permissions.table.aria': 'Permisos «Permitir siempre»',
  'permissions.table.agent': 'Agente',
  'permissions.table.item': 'Elemento',
  'permissions.table.scope': 'Dirección o acción',
  'permissions.table.given': 'Concedido',
  'permissions.table.lastUsed': 'Último uso',
  'permissions.table.actions': 'Acciones',
  'permissions.card.given': 'Concedido: {date}',
  'permissions.card.lastUsed': 'Último uso: {date}',
  'permissions.revoke': 'Revocar',
  'permissions.revoking': 'Revocando…',
  'permissions.revokeAria': 'Revocar: {agent}, {item}',
  'permissions.dialog.title': '¿Revocar todos los permisos?',
  'permissions.dialog.body': 'El broker olvidará todas las respuestas «Permitir siempre» ({count}). Los agentes tendrán que volver a preguntarte por cada elemento.',
} satisfies Dict;
