/**
 * Local socket to the X Client Video Fabric mod (mods/xclient-video, Minecraft 1.21.11).
 * The mod finds us through %APPDATA%/.xclient/video-bridge.json (port + token).
 *
 * Wire format, both ways: [u8 type][u32 length][payload].
 *   type 1: UTF-8 JSON message
 *   type 2: (to the mod only) frame: u16 fullW, u16 fullH, u16 x, u16 y, u16 w, u16 h, BGRA rows
 */
const fs = require('fs');
const net = require('net');
const path = require('path');
const crypto = require('crypto');
const { EventEmitter } = require('events');

const TYPE_JSON = 1;
const TYPE_FRAME = 2;

/** Unsent bytes allowed before frames are dropped (about two large frames). */
const MAX_PENDING = 8 << 20;

const events = new EventEmitter();
let server = null;
let token = null;
let client = null;
/** A frame was skipped (or the mod just connected): the next one goes out whole. */
let droppedFrame = false;
/** A skip happened while the socket was backed up: repaint once it drains. */
let wantRepaint = false;

function bridgeFile(app) {
  return path.join(app.getPath('appData'), '.xclient', 'video-bridge.json');
}

function isConnected() {
  return Boolean(client);
}

function writePacket(type, payload) {
  if (!client) return false;
  const head = Buffer.allocUnsafe(5);
  head.writeUInt8(type, 0);
  head.writeUInt32BE(payload.length, 1);
  client.cork();
  client.write(head);
  const ok = client.write(payload);
  client.uncork();
  return ok;
}

function send(msg) {
  writePacket(TYPE_JSON, Buffer.from(JSON.stringify(msg), 'utf8'));
}

/**
 * Send one painted frame. `bitmap` is the full BGRA image (fullW × fullH);
 * only the dirty rectangle goes over the wire. While the mod is behind, frames are
 * skipped instead of queued, so the picture never lags: it catches up with a full frame.
 */
function sendFrame(bitmap, fullW, fullH, rect) {
  if (!client) return;
  if (client.writableLength > MAX_PENDING) {
    droppedFrame = true;
    wantRepaint = true;
    return;
  }
  let { x, y, width: w, height: h } = rect;
  if (droppedFrame) {
    x = 0;
    y = 0;
    w = fullW;
    h = fullH;
    droppedFrame = false;
  }
  x = Math.max(0, Math.min(fullW, x));
  y = Math.max(0, Math.min(fullH, y));
  w = Math.max(0, Math.min(fullW - x, w));
  h = Math.max(0, Math.min(fullH - y, h));
  if (!w || !h || fullW > 0xffff || fullH > 0xffff) return;
  const payload = Buffer.allocUnsafe(12 + w * h * 4);
  payload.writeUInt16BE(fullW, 0);
  payload.writeUInt16BE(fullH, 2);
  payload.writeUInt16BE(x, 4);
  payload.writeUInt16BE(y, 6);
  payload.writeUInt16BE(w, 8);
  payload.writeUInt16BE(h, 10);
  if (x === 0 && w === fullW) {
    bitmap.copy(payload, 12, y * fullW * 4, (y + h) * fullW * 4);
  } else {
    const rowBytes = w * 4;
    for (let r = 0; r < h; r++) {
      const src = ((y + r) * fullW + x) * 4;
      bitmap.copy(payload, 12 + r * rowBytes, src, src + rowBytes);
    }
  }
  writePacket(TYPE_FRAME, payload);
}

/** Ask for a full frame on the next paint (after a skip, or a fresh connection). */
function needsFullFrame() {
  droppedFrame = true;
}

function attach(socket) {
  socket.setNoDelay(true);
  let buf = Buffer.alloc(0);
  let authed = false;
  socket.on('data', (chunk) => {
    buf = buf.length ? Buffer.concat([buf, chunk]) : chunk;
    while (buf.length >= 5) {
      const len = buf.readUInt32BE(1);
      if (len > 1 << 20) {
        socket.destroy();
        return;
      }
      if (buf.length < 5 + len) break;
      const type = buf.readUInt8(0);
      const body = buf.subarray(5, 5 + len);
      buf = buf.subarray(5 + len);
      if (type !== TYPE_JSON) continue;
      let msg;
      try {
        msg = JSON.parse(body.toString('utf8'));
      } catch {
        continue;
      }
      if (!authed) {
        if (msg?.t !== 'hello' || msg.token !== token) {
          socket.destroy();
          return;
        }
        authed = true;
        // One game at a time: a new connection (relaunch) replaces the old one.
        if (client && client !== socket) client.destroy();
        client = socket;
        droppedFrame = true;
        wantRepaint = false;
        events.emit('connect');
        continue;
      }
      events.emit('message', msg);
    }
  });
  socket.on('drain', () => {
    // Only repaint if a frame was actually skipped; a still picture must stay idle.
    if (socket === client && wantRepaint) {
      wantRepaint = false;
      events.emit('drain');
    }
  });
  const gone = () => {
    if (socket === client) {
      client = null;
      events.emit('disconnect');
    }
  };
  socket.on('close', gone);
  socket.on('error', () => socket.destroy());
}

function start(app) {
  if (server) return;
  token = crypto.randomBytes(24).toString('hex');
  server = net.createServer(attach);
  server.on('error', (err) => console.warn('[X Client] Video mod bridge failed', err));
  server.listen(0, '127.0.0.1', () => {
    const file = bridgeFile(app);
    try {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, JSON.stringify({ port: server.address().port, token }));
    } catch (err) {
      console.warn('[X Client] Could not write video bridge file', err);
    }
  });
  app.on('will-quit', () => {
    try {
      fs.unlinkSync(bridgeFile(app));
    } catch {
      /* already gone */
    }
  });
}

module.exports = { start, events, send, sendFrame, needsFullFrame, isConnected };
