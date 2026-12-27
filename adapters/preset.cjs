'use strict';

// Render a Windows preset on stdout. Never read or write a harness profile.
const files = {
  codex: 'codex/hooks.json', claude: 'claude/settings.json',
  antigravity: 'antigravity/hooks.json', gemini: 'gemini/settings.json',
  copilot: 'copilot/sidestep.json'
};
const name = process.argv[2];
const directory = __dirname.replaceAll('\\', '/');
if (!Object.hasOwn(files, name) && name !== 'aider') {
  console.error('Usage: node adapters/preset.cjs codex|claude|antigravity|gemini|copilot|aider');
  process.exitCode = 1;
} else if (!/^[a-z]:\/[a-z0-9 _./()-]+$/i.test(directory)) {
  console.error('Use a stable Windows directory with simple characters, such as C:/Sidestep/adapters.');
  process.exitCode = 1;
} else if (name === 'aider') {
  console.log('aider --notifications --notifications-command \'node "' + directory + '/hook.cjs" aider\'');
} else {
  const json = require('./' + files[name]);
  console.log(JSON.stringify(json, null, 2).replaceAll('C:/Sidestep/adapters/', directory + '/'));
}
