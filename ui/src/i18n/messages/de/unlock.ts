import type { Dict } from '../../index';

export default {
  'unlock.submit': 'Entsperren',
  'unlock.checking': 'Die Adresse wird geprüft …',
  'unlock.wait': 'Noch {seconds} s warten',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Geben Sie das Tresor-Passwort ein',
  'unlock.validate.codeEmpty': 'Geben Sie den Bestätigungscode ein',
  'unlock.validate.codeDigits': 'Der Code besteht nur aus Ziffern',
  'unlock.codeLimit': 'Der Code war dreimal falsch. Geben Sie das Tresor-Passwort erneut ein, dann fordert der Broker einen neuen Code an.',

  // Second step: verification code
  'unlock.twofactor.title': 'Bestätigungscode',
  'unlock.twofactor.why': 'Der Tresor verlangt eine zweite Bestätigung, dass Sie es sind. Das schützt Ihr Konto, nicht den Broker. Das Passwort müssen Sie nicht erneut eingeben.',
  'unlock.twofactor.authenticatorHelp': 'Öffnen Sie die Authenticator-App auf Ihrem Smartphone und geben Sie den sechsstelligen Code für diesen Tresor ein.',
  'unlock.twofactor.emailHelp': 'Der Tresor sendet einen Code an Ihre E-Mail-Adresse. Klicken Sie auf „Code per E-Mail senden“ und geben Sie ihn dann unten ein.',
  'unlock.twofactor.methodLabel': 'Bestätigungsmethode',
  'unlock.twofactor.methodApp': 'Authenticator-App',
  'unlock.twofactor.methodEmail': 'Code per E-Mail',
  'unlock.twofactor.sendEmail': 'Code per E-Mail senden',
  'unlock.twofactor.resendEmail': 'Code erneut senden',
  'unlock.twofactor.emailSent': 'Code gesendet. Prüfen Sie Ihre E-Mails.',
  'unlock.twofactor.attempt': 'Versuch {attempt} von {max}.',
  'unlock.twofactor.codeLabel': 'Code',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Zurück zum Passwort',
  'unlock.twofactor.confirm': 'Bestätigen',

  // Errors with a next step
  'unlock.unsupported.hint': 'Was zu tun ist: Melden Sie sich im Browser am Tresor an, öffnen Sie die Kontoeinstellungen, aktivieren Sie einen Code aus einer Authenticator-App oder einen Code per E-Mail und kehren Sie hierher zurück.',
  'unlock.newDevice.hint': 'Was zu tun ist: Öffnen Sie die E-Mail vom Tresor, bestätigen Sie das neue Gerät und klicken Sie erneut auf „{submit}“.',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Tresor-Adresse',
  'unlock.server.hintSuggested': 'Die Adresse wurde von Ihrem Administrator vorgeschlagen. Wenn Sie eine andere erhalten haben, ersetzen Sie sie.',
  'unlock.server.hintExample': 'Zum Beispiel https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'Wo finde ich sie?',
  'unlock.server.help': 'Ihr Administrator hat Ihnen die Adresse des Passwort-Tresors mitgeteilt, oder sie steht in der Einladung. Sie sieht meist so aus: https://vault.example.com. Wenn Sie keine Adresse haben, fragen Sie Ihren Administrator.',
  'unlock.server.invalid': 'Die Adresse ist ungültig',
  'unlock.server.checkFailed': 'Die Adresse konnte nicht geprüft werden',
  'unlock.server.continueAnyway': 'Trotzdem fortfahren',
  'unlock.email.label': 'E-Mail-Adresse des Kontos',
  'unlock.email.hint': 'Die Adresse, mit der Sie sich am Tresor anmelden.',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': 'Tresor-Passwort',
  'unlock.password.forgotLabel': 'Passwort vergessen?',
  'unlock.password.forgot': 'Der Broker kennt das Passwort nicht und kann es nicht wiederherstellen. Wenden Sie sich an den Administrator des Tresors: Er kann beim Zurücksetzen des Zugangs helfen.',
  'unlock.password.safeLabel': 'Warum ist die Eingabe des Passworts hier sicher?',
  'unlock.password.safe': 'Diese Seite wird vom Broker selbst auf Ihrem Computer geöffnet und ist aus dem Netzwerk nicht erreichbar. Das Passwort geht nur an Ihren Tresor-Server und wird nirgends gespeichert: weder im Fenster noch im Protokoll.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'Das Passwort wird an eine andere Adresse gesendet',
  'unlock.confirmServer.confirm': 'Passwort an die neue Adresse senden',
  'unlock.confirmServer.cancel': 'Abbrechen',
  'unlock.confirmServer.text': 'Sie ändern die Tresor-Adresse: Das Tresor-Passwort geht an „{url}“ statt an „{saved}“. Fahren Sie nur fort, wenn Ihr Administrator Ihnen diese Adresse genannt hat.',
} satisfies Dict;
