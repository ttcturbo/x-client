/**
 * videoModBridge.cjs vs xclient_core::video_bridge, over a real socket: a scripted fake mod
 * connects (with the token from video-bridge.json, or a wrong one), sends JSON / raw / oversized
 * packets, reconnects (the new game replaces the old), and the server sends messages and frames
 * (dirty rectangles, clamped and out-of-range rects, a full frame after connect or on request).
 * Both sides run the same script; the transcript holds the server's events and every packet each
 * connection received, checked at each "wait".
 *
 * Not covered: skipping frames when the mod is 8 MB behind (needs a stalled reader).
 */
const crypto = require('crypto');
const fs = require('fs');
const net = require('net');
const path = require('path');
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');

const WAIT_MS = 200;

/** Deterministic BGRA test image. */
function bitmap(w, h, seed) {
  const b = Buffer.alloc(w * h * 4);
  for (let i = 0; i < b.length; i++) b[i] = (i * 31 + seed * 7) & 255;
  return b;
}

/** Packets in a byte stream: JSON ones parsed, frames summarized. */
function packets(buf) {
  const out = [];
  let off = 0;
  while (off + 5 <= buf.length) {
    const type = buf[off];
    const len = buf.readUInt32BE(off + 1);
    if (off + 5 + len > buf.length) break;
    const body = buf.subarray(off + 5, off + 5 + len);
    if (type === 1) out.push(['json', body.toString('utf8')]);
    else {
      const head = [0, 2, 4, 6, 8, 10].map((o) => body.readUInt16BE(o));
      out.push(['frame', ...head, crypto.createHash('sha1').update(body.subarray(12)).digest('hex').slice(0, 16)]);
    }
    off += 5 + len;
  }
  if (off < buf.length) out.push(['partial', buf.length - off]);
  return out;
}

function packet(type, payload) {
  const head = Buffer.alloc(5);
  head[0] = type;
  head.writeUInt32BE(payload.length, 1);
  return Buffer.concat([head, payload]);
}

async function runScript(dir, ops) {
  const bridge = loadAt('videoModBridge.cjs', ELECTRON);
  let quit = () => {};
  const app = { getPath: () => dir, on: (ev, fn) => ev === 'will-quit' && (quit = fn) };
  const events = [];
  bridge.events.on('connect', () => events.push('connect'));
  bridge.events.on('message', (m) => events.push(`message ${JSON.stringify(m)}`));
  bridge.events.on('disconnect', () => events.push('disconnect'));
  bridge.events.on('drain', () => events.push('drain'));
  bridge.start(app);
  const file = path.join(dir, '.xclient', 'video-bridge.json');
  for (let i = 0; i < 100 && !fs.existsSync(file); i++) await new Promise((r) => setTimeout(r, 10));
  const { port, token } = JSON.parse(fs.readFileSync(file, 'utf8'));
  const conns = {};
  const transcript = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (const op of ops) {
    const [kind, k] = op;
    switch (kind) {
      case 'connect': {
        const c = { sock: net.connect(port, '127.0.0.1'), got: Buffer.alloc(0), closed: false };
        c.sock.on('data', (d) => (c.got = Buffer.concat([c.got, d])));
        c.sock.on('close', () => (c.closed = true));
        c.sock.on('error', () => {});
        await new Promise((r) => c.sock.once('connect', r).once('error', r));
        conns[k] = c;
        break;
      }
      case 'hello': conns[k]?.sock.write(packet(1, Buffer.from(JSON.stringify({ t: 'hello', token: op[2] ? token : 'wrong' })))); break;
      case 'json': conns[k]?.sock.write(packet(1, Buffer.from(op[2]))); break;
      case 'raw': conns[k]?.sock.write(Buffer.from(op[2], 'base64')); break;
      case 'close': conns[k]?.sock.end(); break;
      case 'send': bridge.send(op[1]); break;
      case 'frame': {
        const [, fw, fh, x, y, w, h, seed] = op;
        bridge.sendFrame(bitmap(fw, fh, seed), fw, fh, { x, y, width: w, height: h });
        break;
      }
      case 'full': bridge.needsFullFrame(); break;
      // After a client action: let the server read it before the script goes on (a real game
      // waits for the handshake; without this both sides race their own way).
      case 'settle': await sleep(100); break;
      case 'wait': {
        await sleep(WAIT_MS);
        const seen = {};
        for (const [id, c] of Object.entries(conns)) {
          seen[id] = { packets: packets(c.got), closed: c.closed };
          c.got = Buffer.alloc(0);
        }
        transcript.push({ events: events.splice(0), seen, connected: bridge.isConnected() });
        break;
      }
      default: throw new Error(kind);
    }
  }
  for (const c of Object.values(conns)) c.sock.destroy();
  quit();
  return { transcript, bridgeFileLeft: fs.existsSync(file) };
}

function script(rng) {
  const ops = [];
  let n = 0;
  const open = [];
  for (let i = 0, steps = rng.int(14) + 4; i < steps; i++) {
    const r = rng.int(16);
    if (r < 2 || !open.length) {
      const k = `c${n++}`;
      open.push(k);
      ops.push(['connect', k]);
      if (rng.chance(0.85)) ops.push(['hello', k, rng.chance(0.85)]);
    } else {
      const k = rng.pick(open);
      if (r < 5) ops.push(['json', k, rng.pick(['{"t":"state","w":854,"h":480}', '{"t":"key","code":65,"x":1.5}', 'not json', '[1,2]', '"text"', '{"t":"hello","token":"again"}', '{"t":"ü 😀"}'])]);
      else if (r < 6) ops.push(['raw', k, rng.pick([Buffer.from([2, 0, 0, 0, 3, 1, 2, 3]).toString('base64'), Buffer.from([1, 0x10, 0, 0, 1]).toString('base64'), Buffer.from([1, 0, 0, 0]).toString('base64')])]);
      else if (r < 8) ops.push(['send', rng.pick([{ t: 'url', url: 'https://x.test/v' }, { t: 'pause' }, { n: 1.0, big: 1e21, s: 'ü' }])]);
      else if (r < 11) {
        const fw = rng.pick([4, 8, 16, 70000]);
        const fh = rng.pick([4, 8, 3]);
        ops.push(['frame', fw, fh, rng.pick([0, 1, 2, -3, 20]), rng.pick([0, 1, -1, 9]), rng.pick([1, 2, 4, 100, 0]), rng.pick([1, 2, 50, -2]), rng.int(9)]);
      } else if (r < 12) ops.push(['full']);
      else if (r < 13) {
        ops.push(['close', k]);
        open.splice(open.indexOf(k), 1);
      }
    }
    if (rng.chance(0.5)) ops.push(['wait']);
  }
  ops.push(['wait']);
  const client = new Set(['connect', 'hello', 'json', 'raw', 'close']);
  return ops.flatMap((op) => (client.has(op[0]) ? [op, ['settle']] : [op]));
}

module.exports = {
  name: 'videoModBridge',
  module: 'videoModBridge.cjs',
  node: {
    script: (_, [dir, ops]) => runScript(dir, ops),
  },
  cases(rng, count) {
    return Array.from({ length: Math.max(40, Math.floor(count / 30)) }, () => ({ fn: 'script', args: ['$DIR\\appdata', script(rng)], fixture: { '.keep': '' } }));
  },
};
