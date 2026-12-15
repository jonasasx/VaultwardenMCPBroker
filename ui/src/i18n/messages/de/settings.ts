import type { Dict } from '../../index';

export default {
  'settings.title': 'Einstellungen',
  'settings.byAgentNotice': 'Dieses Fenster wurde von einem Agent-Prozess geöffnet, daher kann der Schutz hier nicht geändert werden. Schließen Sie es und öffnen Sie „Vaultwarden MCP Broker“ über das Startmenü.',

  'settings.vault.title': 'Tresor',
  'settings.vault.description': 'Woher der Broker Passwörter und Token für Agents bezieht.',
  'settings.vault.serverLabel': 'Tresor-Adresse',
  'settings.vault.serverHint': 'Zum Beispiel https://vault.example.com',
  'settings.vault.serverHelpLabel': 'Wo finde ich die Tresor-Adresse?',
  'settings.vault.serverHelp': 'Ihr Administrator hat Ihnen die Adresse mitgeteilt, oder sie steht in der Einladung zum Tresor. Wenn Sie sie nicht haben, fragen Sie Ihren Administrator.',
  'settings.vault.emailLabel': 'E-Mail-Adresse des Kontos',
  'settings.vault.lockFirst':
    'Um die Adresse oder die E-Mail-Adresse zu ändern, sperren Sie zuerst den Tresor. Der Broker vergisst dann das Passwort, daher können Agents keine Einträge verwenden, bis Sie es erneut eingeben.',
  'settings.vault.lockNow': 'Jetzt sperren',
  'settings.vault.save': 'Speichern',
  'settings.vault.saved': 'Tresor gespeichert. Um ihn zu verwenden, entsperren Sie ihn auf der Startseite.',
  'settings.vault.locked': 'Der Tresor ist gesperrt. Geben Sie zum Fortfahren Ihr Tresor-Passwort auf der Startseite ein.',
  'settings.vault.changeTitle': 'Ihr Passwort wird an eine andere Adresse gesendet',
  'settings.vault.changeConfirm': 'Adresse ändern',
  'settings.vault.changeBody':
    'Sie ändern die Tresor-Adresse: Ihr Tresor-Passwort wird an „{newServer}“ statt an „{oldServer}“ gesendet. Fahren Sie nur fort, wenn Ihr Administrator Ihnen diese Adresse genannt hat.',

  'settings.protection.title': 'Passwort und Schutz',
  'settings.protection.description': 'Wie lange der Broker nicht nach Ihrem Passwort fragt und wann Agents Ihre Erlaubnis brauchen.',
  'settings.protection.retentionLabel': 'Standard-Speicherdauer des Passworts',
  'settings.protection.askLabel': 'Bei der ersten Verwendung eines Eintrags fragen',
  'settings.protection.askHint':
    'Der Broker fragt Sie, bevor ein Agent einen Eintrag zum ersten Mal verwendet. Bei einer Website, deren Adresse mit der Adresse des Eintrags übereinstimmt, fragt er nicht: Das Passwort geht nur an diese Adresse.',
  'settings.protection.bindLabel': 'An die Adresse des Eintrags binden',
  'settings.protection.bindHint': 'Das Passwort wird nur an die im Eintrag genannte Website gesendet.',
  'settings.protection.idleLabel': 'Bei Inaktivität sperren',
  'settings.protection.idleHint': 'Der Tresor wird gesperrt, wenn Agents die gewählte Zeit lang keine Einträge verwendet haben.',
  'settings.protection.policyInvalid': 'Die Datei mit den Einschränkungen des Administrators ist beschädigt. Vorerst ist nur „Bis zum Neustart des Computers“ verfügbar.',
  'settings.unattended.title': 'Unbeaufsichtigter Modus',
  'settings.unattended.description':
    'Für einen Rechner, auf dem Agenten laufen, ohne dass jemand am Bildschirm sitzt: Agenten erhalten Passwörter und Tokens, ohne Sie zu fragen.',
  'settings.unattended.stateOff': 'Fragen sind an: Sie beantworten jede Anfrage.',
  'settings.unattended.stateOn': 'Der unbeaufsichtigte Modus ist an: Agenten erhalten Geheimnisse, ohne Sie zu fragen.',
  'settings.unattended.endsAt': 'Er endet {time}; danach kommen die Fragen von selbst zurück.',
  'settings.unattended.endsNever': 'Er bleibt an, bis Sie ihn ausschalten.',
  'settings.unattended.risk':
    'Jeder Agent und alles, was ein Agent liest (Webseite, Datei, Nachricht: Prompt Injection), kann alle Geheimnisse im Tresor abrufen. Sie sehen das erst danach im Aktivitätsprotokoll. Es bleibt bestehen: Der Tresor muss entsperrt sein, der Eintrag muss existieren, ein Eintrag mit Adressen geht nur an diese Adressen, und Passwörter bleiben in der Ausgabe, die der Agent sieht, verborgen.',
  'settings.unattended.durationLabel': 'Wie lange',
  'settings.unattended.duration.1h': '1 Stunde',
  'settings.unattended.duration.24h': '24 Stunden',
  'settings.unattended.duration.7d': '7 Tage',
  'settings.unattended.duration.forever': 'Bis ich ihn ausschalte',
  'settings.unattended.turnOn': 'Unbeaufsichtigten Modus einschalten …',
  'settings.unattended.turnOff': 'Fragen wieder einschalten',
  'settings.unattended.turnedOff': 'Die Fragen sind wieder an.',
  'settings.unattended.turnedOn': 'Der unbeaufsichtigte Modus ist an.',

  'settings.signal.title': 'Signal bei neuen Anfragen',
  'settings.signal.description':
    'Wenn das Fenster geschlossen ist, zeigt der Broker selbst eine Windows-Benachrichtigung „Ein Agent wartet auf Ihre Antwort“. Hier legen Sie das Signal fest, solange der Tab des Fensters geöffnet ist.',
  'settings.signal.soundLabel': 'Ton bei einer neuen Anfrage',
  'settings.signal.soundHint': 'Zwei kurze Signaltöne.',
  'settings.signal.notifyLabel': 'Browser-Benachrichtigung',
  'settings.signal.notifyHintDenied': 'Der Browser hat Benachrichtigungen für diese Seite blockiert. Erlauben Sie sie in den Website-Einstellungen.',
  'settings.signal.notifyHint': 'Wird angezeigt, wenn der Tab nicht sichtbar ist. Der Browser fragt nach der Erlaubnis.',
  'settings.signal.unsupported': 'Dieser Browser kann keine Benachrichtigungen anzeigen.',
  'settings.signal.denied': 'Der Browser hat Benachrichtigungen nicht erlaubt. Erlauben Sie sie für diese Seite in den Website-Einstellungen in der Adressleiste und schalten Sie dies dann erneut ein.',

  'settings.agents.title': 'Agents',
  'settings.agents.description': 'Welche Agents auf diesem Computer mit dem Broker verbunden sind.',
  'settings.wrap.title': 'Passworteingabe im Browser des Agents schützen',
  'settings.wrap.description':
    'Wenn ein Agent einen Browser steuert, kann der Broker Passwörter selbst in Seiten eintragen, ohne sie dem Agent zu zeigen. Der Agent übernimmt die Änderung nach einem Neustart.',
  'settings.updates.title': 'Updates',
  'settings.updates.description':
    'Neue Versionen des Brokers sind vom Entwickler signiert, und der Broker installiert keine unsignierte Datei. Standardmäßig meldet er nur, dass eine Version erschienen ist; Sie installieren sie selbst.',
  'settings.updates.policySaved': 'Update-Methode gespeichert.',

  'settings.about.title': 'Info',
  'settings.about.version': 'Version',
  'settings.about.connected': 'Verbundene Agents',
  'settings.about.found': 'Auf diesem Computer gefunden',
  'settings.about.foundNone': 'keine gefunden',
  'settings.about.limit': 'Begrenzung durch den Administrator',
  'settings.about.limitDays': {
    one: 'das Passwort darf höchstens {count} Tag gespeichert werden',
    other: 'das Passwort darf höchstens {count} Tage gespeichert werden',
  },
  'settings.about.limitSession': 'das Passwort wird nur bis zum Neustart des Brokers gespeichert',
  'settings.expert.address': 'Adresse des Fensters: {address}. Das Fenster ist nur von diesem Computer aus erreichbar, und seine Sitzung existiert im Speicher des Tabs.',
  'settings.expert.commands':
    'Das Fenster über die Befehlszeile öffnen: {open}. Status: {status}. Sperren: {lock}.',
  'settings.expert.keyStore':
    'Der Broker speichert nicht das Passwort, sondern einen verschlüsselten Zugriffsschlüssel im geschützten Schlüsselspeicher des Systems. Seine Gültigkeitsdauer wird oben festgelegt.',

  'settings.language.title': 'Sprache',
  'settings.language.description': 'Die Sprache dieses Fensters. Die Auswahl wird im Broker gespeichert, daher verwenden sie auch andere Fenster.',
  'settings.language.group': 'Sprache der Oberfläche',
  'settings.language.system': 'Systemstandard',
  'settings.language.systemNow': 'derzeit {language}',
  'settings.verifyUnavailable':
    'Die Bestätigung durch das System ist eingeschaltet, aber dieser Computer kann Sie nicht an seinem Bildschirm fragen. Änderungen, die den Schutz abschwächen, und Antworten, die einen Agent durchlassen, werden hier daher abgelehnt.',
  'settings.verification.title':
    'Bestätigung durch das Betriebssystem',
  'settings.verification.description':
    'Optionaler strenger Modus. Wenn er eingeschaltet ist, fragt das Betriebssystem Sie auf dem Bildschirm dieses Computers, bevor die gespeicherte Anmeldung den Broker verlässt, bevor ein Schutz abgeschwächt wird und bevor ein Agent durchgelassen wird.',
  'settings.verification.label':
    'Mich auf dem Bildschirm fragen',
  'settings.verification.hint':
    'Standardmäßig aus: Der Broker vertraut der Person, die an diesem Computer angemeldet ist. Das System fragt per PIN, Fingerabdruck oder Kontopasswort.',
  'settings.verification.limits':
    'Das ist ein optionaler zusätzlicher Schutz. Prozesse desselben Benutzers auf diesem Computer können die gespeicherte Anmeldung trotzdem lesen, und solange dieser Modus aus ist, kann auch ein Agent, der unter Ihrem Konto läuft, diese Einstellungen ändern. Auf verwalteten Computern schützen getrennte Benutzer oder Container besser.',
  'settings.verification.pinned':
    'Ihr Administrator verlangt diese Bestätigung, deshalb lässt sie sich hier nicht ausschalten.',
  'settings.verification.turnedOn':
    'Die Bestätigung durch das System ist eingeschaltet.',
  'settings.verification.turnedOff':
    'Die Bestätigung durch das System ist ausgeschaltet.',
} satisfies Dict;
