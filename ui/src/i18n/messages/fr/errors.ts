import type { Dict } from '../../index';

export default {
  'errors.noConnection': 'Aucune connexion au broker sur cet ordinateur. Il s’est peut-être arrêté. Fermez la fenêtre et ouvrez « Vaultwarden MCP Broker » depuis le menu Démarrer.',
  'errors.timeout': 'Le broker n’a pas répondu à temps. Réessayez.',
  'errors.unauthorized': 'Fermez la fenêtre et ouvrez « Vaultwarden MCP Broker » depuis le menu Démarrer.',
  'errors.badToken':
    'Le lien de connexion a expiré : il ne fonctionne que pendant une demi-minute et une seule fois. Fermez la fenêtre et ouvrez « Vaultwarden MCP Broker » depuis le menu Démarrer.',
  'errors.generic': 'Cela n’a pas fonctionné. Réessayez et, si l’erreur persiste, copiez ci-dessous les détails pour l’assistance.',
  'errors.form.serverRequired': 'Saisissez l’adresse du coffre',
  'errors.form.serverInvalid': 'L’adresse du serveur n’est pas valide',
  'errors.form.serverHttps': 'L’adresse du serveur doit commencer par https://',
  'errors.form.emailRequired': 'Saisissez votre e-mail',
  'errors.form.emailInvalid': 'L’adresse e-mail n’est pas valide',
} satisfies Dict;
