import type { Dict } from '../../index';

export default {
  'wizard.title': 'Broker verbinden',
  'wizard.intro': 'Der Broker lässt Agents Passwörter aus Ihrem Tresor verwenden, ohne ihnen die Werte zu zeigen. Die Einrichtung dauert ein paar Minuten.',
  'wizard.stepsLabel': 'Schritte der Einrichtung',
  'wizard.step.vault': 'Tresor und Passwort',
  'wizard.step.agents': 'Agents',
  'wizard.stepAnnounce': 'Schritt {step} von {total}: {name}',

  'wizard.vault.title': 'Am Passwort-Tresor anmelden',
  'wizard.vault.text': 'Geben Sie an, wo Ihre Passwörter gespeichert sind, und geben Sie das Tresor-Passwort ein. Der Broker prüft die Adresse, bevor er das Passwort sendet.',
  'wizard.vault.submit': 'Am Tresor anmelden',

  'wizard.agents.title': 'Agents verbinden',
  'wizard.agents.text': 'Die Agents, die der Broker auf diesem Computer gefunden hat. Ein verbundener Agent kann über den Broker Einträge aus dem Tresor verwenden.',
  'wizard.agents.unlockedDefault': 'Der Tresor ist entsperrt.',
  'wizard.agents.noValues': 'Passwörter werden Agents nie angezeigt: Der Broker trägt sie selbst ein.',

  'wizard.check.title': 'Prüfen, ob alles funktioniert',
  'wizard.check.restart': 'Starten Sie den Agent neu: Schließen Sie ihn und öffnen Sie ihn erneut. Bis zum Neustart weiß er nichts vom Broker.',
  'wizard.check.ask': 'Bitten Sie den Agent, etwas mit einem Passwort aus dem Tresor zu tun, zum Beispiel: „Öffne die Website und melde dich mit meinem Eintrag aus dem Tresor an.“',
  'wizard.check.approve': 'Hier auf der Startseite erscheint eine Anfrage. Prüfen Sie, was der Agent genau tun möchte, und klicken Sie auf „Einmal erlauben“.',
  'wizard.done': 'Zur Startseite',
} satisfies Dict;
