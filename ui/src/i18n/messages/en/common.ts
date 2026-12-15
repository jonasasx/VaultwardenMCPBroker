export default {
  'common.close': 'Close',
  'common.cancel': 'Cancel',
  'common.retry': 'Retry',
  'common.loading': 'Loading…',
  'common.expertTitle': 'For advanced users',
  'common.password.show': 'Show password',
  'common.password.hide': 'Hide password',
  'common.support.copy': 'Copy details for support',
  'common.support.copied': 'Details copied',
  'common.support.copyFailed': 'Could not copy. Tell your administrator: "{code}".',
  'common.risk.askOnFirstUse.title': 'Turn off the question on first use of an item?',
  'common.risk.askOnFirstUse.text':
    'Right now an agent cannot use an item until you allow it. If you turn the question off, any agent on this computer can use any item from the vault without your knowledge. Turn it off only if you trust every agent that runs here.',
  'common.risk.askOnFirstUse.confirm': 'Turn off anyway',
  'common.risk.bindHost.title': "Turn off binding to the item's address?",
  'common.risk.bindHost.text':
    'Right now the broker gives the password to a network request only for the site listed in the item. If you turn the binding off, an agent can send the password from the item to any address, including one that is not yours. Turn it off only if you understand why you need it.',
  'common.risk.bindHost.confirm': 'Turn off anyway',
  'common.risk.unattended.title': 'Turn on unattended mode?',
  'common.risk.unattended.text':
    'Agents will get any password, token or key from the vault without asking you, and requests will stop appearing. An agent, or anyone who gets text in front of an agent (a web page, a file, a message: prompt injection), can pull every secret the vault holds. You will see it only in the activity log afterwards. The address check of items that have addresses stays on. Turn it on only for a computer where nobody is at the screen to answer.',
  'common.risk.unattended.confirm': 'Turn on unattended mode',
  'common.risk.unattended.keep': 'Keep asking me',
  'common.risk.keep': 'Keep it on',
  'common.risk.updateAuto.title': 'Install updates automatically?',
  'common.risk.updateAuto.text':
    'New versions will be installed without asking you. Whoever signs a release then decides what runs next to your vault. Without this, the broker only tells you that a version is out.',
  'common.risk.verifySystem': 'After you confirm here, the system asks you once more on the screen of this computer (PIN, fingerprint or password).',
  'common.risk.verifyChallenge': 'After you confirm here, a dialog with a code opens on the screen of this computer. You type the code back here.',
  'common.risk.verifyUnavailable': 'This computer cannot ask you on its screen, so the broker will refuse this change.',
  'common.verify.waitingTitle': 'Confirm on this computer',
  'common.verify.waitingText':
    'The system is asking you to confirm. Look at the screen of this computer: it may ask for your PIN, fingerprint or password.',
  'common.verify.codeTitle': 'Enter the code from the dialog',
  'common.verify.codeText':
    'A dialog with a code is open on the screen of this computer. Type the code here to confirm. If you did not start this, close the dialog and do nothing.',
  'common.verify.codeLabel': 'Code from the dialog',
  'common.verify.triesLeft': 'Tries left: {count}.',
  'common.verify.submit': 'Confirm',
  'common.verify.cancelled': 'Not confirmed. Nothing was changed.',
  'common.risk.updateAuto.confirm': 'Install automatically',
  'common.risk.updateAuto.keep': 'Only notify',
  'common.risk.userVerification.title': 'Turn off confirmation by the system?',
  'common.risk.userVerification.text':
    'Right now the operating system asks you on the screen before the saved sign-in leaves the broker, before a protection is weakened and before an agent is let in. If you turn it off, these steps go through without a question, and a process that runs as you can change the protection as well. Turn it off only on a computer where you trust everything that runs under your account.',
  'common.risk.userVerification.confirm': 'Turn off anyway',
};
