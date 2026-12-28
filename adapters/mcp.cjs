'use strict';

// A single-tool MCP server over newline-delimited UTF-8 JSON-RPC on stdio.
const { createInterface } = require('node:readline');
const { key, states, valid, post } = require('./notify.cjs');
const versions = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05'];
const tool = {
  name: 'sidestep_set_state',
  description: 'Show a brief desktop pet status. Omit private details, prompts and file contents.',
  inputSchema: {
    type: 'object', required: ['state'], additionalProperties: false,
    properties: {
      state: { type: 'string', enum: states },
      source: { type: 'string', pattern: key.source, default: 'mcp', not: { const: 'preview' } },
      session: { type: 'string', pattern: key.source },
      ttl_seconds: { type: 'number', exclusiveMinimum: 0, maximum: 3600 },
      detail: { type: 'string', maxLength: 160, description: 'Short public status shown on screen.' }
    }
  }
};

// Serialize local deliveries to preserve call order. Never hold up the MCP client.
const pending = [];
function sendNext() {
  post(pending[0], () => {
    pending.shift();
    if (pending.length) sendNext();
  });
}
function reply(id, body) {
  process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, ...body }) + '\n');
}
function error(id, code, message) {
  reply(id, { error: { code, message } });
}
function isObject(value) {
  return value && typeof value === 'object' && !Array.isArray(value);
}

let initialized = false;
createInterface({ input: process.stdin, crlfDelay: Infinity }).on('line', line => {
  let rpc;
  try { rpc = JSON.parse(line); }
  catch { return error(null, -32700, 'Parse error'); }
  if (!isObject(rpc) || rpc.jsonrpc !== '2.0' || typeof rpc.method !== 'string')
    return error(null, -32600, 'Invalid request');
  const { id, method, params } = rpc;
  if (id === undefined) return; // Notifications never trigger a tool or a response.
  if (typeof id !== 'string' && !Number.isSafeInteger(id)) return error(null, -32600, 'Invalid id');
  if (method === 'ping') return reply(id, { result: {} });
  if (method === 'initialize') {
    if (typeof params?.protocolVersion !== 'string') return error(id, -32602, 'Missing protocolVersion');
    initialized = true;
    return reply(id, { result: {
      protocolVersion: versions.includes(params.protocolVersion) ? params.protocolVersion : versions[0],
      capabilities: { tools: {} }, serverInfo: { name: 'sidestep', version: '1.1.0.1' }
    } });
  }
  if (!initialized) return error(id, -32002, 'Initialize first');
  if (method === 'tools/list') return reply(id, { result: { tools: [tool] } });
  if (method !== 'tools/call') return error(id, -32601, 'Method not found');
  const args = params?.arguments;
  if (params?.name !== tool.name || !isObject(args) ||
      Object.keys(args).some(k => !Object.hasOwn(tool.inputSchema.properties, k)))
    return error(id, -32602, 'Invalid tool name or arguments');
  const event = { source: 'mcp', ...args };
  if (!valid(event)) return error(id, -32602, 'Invalid status fields');
  const busy = pending.length >= 16;
  if (!busy && pending.push(event) === 1) sendNext();
  reply(id, { result: { isError: busy, content: [{
    type: 'text', text: busy ? 'Status queue full. Event skipped.' : 'Queued for local delivery. Display is best effort.'
  }] } });
});
