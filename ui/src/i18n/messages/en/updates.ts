export default {
  // Update method
  'updates.policy.label': 'How to update',
  'updates.policy.auto': 'Install automatically',
  'updates.policy.notify': 'Only notify',
  'updates.policy.off': 'Do not check',
  'updates.policy.autoHelp':
    'The broker checks for updates, downloads the signed version and installs it by itself when no agent requests are waiting. New code then runs without your confirmation: turn this on only if you trust the release channel.',
  'updates.policy.notifyHelp':
    'The default. The broker checks for updates and tells you about them, and you install a version with one click. A required update is shown too, but never installed without you.',
  'updates.policy.offHelp': 'The broker does not look for updates. You can check manually with the “Check now” button.',

  // State line
  'updates.status.unchecked': 'No check has been made yet.',
  'updates.status.upToDate': 'You have the latest version.',
  'updates.status.upToDateChecked': 'You have the latest version. Checked {date}.',
  'updates.status.available': 'Version {version} is available.',
  'updates.status.availableChecked': 'Version {version} is available. Checked {date}.',
  'updates.status.availableForced': 'Version {version} is available. It is required: your version is no longer supported.',
  'updates.status.applying': 'Updating to version {version}. The broker will restart, and the window will lose connection for a few seconds.',
  'updates.status.error': 'Could not check for updates.',
  'updates.status.errorChecked': 'Could not check for updates. Last attempt {date}.',
  'updates.checking': 'Checking for updates…',
  'updates.downloading': 'Downloading version {version} and verifying its signature…',

  // Result of the last update
  'updates.result.applied': '{date}: updated from version {from} to {to}.',
  'updates.result.rolledBack': '{date}: the update to version {to} failed, version {from} was restored.',
  'updates.result.failed': '{date}: the update to version {to} failed.',

  // Settings section
  'updates.currentVersion': 'Installed version',
  'updates.checkNow': 'Check now',
  'updates.updateNow': 'Update now',
  'updates.waitApprovals': 'The button becomes available when you answer the agent requests.',
  'updates.consent.title': 'The vault will lock',
  'updates.consent.confirm': 'Update and lock',
  'updates.consent.text': 'The password is kept only in the memory of the broker right now. After the update the broker restarts and forgets it: agents cannot use items until you enter the vault password again.',

  // Banner on the home page
  'updates.banner.released': 'Version {version} is out.',
  'updates.banner.forced': 'It is required: your version is no longer supported.',
  'updates.banner.install': 'The broker does not install it by itself.',
  'updates.banner.open': 'Open settings',
  'updates.banner.installNow': 'Install update',
  'updates.banner.installing': 'Installing…',
};
