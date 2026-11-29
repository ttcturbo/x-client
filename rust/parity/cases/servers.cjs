/**
 * servers.cjs vs xclient_core::servers: servers.dat files of every shape (big/little endian,
 * gzipped, truncated, patched; odd field types: longs, numbers, lists, missing names), the
 * vanilla fallback, adding servers, and status pings against fake Minecraft servers that
 * answer well, oddly, in pieces, or not at all (fixed clock, so latencies compare).
 *
 * listServers refreshes missing icons in the background; the Rust side waits for that before
 * answering, and the last case gives Node's background work time to finish.
 */
const { startMcServers } = require('../lib/mcServer.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');

const NOW = 1_760_000_000_000;
const ADDRS = [
  '127.0.0.1:$MC_GOOD', '127.0.0.1:$MC_RAWICON', '127.0.0.1:$MC_NOICON', '127.0.0.1:$MC_SPLIT', '127.0.0.1:$MC_BADID',
  '127.0.0.1:$MC_BADJSON', '127.0.0.1:$MC_NULLJSON', '127.0.0.1:$MC_NUMJSON', '127.0.0.1:1', '[::1]:1', '127.0.0.1:99999',
  '127.0.0.1:1.5', 'http://127.0.0.1:$MC_GOOD/join', 'HTTPS://127.0.0.1:$MC_NOICON', '  127.0.0.1:$MC_GOOD  ',
];
const SLOW = ['127.0.0.1:$MC_SHORTLEN'];
const TEXT = ['play.example.net', 'Play.Example.NET:25570', 'a b', '', '   ', 'http://', 'x/y/z', '[::1]', '[]:80', '[::1]x', ':80', 'h:0', 'h:0x50', 'h:-5', 'h:1e3', 'a:b:c', 'a\nb/c', 5, null];

const str = (value) => ({ type: 'string', value });

function serverCompound(rng) {
  const c = {};
  const ipKind = rng.int(12);
  const ip = rng.pick(ADDRS);
  if (ipKind < 8) c.ip = str(rng.chance(0.1) ? ip.toUpperCase() : ip);
  else if (ipKind === 8) c.address = str(ip);
  else if (ipKind === 9) c.ip = { type: 'long', value: rng.pick(['127', '-9007199254740993', '0']) };
  else if (ipKind === 10) c.ip = { type: 'int', value: rng.pick([0, 7]) };
  else c.ip = str(rng.pick(['', '   ']));
  const n = rng.int(6);
  if (n === 0) c.name = str(rng.pick(['My Server', '  padded  ', '', '   ', 'Ünï 😀']));
  else if (n === 1) c.name = { type: 'float', value: 0.1 };
  else if (n === 2) c.name = { type: 'list', value: { type: 'string', value: ['a', 'b'] } };
  else if (n === 3) c.name = str('Server');
  const i = rng.int(5);
  if (i === 0) c.icon = str(rng.pick(['iVBORw0KGgo=', '  iVBO Rw0K\nGgo=  ', 'data:image/png;base64,AAAA', 'data:text/plain;base64,QQ==', 'data:image/png;base64,AA\nBB', '']));
  else if (i === 1) c.icon = { type: 'int', value: 3 };
  const a = rng.int(8);
  if (a < 2) c.acceptTextures = { type: 'byte', value: rng.pick([0, 1, -1]) };
  else if (a === 2) c.acceptTextures = { type: rng.pick(['int', 'short']), value: rng.pick([300, -129, 127, 0]) };
  else if (a === 3) c.acceptTextures = { type: 'double', value: rng.pick([1.5, 127.5, -0.5]) };
  else if (a === 4) c.acceptTextures = { type: 'long', value: rng.pick(['1', '128']) };
  else if (a === 5) c.acceptTextures = str(rng.pick(['1', 'x', '']));
  if (rng.chance(0.2)) c.hidden = { type: 'byte', value: 1 };
  return c;
}

function serversDat(rng) {
  const list = Array.from({ length: rng.int(5) }, () => serverCompound(rng));
  const r = rng.int(12);
  let root;
  if (r === 0) root = { servers: { type: 'list', value: { type: 'string', value: ['127.0.0.1:1'] } } };
  else if (r === 1) root = { servers: { type: 'compound', value: {} } };
  else if (r === 2) root = { other: str('x') };
  else root = { servers: { type: 'list', value: { type: 'compound', value: list } } };
  const spec = { nbt: { type: 'compound', name: rng.chance(0.1) ? 'root' : '', value: root } };
  const f = rng.int(16);
  if (f === 0) spec.format = 'little';
  else if (f === 1) spec.gzip = true;
  else if (f === 2) spec.cut = rng.int(40);
  else if (f === 3) spec.patch = [[rng.int(30), rng.pick([0, 1, 9, 10, 13, 21, 255])]];
  else if (f === 4) {
    spec.gzip = true;
    spec.cut = rng.int(30);
  }
  return spec;
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const g = rng.int(10);
  if (g < 6) fx['appdata/.xclient/servers.dat'] = serversDat(rng);
  else if (g === 6) fx['appdata/.xclient/servers.dat'] = rng.pick(['', 'garbage bytes here', '\n\n']);
  else if (g === 7) fx['appdata/.xclient/servers.dat/'] = { dir: true };
  if (rng.chance(0.4)) fx['appdata/.minecraft/servers.dat'] = serversDat(rng);
  const l = rng.int(8);
  if (l === 0) fx['appdata/.xclient/last-server.json'] = JSON.stringify({ address: rng.pick([...ADDRS, ...TEXT]), updatedAt: 1 });
  else if (l === 1) fx['appdata/.xclient/last-server.json'] = rng.pick(['{"ip":"Play.Example.NET"}', 'not json', 'null', '5', '﻿{"address":"a.b"}', '{"address":"","ip":"c.d"}']);
  else if (l === 2) fx['appdata/.xclient/last-server.json/'] = { dir: true };
  if (rng.chance(0.03)) fx['appdata/.xclient/mods'] = 'a file where a folder goes';
  return fx;
}

module.exports = {
  name: 'servers',
  module: 'servers.cjs',
  startServers: startMcServers,
  errorClass: () => 'threw',
  before() {
    install();
    setNow(NOW);
  },
  after: uninstall,
  normalize: (v) => v,
  node: {
    // Lets the background icon refreshes of earlier cases finish before Rust runs.
    wait: () => new Promise((r) => setTimeout(() => r(null), 2500)),
    listServers: (mod, [dir]) => mod.listServers(fakeApp(dir)),
    addServer: (mod, [dir, payload]) => mod.addServer(fakeApp(dir), payload),
    ensureServerListed: (mod, [dir, address, name]) => mod.ensureServerListed(fakeApp(dir), address, name),
    loadLastServer: (mod, [dir]) => mod.loadLastServer(fakeApp(dir)),
    saveLastServer: (mod, [dir, address]) => mod.saveLastServer(fakeApp(dir), address),
  },
  cases(rng, count) {
    const out = [];
    const app = '$DIR\\appdata';
    for (let i = 0; i < Math.max(150, Math.floor(count / 5)); i++) {
      const k = rng.int(20);
      const addr = () => (rng.chance(0.02) ? rng.pick(SLOW) : rng.pick(rng.chance(0.7) ? ADDRS : TEXT));
      if (k < 2) out.push({ fn: 'normalizeAddress', args: [addr()] });
      else if (k < 3) out.push({ fn: 'parseHostPort', args: [addr()] });
      else if (k < 4) out.push({ fn: 'quickPlayForVersion', args: [rng.pick(['26.3', '1.19.4', '1.20', '0.30', '2.0', '', null, 'snapshot']), addr()] });
      else if (k < 6) out.push({ fn: 'pingServerStatus', args: [addr(), { timeoutMs: 1500 }] });
      else if (k < 7) out.push({ fn: 'measureServerLatency', args: [addr(), { timeoutMs: 1500 }] });
      else if (k < 8) out.push({ fn: 'loadLastServer', args: [app], fixture: fixture(rng) });
      else if (k < 9) out.push({ fn: 'saveLastServer', args: [app, addr()], fixture: fixture(rng) });
      else if (k < 13) out.push({ fn: 'listServers', args: [app], fixture: fixture(rng) });
      else if (k < 17) {
        const payload = {};
        if (rng.chance(0.8)) payload[rng.chance(0.8) ? 'ip' : 'address'] = addr();
        if (rng.chance(0.5)) payload.name = rng.pick(['Friends', '  ', '', 7]);
        if (rng.chance(0.3)) payload.icon = rng.pick(['iVBORw0KGgo=', 'data:image/png;base64,QUJD', '', 5]);
        out.push({ fn: 'addServer', args: [app, payload], fixture: fixture(rng) });
      } else out.push({ fn: 'ensureServerListed', args: [app, addr(), rng.pick(['Joined', '', null])], fixture: fixture(rng) });
    }
    out.push({ fn: 'wait', args: [] });
    return out;
  },
};
