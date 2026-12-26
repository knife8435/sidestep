'use strict';
// A local test server. Only serve a fixed set of routes on IPv4 loopback.
const { createServer } = require('node:http');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const manifest = require('./manifest.example.json');

// The checked-in example ZIP contains one plain text README.
const fixture = {
  rust: 'UEsDBBQAAAAAAAAAmV0G5TGjOgAAADoAAAAKAAAAUkVBRE1FLnR4dFNpZGVzdGVwIFJ1c3QgbW9jayB1cGRhdGUuIE5vIGV4ZWN1dGFibGVzLiBEbyBub3QgaW5zdGFsbC5QSwECFAAUAAAAAAAAAJldBuUxozoAAAA6AAAACgAAAAAAAAAAAAAAAAAAAAAAUkVBRE1FLnR4dFBLBQYAAAAAAQABADgAAABiAAAAAAA='
};
const cargo = readFileSync(join(__dirname, '..', 'Cargo.toml'), 'utf8');
const [, current, major, minor, patch] = cargo.match(/^version\s*=\s*"((\d+)\.(\d+)\.(\d+))"\s*$/m);
manifest.version = major + '.' + minor + '.' + (Number(patch) + 1);

let port = 47322;
let artifacts;
for (let i = 2; i < process.argv.length; i += 2) {
  const key = process.argv[i];
  const value = process.argv[i + 1];
  if (key === '--port' && /^\d{1,5}$/.test(value) && Number(value) <= 65535) port = Number(value);
  else if (key === '--artifacts' && value) artifacts = value;
  else throw Error('Usage: node updates/mock.cjs [--port 47322] [--artifacts dist]');
}

const payloads = new Map();
const counts = Object.create(null);
for (const [name, asset] of Object.entries(manifest.assets)) {
  const path = new URL(asset.url).pathname;
  if (name !== 'rust' || path !== '/Sidestep-Portable-win-x64.zip') throw Error('Unexpected example asset');
  const data = artifacts ? readFileSync(join(artifacts, path.slice(1))) : Buffer.from(fixture[name], 'base64');
  const hash = createHash('sha256').update(data).digest('hex');
  if (!artifacts && hash !== asset.sha256) throw Error('Example manifest hash mismatch for ' + name);
  if (data.length > 64 * 1024 * 1024) throw Error('ZIP exceeds 64 MiB');
  payloads.set(path, data);
  asset.sha256 = hash;
}
const server = createServer((request, response) => {
  const path = request.url;
  const send = (code, value, type = 'application/json') => {
    const data = Buffer.isBuffer(value) ? value : Buffer.from(JSON.stringify(value));
    response.writeHead(code, { 'Content-Type': type, 'Content-Length': data.length, 'Cache-Control': 'no-store' });
    response.end(data);
  };
  if (request.method !== 'GET') return send(405, {});
  if (path === '/stats') return send(200, counts);
  const key = payloads.has(path) || /^\/[a-z-]{1,20}\.json$/.test(path) ? path : 'other';
  counts[key] = (counts[key] || 0) + 1;
  if (payloads.has(path)) return send(200, payloads.get(path), 'application/zip');
  switch (path) {
    case '/manifest.json': return send(200, manifest);
    case '/slow.json': return setTimeout(() => send(200, manifest), 1500);
    case '/current.json': return send(200, { ...manifest, version: current });
    case '/bad-hash.json': {
      const bad = JSON.parse(JSON.stringify(manifest));
      for (const asset of Object.values(bad.assets)) asset.sha256 = '0'.repeat(64);
      return send(200, bad);
    }
    case '/redirect.json': response.writeHead(302, { Location: '/manifest.json' }); return response.end();
    case '/invalid.json': return send(200, { version: 'invalid' });
    case '/too-large.json': return send(200, Buffer.alloc(65537, 32));
    case '/offline.json': return send(503, {});
    default: return send(404, {});
  }
});
server.listen(port, '127.0.0.1', () => {
  const origin = 'http://127.0.0.1:' + server.address().port;
  for (const asset of Object.values(manifest.assets)) asset.url = origin + new URL(asset.url).pathname;
  console.log(origin + '/manifest.json');
});
