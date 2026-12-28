'use strict';

// A fixed loopback destination, with no proxy, redirects or request-body input.
// Hook commands supply literal source and state values and never read stdin.
const http = require('node:http');
const states = [
  'idle', 'flee', 'thinking', 'working', 'needs_approval', 'interrupted', 'error', 'done',
  'reviewing', 'delegating', 'reading', 'editing', 'running', 'searching'
];
const key = /^[a-z0-9][a-z0-9_.-]{0,39}$/;
const fields = ['source', 'state', 'detail', 'session', 'ttl_seconds'];
const port = process.env.SIDESTEP_PORT ?? '47321';

function valid(event) {
  // Never serialize extra properties from a provider's raw hook envelope.
  if (!event || typeof event !== 'object' || Array.isArray(event) ||
      Object.keys(event).some(name => !fields.includes(name))) return false;
  const { source, state, detail, session, ttl_seconds: ttl } = event;
  return typeof source === 'string' && source !== 'preview' && key.test(source) &&
    states.includes(state) &&
    (detail === undefined || (typeof detail === 'string' && detail.length <= 160)) &&
    (session === undefined || (typeof session === 'string' && key.test(session))) &&
    (ttl === undefined || (typeof ttl === 'number' && ttl > 0 && ttl <= 3600));
}

function post(event, complete, timeout = 250) {
  if (!/^[1-9][0-9]{0,4}$/.test(port) || Number(port) > 65535 || !valid(event)) {
    complete?.();
    return;
  }
  const body = Buffer.from(JSON.stringify(event));
  const request = http.request({
    host: '127.0.0.1', port: Number(port), method: 'POST', path: '/state',
    agent: false, headers: { 'Content-Type': 'application/json', 'Content-Length': body.length }
  });
  // Bound the entire exchange, including the Windows connection-refused delay.
  const deadline = setTimeout(() => request.destroy(), timeout);
  deadline.unref();
  request.on('error', () => {});
  request.on('response', response => response.resume());
  request.on('close', () => { clearTimeout(deadline); complete?.(); });
  // A short-lived hook may exit once the OS has the bytes. A running MCP
  // server can still finish reading this response before posting its next event.
  if (!complete) request.on('finish', () => request.socket?.unref());
  request.end(body);
}

module.exports = { key, states, valid, post };

if (require.main === module) {
  const [source, state, seconds] = process.argv.slice(2);
  post({ source, state, ttl_seconds: seconds === undefined ? undefined : Number(seconds) });
}
