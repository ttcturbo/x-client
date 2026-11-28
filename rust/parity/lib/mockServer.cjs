/**
 * Local HTTP server with routes that misbehave on purpose (stalls, cut connections, redirect
 * loops, bad JSON) plus a fake Modrinth API. Every request is logged so the harness can check
 * Node and Rust asked for exactly the same URLs.
 */
const http = require('http');

const bytes = (n, seed = 7) => {
  const b = Buffer.alloc(n);
  for (let i = 0; i < n; i++) b[i] = (i * 31 + seed) & 0xff;
  return b;
};

function startMockServer(modrinth = {}) {
  const log = [];
  const sockets = new Set();
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x');
    const p = url.pathname;
    const isApi = p.startsWith('/json/') || p.startsWith('/v2/');
    log.push(`${p}${url.search} ua=${req.headers['user-agent']}${isApi ? ` accept=${req.headers.accept} x=${req.headers['x-test'] || ''}` : ''}`);
    const parts = p.split('/').filter(Boolean);
    const json = (status, text) => {
      res.writeHead(status, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(text) });
      res.end(text);
    };
    const later = (ms, fn) => setTimeout(fn, ms);

    switch (`${parts[0]}/${parts[1]}`) {
      case 'json/ok': return json(200, '{"a":1.0,"b":[1,2.5,1e21],"c":"ü","d":null,"e":{"f":true}}');
      case 'json/status': return json(Number(parts[2]), '{"error":"nope"}');
      case 'json/bad': return json(200, 'not json');
      case 'json/empty': return json(200, '');
      case 'json/bom': return json(200, '﻿{}');
      case 'json/slow': return later(Number(parts[2]), () => json(200, '{"slow":true}'));
      case 'json/redirect':
        res.writeHead(302, { Location: '/json/ok', 'Content-Type': 'application/json' });
        return res.end('{"redirected":true}');
      case 'json/echo': return json(200, JSON.stringify({ ua: req.headers['user-agent'], accept: req.headers.accept, x: req.headers['x-test'] || null }));
      case 'json/hang-body':
        res.writeHead(200, { 'Content-Type': 'application/json', 'Content-Length': 100 });
        return res.write('{"partial":');
      case 'json/reset': return req.socket.destroy();
      case 'dl/file': {
        const body = bytes(Number(parts[2]), Number(parts[3] || 7));
        res.writeHead(200, { 'Content-Length': body.length });
        return res.end(body);
      }
      case 'dl/chunked': {
        const body = bytes(Number(parts[2]));
        res.writeHead(200);
        res.write(body.subarray(0, body.length >> 1));
        return later(20, () => res.end(body.subarray(body.length >> 1)));
      }
      case 'dl/redirect': {
        const n = Number(parts[2]);
        const next = n <= 0 ? '/dl/file/2000' : n % 2 ? `../redirect/${n - 1}` : `http://127.0.0.1:${server.address().port}/dl/redirect/${n - 1}`;
        res.writeHead(302, { Location: next });
        return res.end();
      }
      case 'dl/loop':
        res.writeHead(301, { Location: '/dl/loop' });
        return res.end();
      case 'dl/status':
        res.writeHead(Number(parts[2]));
        return res.end('error body');
      case 'dl/cut': {
        const body = bytes(Number(parts[2]));
        res.writeHead(200, { 'Content-Length': body.length });
        res.write(body.subarray(0, body.length >> 1));
        return later(30, () => req.socket.destroy());
      }
      case 'dl/cut-chunked': {
        const body = bytes(Number(parts[2]));
        res.writeHead(200);
        res.write(body.subarray(0, body.length >> 1));
        return later(30, () => req.socket.destroy());
      }
      case 'dl/stall-first': return undefined; // never answers
      case 'dl/stall-mid': {
        res.writeHead(200, { 'Content-Length': 4000 });
        return res.write(bytes(1000));
      }
      case 'dl/304':
        res.writeHead(304);
        return res.end();
      case 'dl/3xx-noloc':
        res.writeHead(302, { 'Content-Length': 3 });
        return res.end('abc');
      case 'v2/project': {
        // /v2/project/<slug>/version?loaders=..&game_versions=..
        const slug = decodeURIComponent(parts[2]);
        const game = JSON.parse(url.searchParams.get('game_versions') || '[]')[0];
        const entry = modrinth[slug]?.[game];
        if (entry === undefined) return json(200, '[]');
        if (typeof entry === 'string') return json(Number(entry) || 500, '{}');
        return json(200, JSON.stringify(entry).split('$HOST').join(`http://127.0.0.1:${server.address().port}`));
      }
      default:
        return json(404, '{}');
    }
  });
  server.on('connection', (s) => {
    sockets.add(s);
    s.on('close', () => sockets.delete(s));
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => {
      const base = `http://127.0.0.1:${server.address().port}`;
      resolve({
        base,
        log,
        close: () =>
          new Promise((done) => {
            for (const s of sockets) s.destroy();
            server.close(() => done());
          }),
      });
    });
  });
}

module.exports = { startMockServer, bytes };
