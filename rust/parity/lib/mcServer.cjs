/**
 * Fake Minecraft servers for the status ping: one TCP port per behaviour. The good ones echo
 * the handshake they received (protocol, host, port, next state) in the description, so the
 * harness also checks both sides send the same handshake.
 */
const net = require('net');

function varint(n) {
  const out = [];
  let v = n >>> 0;
  do {
    let b = v & 0x7f;
    v >>>= 7;
    if (v) b |= 0x80;
    out.push(b);
  } while (v);
  return Buffer.from(out);
}

function readVarint(buf, off) {
  let result = 0;
  for (let i = 0; i < 5; i++) {
    if (off + i >= buf.length) return null;
    const b = buf[off + i];
    result |= (b & 0x7f) << (7 * i);
    if (!(b & 0x80)) return { value: result, size: i + 1 };
  }
  return null;
}

function packet(id, payload) {
  const body = Buffer.concat([varint(id), payload]);
  return Buffer.concat([varint(body.length), body]);
}

function statusPacket(json, id = 0) {
  const text = Buffer.from(typeof json === 'string' ? json : JSON.stringify(json), 'utf8');
  return packet(id, Buffer.concat([varint(text.length), text]));
}

/** The handshake packet: protocol, host, port, next state. */
function parseHandshake(buf) {
  const len = readVarint(buf, 0);
  if (!len || buf.length < len.size + len.value) return null;
  let off = len.size;
  const id = readVarint(buf, off);
  off += id.size;
  const proto = readVarint(buf, off);
  off += proto.size;
  const hostLen = readVarint(buf, off);
  off += hostLen.size;
  const host = buf.toString('utf8', off, off + hostLen.value);
  off += hostLen.value;
  const port = buf.readUInt16BE(off);
  const next = readVarint(buf, off + 2);
  return `${proto.value}|${host}|${port}|${next.value}`;
}

const ICON = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

const BEHAVIOURS = {
  good: (hs) => statusPacket({ version: { name: '26.3', protocol: 770 }, players: { max: 20, online: 3 }, description: { text: `hs ${hs}` }, favicon: `data:image/png;base64,${ICON}` }),
  rawicon: (hs) => statusPacket({ description: `plain ${hs}`, favicon: `${ICON.slice(0, 20)}\n ${ICON.slice(20)}`, players: 0 }),
  noicon: (hs) => statusPacket({ description: [`list ${hs}`], version: '' }),
  split: (hs) => statusPacket({ description: { text: `split ${hs}` }, favicon: ICON }),
  badid: () => statusPacket({ description: 'wrong packet id' }, 1),
  badjson: () => statusPacket('not json {'),
  nulljson: () => statusPacket('null'),
  numjson: () => statusPacket('42'),
  shortlen: () => Buffer.from([0x05, 0x00, 0x7f]), // claims more than it sends, then closes
};

async function startMcServers() {
  const servers = [];
  const vars = {};
  for (const [name, respond] of Object.entries(BEHAVIOURS)) {
    const server = net.createServer((sock) => {
      let buf = Buffer.alloc(0);
      let answered = false;
      sock.on('data', (chunk) => {
        buf = Buffer.concat([buf, chunk]);
        if (answered) return;
        const hs = parseHandshake(buf);
        if (!hs) return;
        answered = true;
        const out = respond(hs);
        if (name === 'split') {
          sock.write(out.subarray(0, 3));
          setTimeout(() => sock.end(out.subarray(3)), 20);
        } else if (name === 'shortlen') sock.end(out);
        else sock.end(out);
      });
      sock.on('error', () => {});
    });
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    servers.push(server);
    vars[`$MC_${name.toUpperCase()}`] = server.address().port;
  }
  return {
    vars,
    close: () => Promise.all(servers.map((s) => new Promise((r) => s.close(() => r())))),
  };
}

module.exports = { startMcServers, ICON };
