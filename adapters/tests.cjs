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
const codex = require('./codex/hooks.json').hooks;
const claude = require('./claude/settings.json').hooks;
const shell = process.platform === 'win32'
  ? path.join(process.env.ProgramFiles || 'C:/Program Files', 'Git/bin/sh.exe') : '/bin/sh';
const hasCurl = fs.existsSync(shell) &&
  spawnSync(shell, ['-c', 'curl -q --version'], { windowsHide: true }).status === 0;
const input = '{"prompt":"ignored","tool_input":{"text":"private"}}\n';

async function run(port, args, stdin = input, command = process.execPath) {
  const child = spawn(command, args, {
    cwd: __dirname, env: { ...process.env, SIDESTEP_PORT: String(port) },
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
  if (args[0] !== 'mcp.cjs') assert.equal(out, '');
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

function commands() {
  const rows = [];
  const mappings = { UserPromptSubmit: 'working', PermissionRequest: 'needs_approval',
    Interrupt: 'interrupted', Stop: 'done' };
  for (const [source, hooks] of Object.entries({ codex, claude })) {
    const expected = source === 'claude' ? { ...mappings, StopFailure: 'error' } : mappings;
    assert.deepEqual(Object.keys(hooks).sort(), Object.keys(expected).sort());
    for (const [event, state] of Object.entries(expected)) {
      const hook = hooks[event][0].hooks[0];
      assert.equal(hook.type, 'command');
      assert.equal(hook.timeout, 3);
      const file = 'C:/Sidestep/adapters/notify.cjs';
      assert.equal(hook.async, true);
      assert.equal(hook.command, 'node "' + file + '" ' + source + ' ' + state);
      const args = /^node "([^"]+)" (\w+) (\w+)$/.exec(hook.command).slice(1);
      rows.push({ args: [path.basename(args[0]), ...args.slice(1)], event: { source, state } });
    }
  }
  return rows;
}

const init = { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1' } };
const rpc = (id, method, params) => JSON.stringify({ jsonrpc: '2.0', id, method, params });
const tool = (id, args) => rpc(id, 'tools/call', { name: 'sidestep_set_state', arguments: args });
async function mcp(port, ...messages) {
  const lines = [rpc(1, 'initialize', init), rpc(undefined, 'notifications/initialized'), ...messages, ''];
  return (await run(port, ['mcp.cjs'], lines.join('\n'))).trim().split('\n').map(JSON.parse);
}

test('Templates use fixed arguments and status fields are bounded', () => {
  assert.equal(commands().length, 9);
  const event = { source: 'test', state: 'flee' };
  for (const ttl_seconds of [0.1, 1, 3600]) assert.ok(valid({ ...event, ttl_seconds }));
  for (const ttl_seconds of [0, -1, 3601, null, '5', NaN]) assert.ok(!valid({ ...event, ttl_seconds }));
  assert.ok(!valid({ ...event, source: 'preview' }));
  assert.ok(!valid({ ...event, detail: 'x'.repeat(161) }));
});

test('Unavailable pet leaves commands silent and MCP responsive', async t => {
  const box = await inbox(t);
  await box.close();
  await run(box.port, ['notify.cjs', 'codex', 'working']);
  if (hasCurl) await run(box.port, ['notify.sh', 'build', 'working'], input, shell);
  const responses = await mcp(box.port, rpc(2, 'tools/list'), tool(3, { state: 'done' }),
    tool(4, { state: 'done', prompt: 'synthetic-test-prompt' }), tool(5, { state: 'unknown' }),
    rpc('ok', 'ping'), rpc(6, 'unknown'), '{');
  assert.deepEqual(responses.map(r => r.id), [1, 2, 3, 4, 5, 'ok', 6, null]);
  assert.equal(responses[0].result.protocolVersion, init.protocolVersion);
  assert.equal(responses[1].result.tools[0].name, 'sidestep_set_state');
  assert.equal(responses[2].result.isError, false);
  assert.deepEqual(responses.filter(r => r.error).map(r => r.error.code), [-32602, -32602, -32601, -32700]);
  assert.ok(!JSON.stringify(responses).includes('synthetic-test-prompt'));
});

test('Loopback receives every hook command with no stdin data', async t => {
  const box = await inbox(t);
  const rows = commands();
  for (const row of rows) await run(box.port, row.args);
  await box.expect(rows.map(row => row.event));
});

test('Loopback receives ordered MCP calls, UTF-8 detail, session and TTL', async t => {
  const box = await inbox(t);
  const event = { source: 'editor', session: 'abc-123', detail: 'Review 🐾', state: 'thinking', ttl_seconds: 0.5 };
  await mcp(box.port, tool(2, event), tool(undefined, { state: 'error' }),
    tool(3, { state: 'done' }), tool(4, { state: 'working', ttl_seconds: 0 }));
  await box.expect([event, { source: 'mcp', state: 'done' }]);
});

test('Loopback may withhold a response without hanging the command', async t => {
  const box = await inbox(t, true);
  await run(box.port, ['notify.cjs', 'shell', 'working', '2.5']);
  await box.expect([{ source: 'shell', state: 'working', ttl_seconds: 2.5 }]);
});

test('Loopback receives detached shell curl status', { skip: !hasCurl }, async t => {
  const box = await inbox(t);
  await run(box.port, ['notify.sh', 'build', 'done'], input, shell);
  await box.expect([{ source: 'build', state: 'done' }]);
});
