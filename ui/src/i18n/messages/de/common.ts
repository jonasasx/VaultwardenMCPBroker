import type { Dict } from '../../index';

export default {
  'common.close': 'Schließen',
  'common.cancel': 'Abbrechen',
  'common.retry': 'Erneut versuchen',
  'common.loading': 'Wird geladen …',
  'common.expertTitle': 'Für Fortgeschrittene',
  'common.password.show': 'Passwort anzeigen',
  'common.password.hide': 'Passwort verbergen',
  'common.support.copy': 'Details für den Support kopieren',
  'common.support.copied': 'Details kopiert',
  'common.support.copyFailed': 'Das Kopieren ist fehlgeschlagen. Teilen Sie Ihrem Administrator Folgendes mit: „{code}“.',
  'common.risk.askOnFirstUse.title': 'Die Nachfrage bei der ersten Verwendung eines Eintrags ausschalten?',
  'common.risk.askOnFirstUse.text':
    'Derzeit kann ein Agent einen Eintrag erst verwenden, nachdem Sie es erlaubt haben. Wenn Sie die Nachfrage ausschalten, kann jeder Agent auf diesem Computer jeden Eintrag aus dem Tresor ohne Ihr Wissen verwenden. Schalten Sie sie nur aus, wenn Sie jedem Agenten vertrauen, der hier läuft.',
  'common.risk.askOnFirstUse.confirm': 'Trotzdem ausschalten',
  'common.risk.bindHost.title': 'Die Bindung an die Adresse des Eintrags ausschalten?',
  'common.risk.bindHost.text':
    'Derzeit gibt der Broker das Passwort nur an eine Netzwerkanfrage für die im Eintrag angegebene Website weiter. Wenn Sie die Bindung ausschalten, kann ein Agent das Passwort aus dem Eintrag an jede beliebige Adresse senden, auch an eine fremde. Schalten Sie sie nur aus, wenn Sie wissen, wofür Sie das brauchen.',
  'common.risk.bindHost.confirm': 'Trotzdem ausschalten',
  'common.risk.unattended.title': 'Unbeaufsichtigten Modus einschalten?',
  'common.risk.unattended.text':
    'Agenten erhalten jedes Passwort, jeden Token und jeden Schlüssel aus dem Tresor, ohne Sie zu fragen, und Anfragen erscheinen nicht mehr. Ein Agent oder jeder, der einem Agenten Text unterschieben kann (Webseite, Datei, Nachricht: Prompt Injection), kann alle Geheimnisse im Tresor abrufen. Sie sehen das erst danach im Aktivitätsprotokoll. Die Adressprüfung bei Einträgen mit Adresse bleibt aktiv. Schalten Sie den Modus nur an einem Rechner ein, an dem niemand am Bildschirm sitzt, um Anfragen zu beantworten.',
  'common.risk.unattended.confirm': 'Unbeaufsichtigten Modus einschalten',
  'common.risk.unattended.keep': 'Weiter fragen',
  'common.risk.keep': 'Eingeschaltet lassen',
  'common.risk.updateAuto.title': 'Updates automatisch installieren?',
  'common.risk.updateAuto.text':
    'Neue Versionen werden ohne Rückfrage installiert. Wer die Versionen signiert, entscheidet dann, was neben Ihrem Tresor läuft. Ohne dies meldet der Broker nur, dass eine Version erschienen ist.',
  'common.risk.verifySystem':
    'Nach Ihrer Bestätigung hier fragt das System noch einmal am Bildschirm dieses Computers (PIN, Fingerabdruck oder Passwort).',
  'common.risk.verifyChallenge':
    'Nach Ihrer Bestätigung hier öffnet sich auf dem Bildschirm dieses Computers ein Dialog mit einem Code. Den Code geben Sie hier ein.',
  'common.risk.verifyUnavailable': 'Dieser Computer kann Sie nicht an seinem Bildschirm fragen, daher lehnt der Broker diese Änderung ab.',
  'common.verify.waitingTitle': 'An diesem Computer bestätigen',
  'common.verify.waitingText':
    'Das System bittet Sie um Bestätigung. Sehen Sie auf den Bildschirm dieses Computers: Es fragt womöglich nach Ihrer PIN, Ihrem Fingerabdruck oder Ihrem Passwort.',
  'common.verify.codeTitle': 'Code aus dem Dialog eingeben',
  'common.verify.codeText':
    'Auf dem Bildschirm dieses Computers ist ein Dialog mit einem Code geöffnet. Geben Sie den Code hier zur Bestätigung ein. Wenn Sie das nicht ausgelöst haben, schließen Sie den Dialog und tun Sie nichts.',
  'common.verify.codeLabel': 'Code aus dem Dialog',
  'common.verify.triesLeft': 'Verbleibende Versuche: {count}.',
  'common.verify.submit': 'Bestätigen',
  'common.verify.cancelled': 'Nicht bestätigt. Es wurde nichts geändert.',
  'common.risk.updateAuto.confirm': 'Automatisch installieren',
  'common.risk.updateAuto.keep': 'Nur benachrichtigen',
  'common.risk.userVerification.title': 'Bestätigung durch das System ausschalten?',
  'common.risk.userVerification.text':
    'Derzeit fragt das Betriebssystem Sie auf dem Bildschirm, bevor die gespeicherte Anmeldung den Broker verlässt, bevor ein Schutz abgeschwächt wird und bevor ein Agent durchgelassen wird. Wenn Sie das ausschalten, laufen diese Schritte ohne Frage durch, und ein Prozess unter Ihrem Konto kann den Schutz ebenfalls ändern. Schalten Sie es nur auf einem Computer aus, bei dem Sie allem vertrauen, was unter Ihrem Konto läuft.',
  'common.risk.userVerification.confirm': 'Trotzdem ausschalten',
} satisfies Dict;
