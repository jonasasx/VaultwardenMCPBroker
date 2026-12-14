import type { Dict } from '../../index';

export default {
  'unlock.submit': 'Déverrouiller',
  'unlock.checking': 'Vérification de l’adresse…',
  'unlock.wait': 'Patientez {seconds} s',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Saisissez le mot de passe du coffre',
  'unlock.validate.codeEmpty': 'Saisissez le code de vérification',
  'unlock.validate.codeDigits': 'Le code ne contient que des chiffres',
  'unlock.codeLimit': 'Le code a été erroné trois fois. Saisissez de nouveau le mot de passe du coffre : le broker demandera un nouveau code.',

  // Second step: verification code
  'unlock.twofactor.title': 'Code de vérification',
  'unlock.twofactor.why': 'Le coffre vous demande de confirmer une seconde fois que c’est bien vous. Cela protège votre compte, pas le broker. Vous n’avez pas besoin de saisir de nouveau le mot de passe.',
  'unlock.twofactor.authenticatorHelp': 'Ouvrez l’application d’authentification sur votre téléphone et saisissez le code à six chiffres de ce coffre.',
  'unlock.twofactor.emailHelp': 'Le coffre enverra un code à votre adresse e-mail. Cliquez sur « Envoyer le code par e-mail », puis saisissez-le ci-dessous.',
  'unlock.twofactor.methodLabel': 'Méthode de vérification',
  'unlock.twofactor.methodApp': 'Application d’authentification',
  'unlock.twofactor.methodEmail': 'Code par e-mail',
  'unlock.twofactor.sendEmail': 'Envoyer le code par e-mail',
  'unlock.twofactor.resendEmail': 'Renvoyer le code',
  'unlock.twofactor.emailSent': 'Code envoyé. Consultez votre messagerie.',
  'unlock.twofactor.attempt': 'Tentative {attempt} sur {max}.',
  'unlock.twofactor.codeLabel': 'Code',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Retour au mot de passe',
  'unlock.twofactor.confirm': 'Confirmer',

  // Errors with a next step
  'unlock.unsupported.hint': 'Que faire : connectez-vous au coffre dans un navigateur, ouvrez les paramètres du compte, activez un code d’application d’authentification ou un code par e-mail, puis revenez ici.',
  'unlock.newDevice.hint': 'Que faire : ouvrez l’e-mail envoyé par le coffre, confirmez le nouvel appareil, puis cliquez de nouveau sur « {submit} ».',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Adresse du coffre',
  'unlock.server.hintSuggested': 'L’adresse a été proposée par votre administrateur. Si on vous en a communiqué une autre, remplacez-la.',
  'unlock.server.hintExample': 'Par exemple, https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'Où la trouver ?',
  'unlock.server.help': 'Votre administrateur vous a communiqué l’adresse du coffre de mots de passe, ou elle figure dans l’invitation. Elle ressemble généralement à https://vault.example.com. Si vous n’avez pas d’adresse, demandez-la à votre administrateur.',
  'unlock.server.invalid': 'L’adresse n’est pas valide',
  'unlock.server.checkFailed': 'Impossible de vérifier l’adresse',
  'unlock.server.continueAnyway': 'Continuer malgré tout',
  'unlock.email.label': 'E-mail du compte',
  'unlock.email.hint': 'Celui que vous utilisez pour vous connecter au coffre.',
  'unlock.email.placeholder': 'nom@example.com',

  // Password step
  'unlock.password.label': 'Mot de passe du coffre',
  'unlock.password.forgotLabel': 'Mot de passe oublié ?',
  'unlock.password.forgot': 'Le broker ne connaît pas le mot de passe et ne peut pas le récupérer. Contactez l’administrateur du coffre : il peut vous aider à réinitialiser l’accès.',
  'unlock.password.safeLabel': 'Pourquoi est-il sûr de saisir le mot de passe ici ?',
  'unlock.password.safe': 'Cette page est ouverte par le broker lui-même sur votre ordinateur et n’est pas accessible depuis le réseau. Le mot de passe n’est envoyé qu’à votre serveur de coffre et n’est enregistré nulle part : ni dans la fenêtre, ni dans le journal.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'Le mot de passe sera envoyé à une autre adresse',
  'unlock.confirmServer.confirm': 'Envoyer le mot de passe à la nouvelle adresse',
  'unlock.confirmServer.cancel': 'Annuler',
  'unlock.confirmServer.text': 'Vous modifiez l’adresse du coffre : le mot de passe du coffre sera envoyé à « {url} » au lieu de « {saved} ». Ne continuez que si votre administrateur vous a communiqué cette adresse.',
} satisfies Dict;
