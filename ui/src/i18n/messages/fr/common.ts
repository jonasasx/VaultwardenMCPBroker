import type { Dict } from '../../index';

export default {
  'common.close': 'Fermer',
  'common.cancel': 'Annuler',
  'common.retry': 'Réessayer',
  'common.loading': 'Chargement…',
  'common.expertTitle': 'Pour les utilisateurs avancés',
  'common.password.show': 'Afficher le mot de passe',
  'common.password.hide': 'Masquer le mot de passe',
  'common.support.copy': 'Copier les détails pour l’assistance',
  'common.support.copied': 'Détails copiés',
  'common.support.copyFailed': 'Impossible de copier. Indiquez à votre administrateur : « {code} ».',
  'common.risk.askOnFirstUse.title': 'Désactiver la question à la première utilisation d’un élément ?',
  'common.risk.askOnFirstUse.text':
    'Pour l’instant, un agent ne peut pas utiliser un élément tant que vous ne l’avez pas autorisé. Si vous désactivez la question, n’importe quel agent de cet ordinateur pourra utiliser n’importe quel élément du coffre à votre insu. Ne la désactivez que si vous faites confiance à tous les agents qui s’exécutent ici.',
  'common.risk.askOnFirstUse.confirm': 'Désactiver malgré tout',
  'common.risk.bindHost.title': 'Désactiver la liaison à l’adresse de l’élément ?',
  'common.risk.bindHost.text':
    'Pour l’instant, le broker ne transmet le mot de passe à une requête réseau que pour le site indiqué dans l’élément. Si vous désactivez la liaison, un agent pourra envoyer le mot de passe de l’élément à n’importe quelle adresse, y compris une adresse qui n’est pas la vôtre. Ne la désactivez que si vous savez pourquoi vous en avez besoin.',
  'common.risk.bindHost.confirm': 'Désactiver malgré tout',
  'common.risk.unattended.title': 'Activer le mode sans surveillance ?',
  'common.risk.unattended.text':
    'Les agents obtiendront n’importe quel mot de passe, jeton ou clé du coffre sans vous demander, et les demandes n’apparaîtront plus. Un agent, ou toute personne qui parvient à placer un texte devant un agent (page web, fichier, message : injection de prompt), peut récupérer tous les secrets du coffre. Vous ne le verrez qu’ensuite dans le journal d’activité. La vérification de l’adresse des éléments qui en ont une reste active. N’activez ce mode que sur un ordinateur où personne n’est devant l’écran pour répondre.',
  'common.risk.unattended.confirm': 'Activer le mode sans surveillance',
  'common.risk.unattended.keep': 'Continuer à demander',
  'common.risk.keep': 'Laisser activé',
  'common.risk.updateAuto.title': 'Installer les mises à jour automatiquement ?',
  'common.risk.updateAuto.text':
    'Les nouvelles versions seront installées sans vous demander. Celui qui signe les versions décide alors de ce qui s’exécute à côté de votre coffre. Sans cela, le broker se contente de vous signaler qu’une version est sortie.',
  'common.risk.verifySystem':
    'Après votre confirmation ici, le système vous demandera encore une fois sur l’écran de cet ordinateur (code PIN, empreinte ou mot de passe).',
  'common.risk.verifyChallenge':
    'Après votre confirmation ici, une boîte de dialogue avec un code s’ouvre sur l’écran de cet ordinateur. Vous saisissez le code ici.',
  'common.risk.verifyUnavailable': 'Cet ordinateur ne peut pas vous interroger sur son écran, le broker refusera donc ce changement.',
  'common.verify.waitingTitle': 'Confirmez sur cet ordinateur',
  'common.verify.waitingText':
    'Le système vous demande de confirmer. Regardez l’écran de cet ordinateur : il peut demander votre code PIN, votre empreinte ou votre mot de passe.',
  'common.verify.codeTitle': 'Saisissez le code de la boîte de dialogue',
  'common.verify.codeText':
    'Une boîte de dialogue avec un code est ouverte sur l’écran de cet ordinateur. Saisissez le code ici pour confirmer. Si vous n’êtes pas à l’origine de cette action, fermez la boîte de dialogue et ne faites rien.',
  'common.verify.codeLabel': 'Code de la boîte de dialogue',
  'common.verify.triesLeft': 'Essais restants : {count}.',
  'common.verify.submit': 'Confirmer',
  'common.verify.cancelled': 'Non confirmé. Rien n’a été modifié.',
  'common.risk.updateAuto.confirm': 'Installer automatiquement',
  'common.risk.updateAuto.keep': 'Seulement prévenir',
  'common.risk.userVerification.title': 'Désactiver la confirmation par le système ?',
  'common.risk.userVerification.text':
    'Actuellement, le système d’exploitation vous interroge sur l’écran avant que la connexion enregistrée ne quitte le broker, avant qu’une protection ne soit affaiblie et avant qu’un agent ne soit autorisé à entrer. Si vous la désactivez, ces étapes passent sans question, et un processus exécuté sous votre compte peut aussi modifier la protection. Ne la désactivez que sur un ordinateur où vous faites confiance à tout ce qui s’exécute sous votre compte.',
  'common.risk.userVerification.confirm': 'Désactiver malgré tout',
} satisfies Dict;
