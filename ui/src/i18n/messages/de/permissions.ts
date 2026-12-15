import type { Dict } from '../../index';

export default {
  'permissions.title': 'Berechtigungen',
  'permissions.intro':
    'Das sind die Antworten, die Sie mit „Immer erlauben“ gegeben haben. Bei einer Website gilt eine Berechtigung für einen Agent, einen Eintrag und eine Adresse. Nach dem Widerruf fragt der Broker erneut.',
  'permissions.revoked': 'Berechtigung widerrufen: {agent}, Eintrag „{item}“. Der Broker fragt beim nächsten Mal erneut.',
  'permissions.revokedAll': 'Alle Berechtigungen widerrufen. Der Broker fragt beim nächsten Mal wieder bei jedem Eintrag nach.',
  'permissions.notInLog': 'Im Protokoll nicht gefunden',
  'permissions.revokeAll': 'Alle widerrufen',
  'permissions.empty.title': 'Sie haben noch nichts „immer“ erlaubt',
  'permissions.empty.hint': 'Wenn ein Agent darum bittet, einen Eintrag zu verwenden, und Sie „Immer erlauben“ wählen, erscheint die Berechtigung hier.',
  'permissions.table.aria': 'Berechtigungen „Immer erlauben“',
  'permissions.table.agent': 'Agent',
  'permissions.table.item': 'Eintrag',
  'permissions.table.scope': 'Adresse oder Aktion',
  'permissions.table.given': 'Erteilt',
  'permissions.table.lastUsed': 'Zuletzt verwendet',
  'permissions.table.actions': 'Aktionen',
  'permissions.card.given': 'Erteilt: {date}',
  'permissions.card.lastUsed': 'Zuletzt verwendet: {date}',
  'permissions.revoke': 'Widerrufen',
  'permissions.revoking': 'Wird widerrufen …',
  'permissions.revokeAria': 'Widerrufen: {agent}, {item}',
  'permissions.dialog.title': 'Alle Berechtigungen widerrufen?',
  'permissions.dialog.body': 'Der Broker vergisst alle Antworten „Immer erlauben“ ({count}). Agents müssen Sie dann bei jedem Eintrag erneut fragen.',
} satisfies Dict;
