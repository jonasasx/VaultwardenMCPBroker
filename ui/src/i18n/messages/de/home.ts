import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'Start',
  'home.pending.title': 'Warten auf Ihre Entscheidung',
  'home.pending.emptyTitle': 'Nichts wartet auf eine Antwort',
  'home.pending.emptyText': 'Wenn ein Agent einen Eintrag aus dem Tresor benötigt, erscheint die Anfrage hier und das Fenster öffnet sich von selbst.',
  'home.recent.title': 'Letzte Aktivität',
  'home.recent.viewAll': 'Vollständiges Protokoll',
  'home.recent.emptyTitle': 'Es ist noch nichts passiert',
  'home.recent.emptyText': 'Hier erscheinen die Anfragen der Agents nach Einträgen und Ihre Antworten.',

  // Status card: unlocked
  'home.status.until.date': 'bis {date}',
  'home.status.until.restart': 'bis zum Neustart des Brokers',
  'home.status.unlockedTitle': 'Tresor entsperrt {until}',
  'home.status.unlockedNote': 'Fertig: Der Tresor ist {until} entsperrt. Danach fragt der Broker erneut nach dem Tresor-Passwort.',
  'home.status.agentsOnline': { one: '{count} Agent verbunden', other: '{count} Agents verbunden' },
  'home.status.noAgents': 'derzeit sind keine Agents verbunden',
  'home.status.lockNow': 'Jetzt sperren',
  'home.status.shorten': 'Zeitraum verkürzen',
  'home.status.weakened': 'Schutz abgeschwächt',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'der Broker fragt Sie nicht, wenn ein Agent einen Eintrag zum ersten Mal verwendet',
  'home.status.weakenedAnyHost': 'ein Passwort kann an jede beliebige Adresse gesendet werden, nicht nur an die Adresse des Eintrags',
  'home.status.weakenedFix': 'Schutz in den Einstellungen einschalten',

  // Status card: locked
  'home.status.restoring': 'Der Zugriff auf den Tresor wird wiederhergestellt …',
  'home.status.needPassword': 'Tresor-Passwort erforderlich',
  'home.status.lockedLead': 'Der Tresor ist gesperrt: Agents können keine Einträge verwenden, ihre Anfragen werden abgelehnt.',
  'home.status.restoringDetail': 'Der Broker prüft die gespeicherte Anmeldung beim Server. Das dauert einige Sekunden.',
  'home.status.agentStopped': 'Ein Agent wurde angehalten',
  'home.status.agentStoppedItem': '{agent} konnte das Passwort für „{item}“ nicht abrufen: Der Tresor ist gesperrt.',
  'home.status.agentStoppedNoItem': '{agent} konnte das Passwort nicht abrufen: Der Tresor ist gesperrt.',
  'home.status.agentStoppedHint': 'Geben Sie das Tresor-Passwort ein und bitten Sie den Agent dann, es erneut zu versuchen.',

  // Dialog: shorten the retention period
  'home.term.title': 'Speicherdauer des Passworts verkürzen',
  'home.term.current': 'Das Passwort wird {until} gespeichert. Hier können Sie den Zeitraum nur verkürzen. Um ihn zu verlängern, sperren Sie den Tresor und geben Sie das Passwort erneut ein: Der neue Zeitraum wird dort gewählt.',
  'home.term.label': 'Passwort höchstens so lange speichern (gerechnet ab der letzten Eingabe)',
  'home.term.memoryOnly': 'Das Passwort wird nur bis zum Neustart des Brokers gespeichert. Einen kürzeren Zeitraum gibt es nicht.',
  'home.term.lockAndRelogin': 'Sperren und Passwort erneut eingeben',
  'home.term.cancel': 'Abbrechen',
  'home.lockConfirm.title': 'Tresor sperren?',
  'home.lockConfirm.confirm': 'Sperren',
  'home.lockConfirm.text': 'Agents können keine Einträge verwenden, bis Sie das Tresor-Passwort erneut eingeben. Dort können Sie auch einen neuen Zeitraum wählen.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'Wenn ein Agent bereits lief, starten Sie ihn neu: Schließen Sie ihn und öffnen Sie ihn erneut, dann erkennt er den Broker.',
  'home.agents.state.connected': 'Verbunden',
  'home.agents.state.notConnected': 'Gefunden, nicht verbunden',
  'home.agents.state.repair': 'Verbindung muss repariert werden',
  'home.agents.state.notInstalled': 'Nicht gefunden',
  'home.agents.state.manual': 'Manueller Schritt erforderlich',
  'home.agents.state.unavailable': 'Nicht verfügbar',
  'home.agents.foundRestart': 'Gefunden, Agent neu starten',
  'home.agents.connect': 'Verbinden',
  'home.agents.repair': 'Verbindung reparieren',
  'home.agents.disconnect': 'Trennen',
  'home.agents.hubNote': 'Der Status stammt aus der Verbindungsliste von Agent Hub auf diesem Computer. Die Verbindung kann nur in Agent Hub selbst entfernt werden.',
  'home.agents.copyConfig': 'Konfiguration kopieren',
  'home.agents.copied': 'Kopiert',
  'home.agents.copyFailed': 'Das Kopieren ist fehlgeschlagen. Markieren Sie den Text und kopieren Sie ihn von Hand.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'Keine passenden Werkzeuge gefunden',
  'home.wrap.expertIntro': 'Befehle, die der Broker umhüllt:',
} satisfies Dict;
