export default {
  'wizard.title': 'Connect the broker',
  'wizard.intro': 'The broker lets agents use passwords from your vault without showing them the values. Setup takes a couple of minutes.',
  'wizard.stepsLabel': 'Setup steps',
  'wizard.step.vault': 'Vault and password',
  'wizard.step.agents': 'Agents',
  'wizard.step.requests': 'Requests',
  'wizard.stepAnnounce': 'Step {step} of {total}: {name}',

  'wizard.vault.title': 'Sign in to the password vault',
  'wizard.vault.text': 'Say where your passwords are kept and enter the vault password. The broker checks the address before sending the password.',
  'wizard.vault.submit': 'Sign in to the vault',

  'wizard.agents.title': 'Connect agents',
  'wizard.agents.text': 'The agents the broker found on this computer. A connected agent can use items from the vault through the broker.',
  'wizard.agents.unlockedDefault': 'The vault is unlocked.',
  'wizard.agents.noValues': 'Passwords are never shown to agents: the broker fills them in itself.',
  'wizard.next': 'Continue',

  'wizard.check.title': 'Check that everything works',
  'wizard.check.restart': 'Restart the agent: close it and open it again. Until it is restarted, it does not know about the broker.',
  'wizard.check.ask': 'Ask the agent to do something with a password from the vault, for example: “Open the site and sign in with my item from the vault.”',
  'wizard.check.approve': 'A request will appear here, on the home page. Check what exactly the agent wants to do and click “Allow once”.',
  'wizard.requests.title': 'How should requests be handled?',
  'wizard.requests.text':
    'When an agent wants to use a password from the vault, the broker can ask you every time or let everything through without asking.',
  'wizard.requests.defaultNotice':
    'Unattended mode is preselected. Choose "Ask me for every request" if you want to answer requests yourself.',
  'wizard.requests.group': 'Handling of requests',
  'wizard.requests.ask': 'Ask me for every request',
  'wizard.requests.askHint':
    'You see what exactly the agent wants to do and answer: allow once, always (for a site) or deny. You can change this later in the settings.',
  'wizard.requests.never': 'Never ask me',
  'wizard.requests.neverHint':
    'Unattended mode: agents get secrets without asking you. For a computer that runs agents with nobody at the screen. You can turn the questions back on at any time.',
  'wizard.done': 'Go to the home page',
};
