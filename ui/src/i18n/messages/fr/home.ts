import type { Dict } from '../../index';

export default {
  // Home page
  'home.title': 'Accueil',
  'home.pending.title': 'En attente de votre décision',
  'home.pending.emptyTitle': 'Aucune réponse en attente',
  'home.pending.emptyText': 'Lorsqu’un agent a besoin d’un élément du coffre, la demande apparaît ici et la fenêtre s’ouvre d’elle-même.',
  'home.recent.title': 'Activité récente',
  'home.recent.viewAll': 'Journal complet',
  'home.recent.emptyTitle': 'Il ne s’est encore rien passé',
  'home.recent.emptyText': 'Les demandes d’éléments des agents et vos réponses apparaîtront ici.',

  // Status card: unlocked
  'home.status.until.date': 'jusqu’au {date}',
  'home.status.until.restart': 'jusqu’au redémarrage du broker',
  'home.status.unlockedTitle': 'Coffre déverrouillé {until}',
  'home.status.unlockedNote': 'C’est fait : le coffre est déverrouillé {until}. Ensuite, le broker redemandera le mot de passe du coffre.',
  'home.status.agentsOnline': { one: '{count} agent connecté', many: '{count} agents connectés', other: '{count} agents connectés' },
  'home.status.noAgents': 'aucun agent connecté pour le moment',
  'home.status.lockNow': 'Verrouiller maintenant',
  'home.status.shorten': 'Raccourcir la durée',
  'home.status.weakened': 'Protection affaiblie',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'le broker ne vous demande pas votre avis lorsqu’un agent utilise un élément pour la première fois',
  'home.status.weakenedAnyHost': 'un mot de passe peut être envoyé à n’importe quelle adresse, et pas seulement à l’adresse de l’élément',
  'home.status.weakenedFix': 'Activer la protection dans les paramètres',

  // Status card: locked
  'home.status.restoring': 'Rétablissement de l’accès au coffre…',
  'home.status.needPassword': 'Mot de passe du coffre requis',
  'home.status.lockedLead': 'Le coffre est verrouillé : les agents ne peuvent pas utiliser les éléments et leurs demandes sont refusées.',
  'home.status.restoringDetail': 'Le broker vérifie la connexion enregistrée auprès du serveur. Cela prend quelques secondes.',
  'home.status.agentStopped': 'Un agent s’est arrêté',
  'home.status.agentStoppedItem': '{agent} n’a pas pu obtenir le mot de passe de « {item} » : le coffre est verrouillé.',
  'home.status.agentStoppedNoItem': '{agent} n’a pas pu obtenir le mot de passe : le coffre est verrouillé.',
  'home.status.agentStoppedHint': 'Saisissez le mot de passe du coffre, puis demandez à l’agent de réessayer.',

  // Dialog: shorten the retention period
  'home.term.title': 'Raccourcir la durée de mémorisation du mot de passe',
  'home.term.current': 'Le mot de passe est mémorisé {until}. Vous ne pouvez que raccourcir la durée ici. Pour la prolonger, verrouillez le coffre et saisissez de nouveau le mot de passe : la nouvelle durée se choisit à ce moment-là.',
  'home.term.label': 'Mémoriser le mot de passe pendant au plus (à compter de la dernière saisie)',
  'home.term.memoryOnly': 'Le mot de passe n’est mémorisé que jusqu’au redémarrage du broker. Il n’existe pas de durée plus courte.',
  'home.term.lockAndRelogin': 'Verrouiller et saisir de nouveau le mot de passe',
  'home.term.cancel': 'Annuler',
  'home.lockConfirm.title': 'Verrouiller le coffre ?',
  'home.lockConfirm.confirm': 'Verrouiller',
  'home.lockConfirm.text': 'Les agents ne pourront pas utiliser les éléments tant que vous n’aurez pas saisi de nouveau le mot de passe du coffre. Vous pourrez aussi y choisir une nouvelle durée.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'Si un agent était déjà en cours d’exécution, redémarrez-le : fermez-le puis rouvrez-le, il verra alors le broker.',
  'home.agents.state.connected': 'Connecté',
  'home.agents.state.notConnected': 'Trouvé, non connecté',
  'home.agents.state.repair': 'La connexion doit être réparée',
  'home.agents.state.notInstalled': 'Introuvable',
  'home.agents.state.manual': 'Étape manuelle requise',
  'home.agents.state.unavailable': 'Indisponible',
  'home.agents.foundRestart': 'Trouvé, redémarrez l’agent',
  'home.agents.connect': 'Connecter',
  'home.agents.repair': 'Réparer la connexion',
  'home.agents.disconnect': 'Déconnecter',
  'home.agents.hubNote': 'L’état provient de la liste des connexions d’Agent Hub sur cet ordinateur. La connexion ne peut être supprimée que dans Agent Hub lui-même.',
  'home.agents.copyConfig': 'Copier la configuration',
  'home.agents.copied': 'Copié',
  'home.agents.copyFailed': 'Impossible de copier. Sélectionnez le texte et copiez-le à la main.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'Aucun outil adapté trouvé',
  'home.wrap.expertIntro': 'Commandes que le broker encapsule :',
} satisfies Dict;
