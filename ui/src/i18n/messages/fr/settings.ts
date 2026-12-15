import type { Dict } from '../../index';

export default {
  'settings.title': 'Paramètres',
  'settings.byAgentNotice': 'Cette fenêtre a été ouverte par un processus d’agent ; la protection ne peut donc pas être modifiée ici. Fermez-la et ouvrez « Vaultwarden MCP Broker » depuis le menu Démarrer.',

  'settings.vault.title': 'Coffre',
  'settings.vault.description': 'L’endroit où le broker récupère les mots de passe et les jetons pour les agents.',
  'settings.vault.serverLabel': 'Adresse du coffre',
  'settings.vault.serverHint': 'Par exemple, https://vault.example.com',
  'settings.vault.serverHelpLabel': 'Où trouver l’adresse du coffre ?',
  'settings.vault.serverHelp': 'Votre administrateur vous a communiqué l’adresse, ou elle figure dans l’invitation au coffre. Si vous ne l’avez pas, demandez-la à votre administrateur.',
  'settings.vault.emailLabel': 'E-mail du compte',
  'settings.vault.lockFirst':
    'Pour modifier l’adresse ou l’e-mail, verrouillez d’abord le coffre. Le broker oublie le mot de passe : les agents ne peuvent donc plus utiliser les éléments tant que vous ne l’avez pas saisi de nouveau.',
  'settings.vault.lockNow': 'Verrouiller maintenant',
  'settings.vault.save': 'Enregistrer',
  'settings.vault.saved': 'Coffre enregistré. Pour l’utiliser, déverrouillez-le sur la page d’accueil.',
  'settings.vault.locked': 'Le coffre est verrouillé. Pour continuer, saisissez le mot de passe du coffre sur la page d’accueil.',
  'settings.vault.changeTitle': 'Votre mot de passe sera envoyé à une autre adresse',
  'settings.vault.changeConfirm': 'Changer l’adresse',
  'settings.vault.changeBody':
    'Vous modifiez l’adresse du coffre : le mot de passe du coffre sera envoyé à « {newServer} » au lieu de « {oldServer} ». Ne continuez que si votre administrateur vous a communiqué cette adresse.',

  'settings.protection.title': 'Mot de passe et protection',
  'settings.protection.description': 'Pendant combien de temps le broker ne vous redemande pas votre mot de passe, et quand les agents ont besoin de votre autorisation.',
  'settings.protection.retentionLabel': 'Durée de mémorisation du mot de passe par défaut',
  'settings.protection.askLabel': 'Demander à la première utilisation d’un élément',
  'settings.protection.askHint':
    'Le broker vous demande votre accord avant qu’un agent utilise un élément pour la première fois. Pour un site dont l’adresse correspond à celle de l’élément, il ne demande pas : le mot de passe n’est envoyé qu’à cette adresse.',
  'settings.protection.bindLabel': 'Lier à l’adresse de l’élément',
  'settings.protection.bindHint': 'Le mot de passe n’est envoyé sur le réseau qu’au site indiqué dans l’élément.',
  'settings.protection.idleLabel': 'Verrouiller en cas d’inactivité',
  'settings.protection.idleHint': 'Le coffre se verrouille si aucun agent n’a utilisé d’élément pendant la durée choisie.',
  'settings.protection.policyInvalid': 'Le fichier des restrictions de l’administrateur est endommagé. Pour l’instant, seule l’option « Jusqu’au redémarrage de l’ordinateur » est disponible.',
  'settings.unattended.title': 'Mode sans surveillance',
  'settings.unattended.description':
    'Pour un ordinateur où des agents travaillent sans personne devant l’écran : les agents obtiennent mots de passe et jetons sans vous demander.',
  'settings.unattended.stateOff': 'Les questions sont activées : vous répondez à chaque demande.',
  'settings.unattended.stateOn': 'Le mode sans surveillance est activé : les agents obtiennent les secrets sans vous demander.',
  'settings.unattended.endsAt': 'Il prend fin {time} ; les questions reviennent ensuite d’elles-mêmes.',
  'settings.unattended.endsNever': 'Il reste activé jusqu’à ce que vous le désactiviez.',
  'settings.unattended.risk':
    'Tout agent, et tout ce qu’un agent lit (page web, fichier, message : injection de prompt), peut récupérer tous les secrets du coffre. Vous ne le verrez qu’ensuite dans le journal d’activité. Ce qui reste en place : le coffre doit être déverrouillé, l’élément doit exister, un élément qui a des adresses n’est envoyé qu’à ces adresses, et les mots de passe restent masqués dans la sortie que voit l’agent.',
  'settings.unattended.durationLabel': 'Pendant combien de temps',
  'settings.unattended.duration.1h': '1 heure',
  'settings.unattended.duration.24h': '24 heures',
  'settings.unattended.duration.7d': '7 jours',
  'settings.unattended.duration.forever': 'Jusqu’à ce que je le désactive',
  'settings.unattended.turnOn': 'Activer le mode sans surveillance…',
  'settings.unattended.turnOff': 'Réactiver les questions',
  'settings.unattended.turnedOff': 'Les questions sont réactivées.',
  'settings.unattended.turnedOn': 'Le mode sans surveillance est activé.',

  'settings.signal.title': 'Signal pour les nouvelles demandes',
  'settings.signal.description':
    'Si la fenêtre est fermée, le broker affiche lui-même une notification Windows « Un agent attend votre réponse ». Ici, vous réglez le signal pour le temps où l’onglet de la fenêtre est ouvert.',
  'settings.signal.soundLabel': 'Son à chaque nouvelle demande',
  'settings.signal.soundHint': 'Deux bips courts.',
  'settings.signal.notifyLabel': 'Notification du navigateur',
  'settings.signal.notifyHintDenied': 'Le navigateur a bloqué les notifications pour cette page. Autorisez-les dans les paramètres du site.',
  'settings.signal.notifyHint': 'Affichée lorsque l’onglet n’est pas visible. Le navigateur demandera l’autorisation.',
  'settings.signal.unsupported': 'Ce navigateur ne peut pas afficher de notifications.',
  'settings.signal.denied': 'Le navigateur n’a pas autorisé les notifications. Autorisez-les pour cette page dans les paramètres du site, dans la barre d’adresse, puis réactivez cette option.',

  'settings.agents.title': 'Agents',
  'settings.agents.description': 'Quels agents de cet ordinateur sont connectés au broker.',
  'settings.wrap.title': 'Protéger la saisie des mots de passe dans le navigateur de l’agent',
  'settings.wrap.description':
    'Si un agent pilote un navigateur, le broker peut saisir lui-même les mots de passe dans les pages sans les montrer à l’agent. L’agent prend en compte la modification après un redémarrage.',
  'settings.updates.title': 'Mises à jour',
  'settings.updates.description':
    'Les nouvelles versions du broker sont signées par le développeur, et le broker n’installe pas un fichier non signé. Par défaut, il se contente de signaler qu’une version est sortie ; vous l’installez vous-même.',
  'settings.updates.policySaved': 'Méthode de mise à jour enregistrée.',

  'settings.about.title': 'À propos',
  'settings.about.version': 'Version',
  'settings.about.connected': 'Agents connectés',
  'settings.about.found': 'Trouvés sur cet ordinateur',
  'settings.about.foundNone': 'aucun trouvé',
  'settings.about.limit': 'Limite de l’administrateur',
  'settings.about.limitDays': {
    one: 'le mot de passe peut être mémorisé pendant {count} jour au maximum',
    many: 'le mot de passe peut être mémorisé pendant {count} jours au maximum',
    other: 'le mot de passe peut être mémorisé pendant {count} jours au maximum',
  },
  'settings.about.limitSession': 'le mot de passe n’est mémorisé que jusqu’au redémarrage du broker',
  'settings.expert.address': 'Adresse de la fenêtre : {address}. La fenêtre n’est accessible que depuis cet ordinateur, et sa session vit dans la mémoire de l’onglet.',
  'settings.expert.commands':
    'Ouvrez la fenêtre depuis la ligne de commande : {open}. État : {status}. Verrouillage : {lock}.',
  'settings.expert.keyStore':
    'Le broker ne conserve pas le mot de passe, mais une clé d’accès chiffrée dans le magasin de clés protégé du système. Sa durée de vie se règle plus haut.',

  'settings.language.title': 'Langue',
  'settings.language.description': 'La langue de cette fenêtre. Le choix est enregistré dans le broker, les autres fenêtres l’utilisent donc aussi.',
  'settings.language.group': 'Langue de l’interface',
  'settings.language.system': 'Langue du système',
  'settings.language.systemNow': 'actuellement {language}',
  'settings.verifyUnavailable':
    'La confirmation par le système est activée, mais cet ordinateur ne peut pas vous interroger sur son écran : les changements qui affaiblissent la protection et les réponses qui laissent entrer un agent sont donc refusés ici.',
  'settings.verification.title':
    'Confirmation par le système d’exploitation',
  'settings.verification.description':
    'Mode strict facultatif. Lorsqu’il est activé, le système d’exploitation vous interroge sur l’écran de cet ordinateur avant que la connexion enregistrée ne quitte le broker, avant qu’une protection ne soit affaiblie et avant qu’un agent ne soit autorisé à entrer.',
  'settings.verification.label':
    'Me demander sur l’écran',
  'settings.verification.hint':
    'Désactivé par défaut : le broker fait confiance à la personne connectée à cet ordinateur. Le système demande un code PIN, une empreinte digitale ou le mot de passe du compte.',
  'settings.verification.limits':
    'Il s’agit d’un renforcement facultatif. Les processus du même utilisateur sur cet ordinateur peuvent de toute façon lire la connexion enregistrée, et tant que ce mode est désactivé, un agent qui s’exécute sous votre compte peut aussi modifier ces réglages. Sur des ordinateurs gérés, des utilisateurs séparés ou des conteneurs protègent mieux.',
  'settings.verification.pinned':
    'Votre administrateur exige cette confirmation : elle ne peut pas être désactivée ici.',
  'settings.verification.turnedOn':
    'La confirmation par le système est activée.',
  'settings.verification.turnedOff':
    'La confirmation par le système est désactivée.',
} satisfies Dict;
