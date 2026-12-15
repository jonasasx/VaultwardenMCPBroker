import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'Wie aktualisieren',
  'updates.policy.auto': 'Automatisch installieren',
  'updates.policy.notify': 'Nur benachrichtigen',
  'updates.policy.off': 'Nicht prüfen',
  'updates.policy.autoHelp':
    'Der Broker prüft auf Updates, lädt die signierte Version herunter und installiert sie selbst, wenn keine Anfragen von Agents warten. Neuer Code läuft dann ohne Ihre Bestätigung: Aktivieren Sie das nur, wenn Sie dem Release-Kanal vertrauen.',
  'updates.policy.notifyHelp':
    'Die Standardeinstellung. Der Broker prüft auf Updates und meldet sie, und Sie installieren die Version mit einem Klick. Auch ein erforderliches Update wird nur angezeigt und nie ohne Sie installiert.',
  'updates.policy.offHelp': 'Der Broker sucht nicht nach Updates. Mit der Schaltfläche „Jetzt prüfen“ können Sie manuell suchen.',

  // State line
  'updates.status.unchecked': 'Es wurde noch nicht geprüft.',
  'updates.status.upToDate': 'Sie haben die neueste Version.',
  'updates.status.upToDateChecked': 'Sie haben die neueste Version. Geprüft {date}.',
  'updates.status.available': 'Version {version} ist verfügbar.',
  'updates.status.availableChecked': 'Version {version} ist verfügbar. Geprüft {date}.',
  'updates.status.availableForced': 'Version {version} ist verfügbar. Sie ist erforderlich: Ihre Version wird nicht mehr unterstützt.',
  'updates.status.applying': 'Aktualisierung auf Version {version}. Der Broker startet neu, und die Verbindung zum Fenster ist für einige Sekunden unterbrochen.',
  'updates.status.error': 'Die Suche nach Updates ist fehlgeschlagen.',
  'updates.status.errorChecked': 'Die Suche nach Updates ist fehlgeschlagen. Letzter Versuch {date}.',
  'updates.checking': 'Suche nach Updates …',
  'updates.downloading': 'Version {version} wird heruntergeladen und ihre Signatur geprüft …',

  // Result of the last update
  'updates.result.applied': '{date}: von Version {from} auf {to} aktualisiert.',
  'updates.result.rolledBack': '{date}: Das Update auf Version {to} ist fehlgeschlagen, Version {from} wurde wiederhergestellt.',
  'updates.result.failed': '{date}: Das Update auf Version {to} ist fehlgeschlagen.',

  // Settings section
  'updates.currentVersion': 'Installierte Version',
  'updates.checkNow': 'Jetzt prüfen',
  'updates.updateNow': 'Jetzt aktualisieren',
  'updates.waitApprovals': 'Die Schaltfläche wird verfügbar, sobald Sie die Anfragen der Agents beantwortet haben.',
  'updates.consent.title': 'Der Tresor wird gesperrt',
  'updates.consent.confirm': 'Aktualisieren und sperren',
  'updates.consent.text': 'Das Passwort liegt derzeit nur im Speicher des Brokers. Nach dem Update startet der Broker neu und vergisst es: Agents können keine Einträge verwenden, bis Sie das Tresor-Passwort erneut eingeben.',

  // Banner on the home page
  'updates.banner.released': 'Version {version} ist erschienen.',
  'updates.banner.forced': 'Sie ist erforderlich: Ihre Version wird nicht mehr unterstützt.',
  'updates.banner.install': 'Der Broker installiert sie nicht selbst.',
  'updates.banner.open': 'Einstellungen öffnen',
  'updates.banner.installNow': 'Update installieren',
  'updates.banner.installing': 'Wird installiert …',
} satisfies Dict;
