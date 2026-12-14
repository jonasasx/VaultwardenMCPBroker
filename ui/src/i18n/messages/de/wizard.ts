import type { Dict } from '../../index';

export default {
  'wizard.title': 'Broker verbinden',
  'wizard.intro': 'Der Broker lässt Agents Passwörter aus Ihrem Tresor verwenden, ohne ihnen die Werte zu zeigen. Die Einrichtung dauert ein paar Minuten.',
  'wizard.stepsLabel': 'Schritte der Einrichtung',
  'wizard.step.vault': 'Tresor und Passwort',
  'wizard.step.agents': 'Agents',
  'wizard.step.requests': 'Anfragen',
  'wizard.stepAnnounce': 'Schritt {step} von {total}: {name}',

  'wizard.vault.title': 'Am Passwort-Tresor anmelden',
  'wizard.vault.text': 'Geben Sie an, wo Ihre Passwörter gespeichert sind, und geben Sie das Tresor-Passwort ein. Der Broker prüft die Adresse, bevor er das Passwort sendet.',
  'wizard.vault.submit': 'Am Tresor anmelden',

  'wizard.agents.title': 'Agents verbinden',
  'wizard.agents.text': 'Die Agents, die der Broker auf diesem Computer gefunden hat. Ein verbundener Agent kann über den Broker Einträge aus dem Tresor verwenden.',
  'wizard.agents.unlockedDefault': 'Der Tresor ist entsperrt.',
  'wizard.agents.noValues': 'Passwörter werden Agents nie angezeigt: Der Broker trägt sie selbst ein.',
  'wizard.next': 'Weiter',

  'wizard.check.title': 'Prüfen, ob alles funktioniert',
  'wizard.check.restart': 'Starten Sie den Agent neu: Schließen Sie ihn und öffnen Sie ihn erneut. Bis zum Neustart weiß er nichts vom Broker.',
  'wizard.check.ask': 'Bitten Sie den Agent, etwas mit einem Passwort aus dem Tresor zu tun, zum Beispiel: „Öffne die Website und melde dich mit meinem Eintrag aus dem Tresor an.“',
  'wizard.check.approve': 'Hier auf der Startseite erscheint eine Anfrage. Prüfen Sie, was der Agent genau tun möchte, und klicken Sie auf „Einmal erlauben“.',
  'wizard.requests.title': 'Wie sollen Anfragen behandelt werden?',
  'wizard.requests.text':
    'Wenn ein Agent ein Passwort aus dem Tresor verwenden will, kann der Broker jedes Mal bei Ihnen nachfragen oder alles ohne Nachfrage durchlassen.',
  'wizard.requests.defaultNotice':
    'Der unbeaufsichtigte Modus ist vorausgewählt. Wählen Sie „Bei jeder Anfrage fragen“, wenn Sie Anfragen selbst beantworten möchten.',
  'wizard.requests.group': 'Umgang mit Anfragen',
  'wizard.requests.ask': 'Bei jeder Anfrage fragen',
  'wizard.requests.askHint':
    'Sie sehen, was der Agent genau tun will, und antworten: einmal erlauben, immer (für eine Website) oder ablehnen. Sie können das später in den Einstellungen ändern.',
  'wizard.requests.never': 'Nie fragen',
  'wizard.requests.neverHint':
    'Unbeaufsichtigter Modus: Agenten erhalten Geheimnisse, ohne Sie zu fragen. Für einen Rechner, auf dem Agenten laufen, ohne dass jemand am Bildschirm sitzt. Sie können die Fragen jederzeit wieder einschalten.',
  'wizard.done': 'Zur Startseite',
  'wizard.step.updates': 'Updates',
  'wizard.updates.title': 'Wie sollen Updates behandelt werden?',
  'wizard.updates.text':
    'Neue Versionen des Brokers sind vom Entwickler signiert. Der Broker kann nur melden, dass eine Version erschienen ist, oder sie selbst installieren.',
  'wizard.updates.group': 'Umgang mit Updates',
  'wizard.updates.notifyHint':
    'Die neue Version wird auf der Startseite angezeigt, und Sie installieren sie mit einem Klick, wann Sie möchten. Empfohlen.',
  'wizard.updates.autoHint':
    'Neue Versionen werden ohne Rückfrage installiert, sodass Code, den Sie nicht gesehen haben, neben dem Tresor läuft. Aktivieren Sie das nur, wenn Sie dem Release-Kanal vertrauen.',
} satisfies Dict;
