import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'Keine Verbindung zum Broker auf diesem Computer. Möglicherweise wurde er beendet. Schließen Sie das Fenster und öffnen Sie „Vaultwarden MCP Broker“ über das Startmenü.',
  'errors.timeout': 'Der Broker hat nicht rechtzeitig geantwortet. Versuchen Sie es erneut.',
  'errors.unauthorized': 'Schließen Sie das Fenster und öffnen Sie „Vaultwarden MCP Broker“ über das Startmenü.',
  'errors.badToken':
    'Der Anmeldelink ist abgelaufen: Er gilt eine halbe Minute und nur einmal. Schließen Sie das Fenster und öffnen Sie „Vaultwarden MCP Broker“ über das Startmenü.',
  'errors.generic': 'Das hat nicht geklappt. Versuchen Sie es erneut, und wenn der Fehler bleibt, kopieren Sie unten die Details für den Support.',
  'errors.form.serverRequired': 'Geben Sie die Tresor-Adresse ein',
  'errors.form.serverInvalid': 'Die Serveradresse ist ungültig',
  'errors.form.serverHttps': 'Die Serveradresse muss mit https:// beginnen',
  'errors.form.emailRequired': 'Geben Sie Ihre E-Mail-Adresse ein',
  'errors.form.emailInvalid': 'Die E-Mail-Adresse ist ungültig',
} satisfies Dict;
