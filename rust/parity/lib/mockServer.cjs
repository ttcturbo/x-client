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
  // Set by GET /mode/<name> (both sides send it before a call), for fixed URLs whose answer
  // a case needs to vary: __hosts entries can be { <mode>: target, default: target }.
  let mode = 'default';
  const sockets = new Set();
  const server = http.createServer((req, res) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => handle(req, res, Buffer.concat(chunks).toString('utf8')));
  });
  function handle(req, res, body) {
    const url = new URL(req.url, 'http://x');
    const p = url.pathname;
    const isApi = p.startsWith('/json/') || p.startsWith('/v2/');
    // Methods other than GET are logged with what they sent (PUT / DELETE included).
    const post = req.method !== 'GET' ? ` ${req.method} type=${req.headers['content-type']} body=${body}` : '';
    log.push(`${p}${url.search} ua=${req.headers['user-agent']}${isApi ? ` accept=${req.headers.accept} x=${req.headers['x-test'] || ''}` : ''}${post}${req.headers.authorization ? ` auth=${req.headers.authorization}` : ''}${req.headers.apikey ? ` apikey=${req.headers.apikey}` : ''}${req.headers['x-upsert'] ? ` upsert=${req.headers['x-upsert']}` : ''}${req.headers['cache-control'] ? ` cc=${req.headers['cache-control']}` : ''}`);
    const parts = p.split('/').filter(Boolean);
    const json = (status, text) => {
      res.writeHead(status, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(text) });
      res.end(text);
    };
    const later = (ms, fn) => setTimeout(fn, ms);

    // /<host>/<path>: a fixed public host the code under test was pointed here for
    // (XCLIENT_HOST_PROXY). Unknown files are 404s, so nothing reaches the real host.
    if (parts[0]?.includes('.')) return proxied(parts[0], parts.slice(1));

    if (parts[0] === 'mode') {
      mode = parts[1] || 'default';
      return json(200, '{}');
    }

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
      // Bytes given by the case file (modrinth.__blobs[name], base64): jars, manifests, archives.
      case 'dl/blob': return sendBlob(decodeURIComponent(parts[2]));
      case 'dl/304':
        res.writeHead(304);
        return res.end();
      case 'dl/3xx-noloc':
        res.writeHead(302, { 'Content-Length': 3 });
        return res.end('abc');
      case 'v2/project': {
        // /v2/project/<id>: project metadata from modrinth.__projects.
        if (parts.length === 3) return answer(modrinth.__projects?.[decodeURIComponent(parts[2])]);
        // /v2/project/<slug>/version?loaders=..&game_versions=..
        const slug = decodeURIComponent(parts[2]);
        const game = JSON.parse(url.searchParams.get('game_versions') || '[]')[0];
        const entry = modrinth[slug]?.[game];
        if (entry === undefined) return json(200, '[]');
        if (typeof entry === 'string') return json(Number(entry) || 500, '{}');
        return json(200, JSON.stringify(entry).split('$HOST').join(`http://127.0.0.1:${server.address().port}`));
      }
      case 'v2/projects': {
        const ids = JSON.parse(url.searchParams.get('ids') || '[]');
        if (ids.some((id) => modrinth.__fail?.[id])) return answer(modrinth.__fail[ids.find((id) => modrinth.__fail[id])]);
        return answer(ids.map((id) => modrinth.__projects?.[id]).filter(Boolean));
      }
      case 'v2/version': return answer(modrinth.__versions?.[decodeURIComponent(parts[2])]);
      case 'v2/search': return answer(modrinth.__search?.[url.searchParams.get('query')] ?? { hits: [] });
      case 'v2/version_files': {
        // POST {hashes}: current version per hash; /update adds {loaders, game_versions}.
        let q;
        try {
          q = JSON.parse(body);
        } catch {
          return json(400, '{}');
        }
        const failing = (q.hashes || []).map((h) => modrinth.__fail?.[h]).find(Boolean);
        if (failing) return answer(failing);
        const out = {};
        for (const h of q.hashes || []) {
          const entry = parts[2] === 'update' ? modrinth.__update?.[h]?.[(q.game_versions || [])[0]] : modrinth.__current?.[h];
          if (entry && (!entry.loaders || (q.loaders || []).some((l) => entry.loaders.includes(l)))) out[h] = entry;
        }
        return answer(out);
      }
      default:
        return json(404, '{}');
    }

    function sendBlob(name) {
      const blob = name == null ? null : modrinth.__blobs?.[name];
      if (blob == null) return json(404, '{}');
      let body = Buffer.from(blob, 'base64');
      // Text files (manifests, API answers) may hold download links on this server.
      if (body.includes('$HOST')) body = Buffer.from(body.toString('utf8').split('$HOST').join(`http://127.0.0.1:${server.address().port}`));
      res.writeHead(200, { 'Content-Length': body.length });
      return res.end(body);
    }

    function proxied(host, rest) {
      const key = rest.map(decodeURIComponent).join('/');
      if (host === 'api.modrinth.com' && rest[0] === 'v2' && rest[1] === 'version_file') return answer(modrinth.__byHash?.[rest[2]]);
      if (host === 'api.curse.tools') return answer(modrinth.__curse?.[`${rest[3]}/${rest[5]}`]);
      let target = modrinth.__hosts?.[`${host}/${key}`];
      if (target && typeof target === 'object') target = target[mode] ?? target.default;
      if (typeof target === 'string' && target.startsWith('redirect:')) {
        res.writeHead(302, { Location: target.slice(9).split('$HOST').join(`http://127.0.0.1:${server.address().port}`) });
        return res.end();
      }
      if (target === 'reset') return req.socket.destroy();
      // 'raw:<name>': modrinth.__raw[name] = { status, headers, body } sent as given ($HOST filled in).
      if (typeof target === 'string' && target.startsWith('raw:')) {
        const r = modrinth.__raw?.[target.slice(4)];
        if (!r) return json(404, '{}');
        const fill = (s) => String(s).split('$HOST').join(`http://127.0.0.1:${server.address().port}`);
        const out = Buffer.isBuffer(r.body) ? r.body : Buffer.from(fill(r.body ?? ''), 'utf8');
        res.writeHead(r.status ?? 200, { ...Object.fromEntries(Object.entries(r.headers || {}).map(([k, v]) => [k, fill(v)])), 'Content-Length': out.length });
        return res.end(out);
      }
      return sendBlob(target);
    }

    /** A value to send as JSON ($HOST filled in), a status code as a string, 'reset', or undefined → 404. */
    function answer(v) {
      if (v === undefined) return json(404, '{"error":"not_found"}');
      if (v === 'reset') return req.socket.destroy();
      if (typeof v === 'string') return json(Number(v) || 500, '{}');
      return json(200, JSON.stringify(v).split('$HOST').join(`http://127.0.0.1:${server.address().port}`));
    }
  }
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
