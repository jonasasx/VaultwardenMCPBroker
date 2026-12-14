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
  'common.risk.explain': 'Pour confirmer que c’est bien vous, saisissez le code affiché ci-dessous. Le code est valable 2 minutes.',
  'common.risk.stale': 'Le code précédent a expiré ou a été saisi de façon incorrecte. Un nouveau code est affiché.',
  'common.risk.codeLabel': 'Code de confirmation',
  'common.risk.enterCode': 'Saisissez le code',
  'common.risk.keep': 'Laisser activé',
} satisfies Dict;
