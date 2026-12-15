export default {
  'settings.title': 'Settings',
  'settings.byAgentNotice': 'This window was opened by an agent process, so protection cannot be changed here. Close it and open "Vaultwarden MCP Broker" from the Start menu.',

  'settings.vault.title': 'Vault',
  'settings.vault.description': 'Where the broker gets passwords and tokens for agents.',
  'settings.vault.serverLabel': 'Vault address',
  'settings.vault.serverHint': 'For example, https://vault.example.com',
  'settings.vault.serverHelpLabel': 'Where do I find the vault address?',
  'settings.vault.serverHelp': 'Your administrator gave you the address, or it is in the invitation to the vault. If you do not have it, ask your administrator.',
  'settings.vault.emailLabel': 'Account email',
  'settings.vault.lockFirst':
    'To change the address or email, lock the vault first. The broker forgets the password, so agents cannot use items until you enter it again.',
  'settings.vault.lockNow': 'Lock now',
  'settings.vault.save': 'Save',
  'settings.vault.saved': 'Vault saved. To use it, unlock it on the home page.',
  'settings.vault.locked': 'The vault is locked. To continue, enter your vault password on the home page.',
  'settings.vault.changeTitle': 'Your password will be sent to a different address',
  'settings.vault.changeConfirm': 'Change address',
  'settings.vault.changeBody':
    'You are changing the vault address: your vault password will be sent to "{newServer}" instead of "{oldServer}". Continue only if your administrator gave you this address.',

  'settings.protection.title': 'Password and protection',
  'settings.protection.description': 'How long the broker does not ask for your password, and when agents need your permission.',
  'settings.protection.retentionLabel': 'Default password retention',
  'settings.protection.askLabel': 'Ask on first use of an item',
  'settings.protection.askHint':
    'The broker asks you before an agent uses an item for the first time. For a site whose address matches the address of the item, it does not ask: the password goes only to that address.',
  'settings.protection.bindLabel': 'Bind to the address of the item',
  'settings.protection.bindHint': 'The password is sent over the network only to the site named in the item.',
  'settings.protection.idleLabel': 'Lock when idle',
  'settings.protection.idleHint': 'The vault locks if agents have not used any items for the chosen time.',
  'settings.protection.policyInvalid': 'The administrator restrictions file is damaged. For now only "Until I restart the computer" is available.',
  'settings.unattended.title': 'Unattended mode',
  'settings.unattended.description':
    'For a computer that runs agents with nobody at the screen: agents get passwords and tokens without asking you.',
  'settings.unattended.stateOff': 'Questions are on: you answer every request.',
  'settings.unattended.stateOn': 'Unattended mode is on: agents get secrets without asking you.',
  'settings.unattended.endsAt': 'It ends {time}; then questions come back by themselves.',
  'settings.unattended.endsNever': 'It stays on until you turn it off.',
  'settings.unattended.risk':
    'Any agent, and anything an agent reads (a web page, a file, a message: prompt injection), can pull every secret the vault holds. You will see it only in the activity log afterwards. What stays: the vault must be unlocked, an item must exist, an item that has addresses goes only to those addresses, and passwords are still hidden from the output the agent sees.',
  'settings.unattended.durationLabel': 'For how long',
  'settings.unattended.duration.1h': '1 hour',
  'settings.unattended.duration.24h': '24 hours',
  'settings.unattended.duration.7d': '7 days',
  'settings.unattended.duration.forever': 'Until I turn it off',
  'settings.unattended.turnOn': 'Turn on unattended mode…',
  'settings.unattended.turnOff': 'Turn questions back on',
  'settings.unattended.turnedOff': 'Questions are back on.',
  'settings.unattended.turnedOn': 'Unattended mode is on.',

  'settings.signal.title': 'Signal for new requests',
  'settings.signal.description':
    'If the window is closed, the broker shows a Windows notification "An agent is waiting for your answer" by itself. Here you set the signal for while the window tab is open.',
  'settings.signal.soundLabel': 'Sound on a new request',
  'settings.signal.soundHint': 'Two short beeps.',
  'settings.signal.notifyLabel': 'Browser notification',
  'settings.signal.notifyHintDenied': 'The browser blocked notifications for this page. Allow them in the site settings.',
  'settings.signal.notifyHint': 'Shown when the tab is not in view. The browser will ask for permission.',
  'settings.signal.unsupported': 'This browser cannot show notifications.',
  'settings.signal.denied': 'The browser did not allow notifications. Allow them for this page in the site settings in the address bar, then turn this on again.',

  'settings.agents.title': 'Agents',
  'settings.agents.description': 'Which agents on this computer are connected to the broker.',
  'settings.wrap.title': "Protect password entry in the agent's browser",
  'settings.wrap.description':
    'If an agent controls a browser, the broker can fill passwords into pages itself without showing them to the agent. The agent picks up the change after a restart.',
  'settings.updates.title': 'Updates',
  'settings.updates.description':
    'New versions of the broker are signed by the developer, and the broker does not install an unsigned file. By default it only tells you that a version is out; you install it yourself.',
  'settings.updates.policySaved': 'Update method saved.',

  'settings.about.title': 'About',
  'settings.about.version': 'Version',
  'settings.about.connected': 'Agents connected',
  'settings.about.found': 'Found on this computer',
  'settings.about.foundNone': 'none found',
  'settings.about.limit': 'Administrator limit',
  'settings.about.limitDays': {
    one: 'the password can be remembered for no more than {count} day',
    other: 'the password can be remembered for no more than {count} days',
  },
  'settings.about.limitSession': 'the password is remembered only until the broker restarts',
  'settings.expert.address': 'Window address: {address}. The window is available only from this computer, and its session lives in the memory of the tab.',
  'settings.expert.commands':
    'Open the window from the command line: {open}. Status: {status}. Lock: {lock}.',
  'settings.expert.keyStore':
    "The broker stores not the password but an encrypted access key in the system's protected key store. Its lifetime is set above.",

  'settings.language.title': 'Language',
  'settings.language.description': 'The language of this window. The choice is saved in the broker, so other windows use it too.',
  'settings.language.group': 'Interface language',
  'settings.language.system': 'System default',
  'settings.language.systemNow': 'now {language}',
  'settings.verifyUnavailable':
    'Confirmation by the system is on, but this computer cannot ask you on its screen, so changes that weaken the protection and answers that let an agent in are refused here.',
  'settings.verification.title':
    'Confirmation by the operating system',
  'settings.verification.description':
    'Optional strict mode. When it is on, the operating system asks you on the screen of this computer before the saved sign-in leaves the broker, before a protection is weakened and before an agent is let in.',
  'settings.verification.label':
    'Ask me on the screen',
  'settings.verification.hint':
    'Off by default: the broker trusts the person who is signed in to this computer. The system asks with a PIN, a fingerprint or the account password.',
  'settings.verification.limits':
    'This is optional hardening. Processes of the same user on this computer can read the saved sign-in anyway, and while this mode is off, an agent that runs as you can also change these settings. On managed machines, separate users or containers protect better.',
  'settings.verification.pinned':
    'Your administrator requires this confirmation, so it cannot be turned off here.',
  'settings.verification.turnedOn':
    'Confirmation by the system is on.',
  'settings.verification.turnedOff':
    'Confirmation by the system is off.',
};
