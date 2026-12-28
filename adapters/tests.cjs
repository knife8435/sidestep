'use strict';

// No real client settings or live Sidestep ports. Every test uses its own port.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
const path = require('node:path');
const fs = require('node:fs');
const { spawn, spawnSync } = require('node:child_process');
const { once } = require('node:events');
const { setTimeout: wait } = require('node:timers/promises');
const { valid } = require('./notify.cjs');
const { createHash } = require('node:crypto');
const home = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'Sidestep adapter '));
test.after(() => fs.rmSync(home, { recursive: true, force: true }));
const env = { ...process.env, HOME: home, USERPROFILE: home, APPDATA: home, LOCALAPPDATA: home,
  TEMP: home, TMP: home, CODEX_HOME: home, CLAUDE_CONFIG_DIR: home, COPILOT_HOME: home };
const shell = process.platform === 'win32'
  ? path.join(process.env.ProgramFiles || 'C:/Program Files', 'Git/bin/sh.exe') : '/bin/sh';
const hasCurl = fs.existsSync(shell) &&
  spawnSync(shell, ['-c', 'curl -q --version'], { windowsHide: true, env }).status === 0;
const input = '{"prompt":"ignored","tool_input":{"text":"private"}}\n';

async function run(port, args, stdin = input, command = process.execPath, output = '') {
  const child = spawn(command, args, {
    cwd: __dirname, env: { ...env, SIDESTEP_PORT: String(port) },
    windowsHide: true, timeout: 2500
  });
  let out = '', err = '';
  child.stdout.on('data', b => { out += b; });
  child.stderr.on('data', b => { err += b; });
  child.stdin.on('error', e => { if (e.code !== 'EPIPE') throw e; });
  child.stdin.end(stdin);
  const [code, signal] = await once(child, 'close');
  assert.equal(code, 0, args.join(' ') + ' ' + (signal || err));
  assert.equal(err, '');
  if (args[0] !== 'mcp.cjs') assert.equal(out, output);
  return out;
}

async function inbox(t, hold = false) {
  const packets = [];
  const server = http.createServer((req, res) => {
    let body = '';
    req.setEncoding('utf8');
    req.on('data', chunk => { body += chunk; });
    req.on('end', () => {
      packets.push({ req, body });
      if (!hold) res.end('{"ok":true}');
    });
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => { server.close(); server.closeAllConnections(); });
  return {
    port: server.address().port,
    close: () => new Promise(resolve => server.close(resolve)),
    async expect(events) {
      for (let i = 0; packets.length < events.length && i < 100; i++) await wait(15);
      assert.equal(packets.length, events.length, 'Local POST count. Check access to loopback sockets.');
      packets.forEach(({ req, body }, i) => {
        assert.equal(req.method, 'POST');
        assert.equal(req.url, '/state');
        assert.equal(req.headers['content-type'], 'application/json');
        assert.equal(Number(req.headers['content-length']), Buffer.byteLength(body));
        assert.deepEqual(JSON.parse(body), events[i]);
      });
    }
  };
}

// Synthetic provider payloads include details that must never reach the pet.
const id = 'client/session/123';
const tool = { tool_name: 'Bash', tool_input: { command: 'private' }, tool_use_id: 'call1' };
const stop = { stop_hook_active: false, last_assistant_message: 'private' };
const common = [
  ['UserPromptSubmit', { prompt: 'private' }, 'start'],
  ['PreToolUse', tool, 'tool'],
  ['PostToolUse', { ...tool, tool_response: 'private' }, 'review'],
  ['PermissionRequest', { tool_name: 'Bash', tool_input: tool.tool_input }, 'approval'],
  ['Stop', stop, 'done']
];
const agTool = { stepIdx: 1, toolCall: { id: 'call', name: 'view_file', args: { path: 'private' } } };
const agStop = { executionNum: 1, terminationReason: 'NO_TOOL_CALL', fullyIdle: true, continuationActive: false };
const cases = {
  codex: [...common,
    ['Interrupt', { turn_id: 'turn' }, 'cancel'],
    ['PreModelRequest', {}, 'plan'],
    ['PostModelRequest', { status: 'failed', error: 'private', token_usage: null }, 'failed'],
    ['PostModelRequest', { status: 'cancelled', error: null }, 'cancel'],
    ['PostModelRequest', { status: 'completed', error: null }, null]],
  claude: [...common,
    ['PostToolUseFailure', { ...tool, error: 'private', is_interrupt: false }, 'badTool'],
    ['PostToolUseFailure', { ...tool, error: 'private', is_interrupt: true }, 'cancel'],
    ['Interrupt', { source: 'user', reason: 'stop' }, 'cancel'],
    ['StopFailure', { error: 'rate_limit', error_details: 'private', last_assistant_message: null }, 'failed']],
  antigravity: [
    ['PreInvocation', { invocationNum: 1, initialNumSteps: 0 }, 'plan'],
    ['PreToolUse', agTool, 'tool'],
    ['PreToolUse', { ...agTool, toolCall: { ...agTool.toolCall, name: 'ask_question' } }, 'input'],
    ['PostToolUse', { ...agTool, result: 'private' }, 'review'],
    ['PostToolUse', { ...agTool, result: '', error: 'private' }, 'badTool'],
    ['Stop', agStop, 'done'],
    ['Stop', { ...agStop, terminationReason: 'ERROR', error: 'private' }, 'failed'],
    ['Stop', { ...agStop, terminationReason: 'USER_CANCELED' }, 'cancel'],
    ['Stop', { ...agStop, terminationReason: 'MAX_INVOCATIONS' }, 'limit'],
    ['Stop', { ...agStop, fullyIdle: false }, 'background']],
  gemini: [
    ['BeforeAgent', { prompt: 'private' }, 'start'],
    ['BeforeTool', tool, 'tool'],
    ['AfterTool', { ...tool, tool_response: { llmContent: 'private', returnDisplay: '' } }, 'review'],
    ['AfterTool', { ...tool, tool_response: { error: 'private' } }, 'badTool'],
    ['Notification', { notification_type: 'ToolPermission', message: 'private', details: {} }, 'approval'],
    ['Notification', { notification_type: 'unrelated' }, null],
    ['AfterAgent', { prompt: 'private', prompt_response: 'private', stop_hook_active: false }, 'done']],
  copilot: [
    ['userPromptSubmitted', { prompt: 'private' }, 'start'],
    ['postToolUse', { toolName: 'edit', toolArgs: {}, toolResult: { resultType: 'success', textResultForLlm: 'private' } }, 'review'],
    ['postToolUseFailure', { toolName: 'edit', toolArgs: {}, error: 'private' }, 'badTool'],
    ['errorOccurred', { error: { name: 'Error', message: 'private' }, errorContext: 'model_call', recoverable: false }, 'failed'],
    ['agentStop', { transcriptPath: 'private', stopReason: 'end_turn', stop_hook_active: false }, 'stopped']],
  aider: [['notification', {}, 'ready']]
};
const expected = {
  start: ['working', 'Starting a turn', 300], tool: ['working', 'Using a tool', 120],
  review: ['thinking', 'Reviewing the result', 90], plan: ['thinking', 'Planning the next step', 120],
  approval: ['needs_approval', 'Waiting for permission', 120], input: ['needs_approval', 'Waiting for input', 120],
  done: ['done', 'Turn finished', 5], stopped: ['done', 'Agent stopped', 5],
  ready: ['done', 'Ready for your input', 5], failed: ['error', 'Request failed', 7],
  badTool: ['error', 'Tool failed', 7], cancel: ['interrupted', 'Turn cancelled', 6],
  limit: ['interrupted', 'Reached a limit', 6], background: ['working', 'Finishing background work', 90]
};

function payload(source, name, extra) {
  const cwd = 'C:/private';
  if (source === 'aider') return '';
  if (source === 'antigravity') return JSON.stringify({
    hookEventName: name, conversationId: id, rootConversationId: id,
    workspacePaths: [cwd], cwd, lastUserInput: 'private', ...extra
  });
  if (source === 'copilot') return JSON.stringify({ sessionId: id, timestamp: 1700000000000, cwd, ...extra });
  return JSON.stringify({
    hook_event_name: name, session_id: id, cwd, transcript_path: 'private',
    ...(source === 'gemini' ? { timestamp: '2026-06-01T00:00:00Z' } : { permission_mode: 'default' }),
    ...(source === 'codex' ? { turn_id: 'turn', model: 'test' } : {}), ...extra
  });
}

function commands(source) {
  if (source === 'aider') return { notification: ['hook.cjs', 'aider'] };
  const file = { codex: 'hooks', claude: 'settings', antigravity: 'hooks', gemini: 'settings', copilot: 'sidestep' }[source];
  const preset = require('./' + source + '/' + file + '.json');
  const group = source === 'antigravity' ? preset.SidestepHttp : preset.hooks;
  assert.deepEqual(Object.keys(group).sort(), [...new Set(cases[source].map(row => row[0]))].sort());
  const args = {};
  for (const [event, entries] of Object.entries(group)) {
    assert.equal(entries.length, 1);
    const direct = source === 'copilot' || (source === 'antigravity' && ['PreInvocation', 'Stop'].includes(event));
    if (!direct) assert.equal(entries[0].hooks.length, 1);
    const hook = direct ? entries[0] : entries[0].hooks[0];
    assert.equal(hook.type, 'command');
    const script = 'C:/Sidestep/adapters/hook.cjs';
    const cli = [script, source];
    if (source === 'copilot') {
      assert.equal(preset.version, 1);
      assert.equal(hook.exec, 'node.exe');
      assert.equal(hook.timeoutSec, 3);
      cli.push(event);
      assert.deepEqual(hook.args, cli);
    } else {
      assert.equal(hook.timeout, { codex: 3, claude: 3, gemini: 1500, antigravity: 2 }[source]);
      const background = (source === 'codex' && event !== 'Stop') ||
        (source === 'claude' && event !== 'Interrupt');
      assert.equal(hook.async, background ? true : undefined, source + ' ' + event + ' async');
      if (source === 'claude') {
        assert.equal(hook.command, 'node');
        assert.deepEqual(hook.args, cli);
      } else {
        assert.equal(hook.command, 'node "' + script + '" ' + source);
      }
      if (event === 'Notification') assert.equal(entries[0].matcher, 'ToolPermission');
      if (source === 'antigravity' && !direct) assert.equal(entries[0].matcher, '*');
    }
    args[event] = ['hook.cjs', ...cli.slice(1)];
  }
  return args;
}

for (const [source, samples] of Object.entries(cases)) {
  test(source + ' preset maps documented hook input, omits private data and exits offline', async t => {
    const box = await inbox(t);
    const args = commands(source);
    const output = source === 'gemini' ? '{}\n' : '';
    const packets = [];
    for (const [name, extra, result] of samples) {
      await run(box.port, args[name], payload(source, name, extra), process.execPath, output);
      if (!result) continue;
      const [state, detail, ttl_seconds] = expected[result];
      const body = { source, state, detail, ttl_seconds };
      if (source !== 'aider')
        body.session = createHash('sha256').update(source + '\0' + id).digest('hex').slice(0, 24);
      packets.push(body);
    }
    await box.expect(packets);
    await box.close();
    const [name, extra] = samples[0];
    await run(box.port, args[name], payload(source, name, extra), process.execPath, output);
  });
}

test('Hook input and loopback port are bounded, malformed messages are ignored', async t => {
  const box = await inbox(t);
  for (const bad of ['{', 'null', '[]', '{"hook_event_name":"unrecognized"}',
    JSON.stringify({ hook_event_name: 'Stop', last_assistant_message: 'a'.repeat(2100000) })])
    await run(box.port, ['hook.cjs', 'codex'], bad);
  await run(box.port + '/other', ['hook.cjs', 'codex'], '{"hook_event_name":"Stop"}');
  await box.expect([]);
});

test('Windows preview renders all presets without modifying profiles', { skip: process.platform !== 'win32' }, () => {
  const dir = path.join(home, 'Desktop Pets', 'adapters');
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(path.join(__dirname, 'preset.cjs'), path.join(dir, 'preset.cjs'));
  for (const source of Object.keys(cases)) {
    if (source !== 'aider') fs.cpSync(path.join(__dirname, source), path.join(dir, source), { recursive: true });
    const child = spawnSync(process.execPath, [path.join(dir, 'preset.cjs'), source],
      { cwd: home, env, windowsHide: true, encoding: 'utf8', timeout: 2500 });
    assert.equal(child.status, 0, child.stderr);
    const script = dir.replaceAll('\\', '/') + '/hook.cjs';
    if (source === 'aider') {
      assert.equal(child.stdout.trim(), 'aider --notifications --notifications-command \'node "' + script + '" aider\'');
    } else {
      const text = JSON.stringify(JSON.parse(child.stdout));
      assert.equal(text.split(script).length - 1, Object.keys(commands(source)).length);
    }
  }
  for (const file of ['hooks.json', 'settings.json', '.codex', '.claude', '.gemini', '.copilot'])
    assert.ok(!fs.existsSync(path.join(home, file)));
});

const init = { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1' } };
const rpc = (id, method, params) => JSON.stringify({ jsonrpc: '2.0', id, method, params });
const mcpTool = (id, args) => rpc(id, 'tools/call', { name: 'sidestep_set_state', arguments: args });
async function mcp(port, ...messages) {
  const lines = [rpc(1, 'initialize', init), rpc(undefined, 'notifications/initialized'), ...messages, ''];
  return (await run(port, ['mcp.cjs'], lines.join('\n'))).trim().split('\n').map(JSON.parse);
}

test('Status fields are bounded', () => {
  const event = { source: 'test', state: 'flee' };
  for (const ttl_seconds of [0.1, 1, 3600]) assert.ok(valid({ ...event, ttl_seconds }));
  for (const ttl_seconds of [0, -1, 3601, null, '5', NaN]) assert.ok(!valid({ ...event, ttl_seconds }));
  assert.ok(!valid({ ...event, source: 'preview' }));
  assert.ok(!valid({ ...event, detail: 'x'.repeat(161) }));
});

test('The shared sender rejects extra harness fields before serialization', () => {
  const status = { source: 'codex', state: 'working' };
  for (const name of ['prompt', 'command', 'cwd', 'tool_input', 'file_path', 'reasoning', 'session_id'])
    assert.equal(valid({ ...status, [name]: 'synthetic' }), false);
  for (const malformed of [null, [], 5, 'working']) assert.equal(valid(malformed), false);
  assert.ok(valid({ ...status, detail: 'Starting a turn', session: 't1', ttl_seconds: 300 }));
});

test('Unavailable pet leaves commands silent and MCP responsive', async t => {
  const box = await inbox(t);
  await box.close();
  await run(box.port, ['notify.cjs', 'codex', 'working']);
  if (hasCurl) await run(box.port, ['notify.sh', 'build', 'working'], input, shell);
  const responses = await mcp(box.port, rpc(2, 'tools/list'), mcpTool(3, { state: 'done' }),
    mcpTool(4, { state: 'done', prompt: 'synthetic-test-prompt' }), mcpTool(5, { state: 'unknown' }),
    rpc('ok', 'ping'), rpc(6, 'unknown'), '{');
  assert.deepEqual(responses.map(r => r.id), [1, 2, 3, 4, 5, 'ok', 6, null]);
  assert.equal(responses[0].result.protocolVersion, init.protocolVersion);
  assert.equal(responses[1].result.tools[0].name, 'sidestep_set_state');
  assert.equal(responses[2].result.isError, false);
  assert.deepEqual(responses.filter(r => r.error).map(r => r.error.code), [-32602, -32602, -32601, -32700]);
  assert.ok(!JSON.stringify(responses).includes('synthetic-test-prompt'));
});

test('Loopback receives ordered MCP calls, UTF-8 detail, session and TTL', async t => {
  const box = await inbox(t);
  const event = { source: 'editor', session: 'abc-123', detail: 'Review 🐾', state: 'thinking', ttl_seconds: 0.5 };
  await mcp(box.port, mcpTool(2, event), mcpTool(undefined, { state: 'error' }),
    mcpTool(3, { state: 'done' }), mcpTool(4, { state: 'working', ttl_seconds: 0 }));
  await box.expect([event, { source: 'mcp', state: 'done' }]);
});

test('Loopback may withhold a response without hanging the command', async t => {
  const box = await inbox(t, true);
  await run(box.port, ['notify.cjs', 'shell', 'working', '2.5']);
  await run(box.port, ['hook.cjs', 'codex'], '{"hook_event_name":"Stop"}');
  await box.expect([{ source: 'shell', state: 'working', ttl_seconds: 2.5 },
    { source: 'codex', state: 'done', detail: 'Turn finished', ttl_seconds: 5 }]);
});

test('Loopback receives detached shell curl status', { skip: !hasCurl }, async t => {
  const box = await inbox(t);
  await run(box.port, ['notify.sh', 'build', 'done'], input, shell);
  await box.expect([{ source: 'build', state: 'done' }]);
});
