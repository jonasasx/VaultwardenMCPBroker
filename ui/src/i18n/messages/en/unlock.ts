export default {
  'unlock.submit': 'Unlock',
  'unlock.checking': 'Checking the address…',
  'unlock.wait': 'Wait {seconds} s',

  // Validation and flow messages
  'unlock.validate.passwordEmpty': 'Enter the vault password',
  'unlock.validate.codeEmpty': 'Enter the verification code',
  'unlock.validate.codeDigits': 'The code contains digits only',
  'unlock.codeLimit': 'The code was wrong three times. Enter the vault password again, and the broker will request a new code.',

  // Second step: verification code
  'unlock.twofactor.title': 'Verification code',
  'unlock.twofactor.why': 'The vault asks you to confirm a second time that it is you. This protects your account, not the broker. You do not need to enter the password again.',
  'unlock.twofactor.authenticatorHelp': 'Open the authenticator app on your phone and enter the six-digit code for this vault.',
  'unlock.twofactor.emailHelp': 'The vault will send a code to your email. Click “Send code by email”, then enter it below.',
  'unlock.twofactor.methodLabel': 'Verification method',
  'unlock.twofactor.methodApp': 'Authenticator app',
  'unlock.twofactor.methodEmail': 'Code by email',
  'unlock.twofactor.sendEmail': 'Send code by email',
  'unlock.twofactor.resendEmail': 'Send code again',
  'unlock.twofactor.emailSent': 'Code sent. Check your email.',
  'unlock.twofactor.attempt': 'Attempt {attempt} of {max}.',
  'unlock.twofactor.codeLabel': 'Code',
  'unlock.twofactor.codePlaceholder': '123456',
  'unlock.twofactor.back': 'Back to password',
  'unlock.twofactor.confirm': 'Confirm',

  // Errors with a next step
  'unlock.unsupported.hint': 'What to do: sign in to the vault in a browser, open the account settings, turn on a code from an authenticator app or a code by email, and come back here.',
  'unlock.newDevice.hint': 'What to do: open the email from the vault, confirm the new device, and click “{submit}” again.',

  // Connect mode (setup wizard)
  'unlock.server.label': 'Vault address',
  'unlock.server.hintSuggested': 'The address was suggested by your administrator. If you were given another one, replace it.',
  'unlock.server.hintExample': 'For example, https://vault.example.com',
  'unlock.server.placeholder': 'https://vault.example.com',
  'unlock.server.helpLabel': 'Where do I find it?',
  'unlock.server.help': 'Your administrator gave you the address of the password vault, or it is in the invitation. It usually looks like https://vault.example.com. If you have no address, ask your administrator.',
  'unlock.server.invalid': 'The address is not valid',
  'unlock.server.checkFailed': 'Could not check the address',
  'unlock.server.continueAnyway': 'Continue anyway',
  'unlock.email.label': 'Account email',
  'unlock.email.hint': 'The one you use to sign in to the vault.',
  'unlock.email.placeholder': 'name@example.com',

  // Password step
  'unlock.password.label': 'Vault password',
  'unlock.password.forgotLabel': 'Forgot the password?',
  'unlock.password.forgot': 'The broker does not know the password and cannot recover it. Ask the vault administrator: they can help reset access.',
  'unlock.password.safeLabel': 'Why is it safe to enter the password here?',
  'unlock.password.safe': 'This page is opened by the broker itself on your computer and is not reachable from the network. The password goes only to your vault server and is not stored anywhere: not in the window, not in the log.',

  // Confirmation of a changed server
  'unlock.confirmServer.title': 'The password will be sent to a different address',
  'unlock.confirmServer.confirm': 'Send the password to the new address',
  'unlock.confirmServer.cancel': 'Cancel',
  'unlock.confirmServer.text': 'You are changing the vault address: the vault password will go to “{url}” instead of “{saved}”. Continue only if your administrator gave you this address.',
};
