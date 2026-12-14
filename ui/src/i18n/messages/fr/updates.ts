import type { Dict } from '../../index';

export default {
  // Update method
  'updates.policy.label': 'Mode de mise à jour',
  'updates.policy.auto': 'Installer automatiquement',
  'updates.policy.notify': 'Seulement prévenir',
  'updates.policy.off': 'Ne pas vérifier',
  'updates.policy.autoHelp': 'Le broker recherche les mises à jour, télécharge la version signée et l’installe lorsqu’aucune demande d’agent n’attend de réponse.',
  'updates.policy.notifyHelp': 'Le broker recherche les mises à jour et vous les signale. Vous installez vous-même une version avec le bouton « Mettre à jour maintenant ». Les mises à jour obligatoires sont installées automatiquement.',
  'updates.policy.offHelp': 'Le broker ne recherche pas les mises à jour. Vous pouvez vérifier manuellement avec le bouton « Vérifier maintenant ».',

  // State line
  'updates.status.unchecked': 'Aucune vérification n’a encore été effectuée.',
  'updates.status.upToDate': 'Vous avez la dernière version.',
  'updates.status.upToDateChecked': 'Vous avez la dernière version. Vérifié le {date}.',
  'updates.status.available': 'La version {version} est disponible.',
  'updates.status.availableChecked': 'La version {version} est disponible. Vérifié le {date}.',
  'updates.status.availableForced': 'La version {version} est disponible. Elle est obligatoire : votre version n’est plus prise en charge.',
  'updates.status.applying': 'Mise à jour vers la version {version}. Le broker va redémarrer et la fenêtre perdra la connexion pendant quelques secondes.',
  'updates.status.error': 'Impossible de rechercher les mises à jour.',
  'updates.status.errorChecked': 'Impossible de rechercher les mises à jour. Dernière tentative le {date}.',

  // Result of the last update
  'updates.result.applied': '{date} : mise à jour de la version {from} vers la version {to}.',
  'updates.result.rolledBack': '{date} : la mise à jour vers la version {to} a échoué, la version {from} a été rétablie.',
  'updates.result.failed': '{date} : la mise à jour vers la version {to} a échoué.',

  // Settings section
  'updates.currentVersion': 'Version installée',
  'updates.checkNow': 'Vérifier maintenant',
  'updates.updateNow': 'Mettre à jour maintenant',
  'updates.waitApprovals': 'Le bouton devient disponible lorsque vous avez répondu aux demandes des agents.',
  'updates.consent.title': 'Le coffre va se verrouiller',
  'updates.consent.confirm': 'Mettre à jour et verrouiller',
  'updates.consent.text': 'Le mot de passe n’est actuellement conservé que dans la mémoire du broker. Après la mise à jour, le broker redémarre et l’oublie : les agents ne peuvent pas utiliser les éléments tant que vous n’avez pas saisi de nouveau le mot de passe du coffre.',

  // Banner on the home page
  'updates.banner.released': 'La version {version} est disponible.',
  'updates.banner.forced': 'Elle est obligatoire : votre version n’est plus prise en charge.',
  'updates.banner.install': 'Vous pouvez l’installer dans les paramètres.',
  'updates.banner.open': 'Ouvrir les paramètres',
} satisfies Dict;
