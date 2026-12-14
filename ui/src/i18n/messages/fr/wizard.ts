import type { Dict } from '../../index';

export default {
  'wizard.title': 'Connecter le broker',
  'wizard.intro': 'Le broker permet aux agents d’utiliser les mots de passe de votre coffre sans leur en montrer les valeurs. La configuration prend quelques minutes.',
  'wizard.stepsLabel': 'Étapes de la configuration',
  'wizard.step.vault': 'Coffre et mot de passe',
  'wizard.step.agents': 'Agents',
  'wizard.step.requests': 'Demandes',
  'wizard.stepAnnounce': 'Étape {step} sur {total} : {name}',

  'wizard.vault.title': 'Se connecter au coffre de mots de passe',
  'wizard.vault.text': 'Indiquez où sont conservés vos mots de passe et saisissez le mot de passe du coffre. Le broker vérifie l’adresse avant d’envoyer le mot de passe.',
  'wizard.vault.submit': 'Se connecter au coffre',

  'wizard.agents.title': 'Connecter les agents',
  'wizard.agents.text': 'Les agents que le broker a trouvés sur cet ordinateur. Un agent connecté peut utiliser les éléments du coffre par l’intermédiaire du broker.',
  'wizard.agents.unlockedDefault': 'Le coffre est déverrouillé.',
  'wizard.agents.noValues': 'Les mots de passe ne sont jamais montrés aux agents : le broker les saisit lui-même.',
  'wizard.next': 'Continuer',

  'wizard.check.title': 'Vérifier que tout fonctionne',
  'wizard.check.restart': 'Redémarrez l’agent : fermez-le puis rouvrez-le. Tant qu’il n’est pas redémarré, il ne connaît pas le broker.',
  'wizard.check.ask': 'Demandez à l’agent de faire quelque chose avec un mot de passe du coffre, par exemple : « Ouvre le site et connecte-toi avec mon élément du coffre. »',
  'wizard.check.approve': 'Une demande apparaîtra ici, sur la page d’accueil. Vérifiez ce que l’agent veut faire exactement et cliquez sur « Autoriser une fois ».',
  'wizard.requests.title': 'Comment traiter les demandes ?',
  'wizard.requests.text':
    'Quand un agent veut utiliser un mot de passe du coffre, le broker peut vous demander à chaque fois ou tout laisser passer sans demander.',
  'wizard.requests.defaultNotice':
    'Le mode sans surveillance est présélectionné. Choisissez « Me demander pour chaque demande » si vous voulez répondre vous-même aux demandes.',
  'wizard.requests.group': 'Traitement des demandes',
  'wizard.requests.ask': 'Me demander pour chaque demande',
  'wizard.requests.askHint':
    'Vous voyez ce que l’agent veut faire exactement et vous répondez : autoriser une fois, toujours (pour un site) ou refuser. Vous pourrez le modifier plus tard dans les paramètres.',
  'wizard.requests.never': 'Ne jamais me demander',
  'wizard.requests.neverHint':
    'Mode sans surveillance : les agents obtiennent les secrets sans vous demander. Pour un ordinateur où des agents travaillent sans personne devant l’écran. Vous pouvez réactiver les questions à tout moment.',
  'wizard.done': 'Aller à l’accueil',
  'wizard.step.updates': 'Mises à jour',
  'wizard.updates.title': 'Comment gérer les mises à jour ?',
  'wizard.updates.text':
    'Les nouvelles versions du broker sont signées par le développeur. Le broker peut se contenter de signaler qu’une version est sortie, ou l’installer lui-même.',
  'wizard.updates.group': 'Gestion des mises à jour',
  'wizard.updates.notifyHint':
    'La nouvelle version s’affiche sur la page d’accueil et vous l’installez en un clic, quand vous le souhaitez. Recommandé.',
  'wizard.updates.autoHint':
    'Les nouvelles versions sont installées sans vous demander : du code que vous n’avez pas vu s’exécute alors à côté du coffre. N’activez cette option que si vous faites confiance au canal de publication.',
} satisfies Dict;
