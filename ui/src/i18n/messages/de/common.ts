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
  'common.risk.explain': 'Geben Sie zur Bestätigung, dass Sie es sind, den unten angezeigten Code ein. Der Code ist 2 Minuten gültig.',
  'common.risk.stale': 'Der vorherige Code ist abgelaufen oder wurde falsch eingegeben. Es wird ein neuer angezeigt.',
  'common.risk.codeLabel': 'Bestätigungscode',
  'common.risk.enterCode': 'Code eingeben',
  'common.risk.keep': 'Eingeschaltet lassen',
} satisfies Dict;
