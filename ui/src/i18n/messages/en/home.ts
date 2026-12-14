export default {
  // Home page
  'home.title': 'Home',
  'home.pending.title': 'Waiting for your decision',
  'home.pending.emptyTitle': 'Nothing is waiting for an answer',
  'home.pending.emptyText': 'When an agent needs an item from the vault, the request appears here and the window opens on its own.',
  'home.recent.title': 'Recent activity',
  'home.recent.viewAll': 'Full log',
  'home.recent.emptyTitle': 'Nothing has happened yet',
  'home.recent.emptyText': 'Agent requests for items and your answers will appear here.',

  // Status card: unlocked
  'home.status.until.date': 'until {date}',
  'home.status.until.restart': 'until the broker restarts',
  'home.status.unlockedTitle': 'Vault unlocked {until}',
  'home.status.unlockedNote': 'Done: the vault is unlocked {until}. After that, the broker will ask for the vault password again.',
  'home.status.agentsOnline': { one: '{count} agent connected', other: '{count} agents connected' },
  'home.status.noAgents': 'no agents connected right now',
  'home.status.lockNow': 'Lock now',
  'home.status.shorten': 'Shorten period',
  'home.status.weakened': 'Protection weakened',
  'home.status.weakenedSentence': '{parts}.',
  'home.status.weakenedNoAsk': 'the broker does not ask you when an agent uses an item for the first time',
  'home.status.weakenedAnyHost': 'a password can be sent to any address, not only the address of the item',
  'home.status.weakenedFix': 'Turn protection on in settings',

  // Status card: locked
  'home.status.restoring': 'Restoring access to the vault…',
  'home.status.needPassword': 'Vault password needed',
  'home.status.lockedLead': 'The vault is locked: agents cannot use items, and their requests are declined.',
  'home.status.restoringDetail': 'The broker is checking the saved sign-in with the server. This takes a few seconds.',
  'home.status.agentStopped': 'An agent stopped',
  'home.status.agentStoppedItem': '{agent} could not get the password for “{item}”: the vault is locked.',
  'home.status.agentStoppedNoItem': '{agent} could not get the password: the vault is locked.',
  'home.status.agentStoppedHint': 'Enter the vault password, then ask the agent to try again.',

  // Dialog: shorten the retention period
  'home.term.title': 'Shorten how long the password is remembered',
  'home.term.current': 'The password is remembered {until}. You can only shorten the period here. To extend it, lock the vault and enter the password again: the new period is chosen there.',
  'home.term.label': 'Remember the password for no longer than (counted from the last time you entered it)',
  'home.term.memoryOnly': 'The password is remembered only until the broker restarts. There is no shorter period.',
  'home.term.lockAndRelogin': 'Lock and enter the password again',
  'home.term.cancel': 'Cancel',
  'home.lockConfirm.title': 'Lock the vault?',
  'home.lockConfirm.confirm': 'Lock',
  'home.lockConfirm.text': 'Agents will not be able to use items until you enter the vault password again. You can choose a new period there too.',

  // Agents list (home, wizard, settings)
  'home.agents.restartHint': 'If an agent was already running, restart it: close it and open it again, then it will see the broker.',
  'home.agents.state.connected': 'Connected',
  'home.agents.state.notConnected': 'Found, not connected',
  'home.agents.state.repair': 'Connection needs repair',
  'home.agents.state.notInstalled': 'Not found',
  'home.agents.state.manual': 'Manual step needed',
  'home.agents.state.unavailable': 'Unavailable',
  'home.agents.foundRestart': 'Found, restart the agent',
  'home.agents.connect': 'Connect',
  'home.agents.repair': 'Repair connection',
  'home.agents.disconnect': 'Disconnect',
  'home.agents.hubNote': 'The state comes from the Agent Hub connection list on this computer. The connection can only be removed in Agent Hub itself.',
  'home.agents.copyConfig': 'Copy configuration',
  'home.agents.copied': 'Copied',
  'home.agents.copyFailed': 'Could not copy. Select the text and copy it by hand.',

  // Protection of the agent's browser
  'home.wrap.emptyTitle': 'No suitable tools found',
  'home.wrap.expertIntro': 'Commands the broker wraps:',
};
