const fs = require('fs');
const path = require('path');
const net = require('net');
const nbt = require('prismarine-nbt');

function minecraftDir(app) {
  return path.join(app.getPath('appData'), '.minecraft');
}

function xClientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function ensureGameDirs(root) {
  fs.mkdirSync(root, { recursive: true });
  for (const sub of ['mods', 'resourcepacks', 'saves', 'logs']) {
    fs.mkdirSync(path.join(root, sub), { recursive: true });
  }
  return root;
}

function serversDatPath(app) {
  return path.join(ensureGameDirs(xClientDir(app)), 'servers.dat');
}

function vanillaServersDatPath(app) {
  return path.join(minecraftDir(app), 'servers.dat');
}

function iconToDataUrl(icon) {
  if (!icon || typeof icon !== 'string') return null;
  const trimmed = icon.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('data:')) return trimmed;
  return `data:image/png;base64,${trimmed.replace(/\s+/g, '')}`;
}

function iconFromDataUrl(dataUrl) {
  if (!dataUrl || typeof dataUrl !== 'string') return undefined;
  const m = dataUrl.match(/^data:image\/[^;]+;base64,(.+)$/i);
  return m ? m[1] : dataUrl.replace(/^data:[^;]+;base64,/i, '');
}

function normalizeAddress(raw) {
  const s = String(raw || '').trim();
  if (!s) return null;
  const cleaned = s
    .replace(/^https?:\/\//i, '')
    .replace(/\/.*$/, '')
    .trim();
  if (!cleaned || /\s/.test(cleaned)) return null;
  return cleaned;
}

function parseHostPort(address) {
  const addr = normalizeAddress(address);
  if (!addr) return null;
  if (addr.startsWith('[')) {
    const end = addr.indexOf(']');
    if (end > 0) {
      const host = addr.slice(1, end);
      const rest = addr.slice(end + 1);
      const port = rest.startsWith(':') ? Number(rest.slice(1)) : 25565;
      return { host, port: Number.isFinite(port) && port > 0 ? port : 25565 };
    }
  }
  const idx = addr.lastIndexOf(':');
  if (idx > 0) {
    const host = addr.slice(0, idx);
    const port = Number(addr.slice(idx + 1));
    if (host && Number.isFinite(port) && port > 0) return { host, port };
  }
  return { host: addr, port: 25565 };
}

async function readServersFile(filePath) {
  if (!filePath || !fs.existsSync(filePath)) return [];
  try {
    const buf = fs.readFileSync(filePath);
    const { parsed } = await nbt.parse(buf);
    const root = nbt.simplify(parsed);
    const list = Array.isArray(root?.servers) ? root.servers : [];
    return list
      .map((s, index) => {
        const ip = String(s?.ip || s?.address || '').trim();
        if (!ip) return null;
        const name = String(s?.name || ip).trim() || ip;
        return {
          id: `${index}:${ip}`,
          name,
          ip,
          icon: iconToDataUrl(s?.icon),
          acceptTextures: s?.acceptTextures,
        };
      })
      .filter(Boolean);
  } catch {
    return [];
  }
}

function writeServersFile(filePath, servers) {
  const compounds = servers.map((s) => {
    const entry = {
      name: { type: 'string', value: String(s.name || s.ip || 'Server') },
      ip: { type: 'string', value: String(s.ip || '') },
    };
    const iconRaw = iconFromDataUrl(s.icon);
    if (iconRaw) {
      entry.icon = { type: 'string', value: iconRaw };
    }
    if (s.acceptTextures != null) {
      entry.acceptTextures = { type: 'byte', value: Number(s.acceptTextures) || 0 };
    }
    return entry;
  });

  const nbtObj = {
    type: 'compound',
    name: '',
    value: {
      servers: {
        type: 'list',
        value: {
          type: 'compound',
          value: compounds,
        },
      },
    },
  };

  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, nbt.writeUncompressed(nbtObj));
}

function writeVarInt(value) {
  const bytes = [];
  let v = value >>> 0;
  do {
    let temp = v & 0x7f;
    v >>>= 7;
    if (v !== 0) temp |= 0x80;
    bytes.push(temp);
  } while (v !== 0);
  return Buffer.from(bytes);
}

function buildPacket(id, data) {
  const idBuf = writeVarInt(id);
  const body = Buffer.concat([idBuf, data]);
  return Buffer.concat([writeVarInt(body.length), body]);
}

function readVarInt(buf, offset) {
  let numRead = 0;
  let result = 0;
  let read;
  do {
    if (offset + numRead >= buf.length) return null;
    read = buf[offset + numRead];
    result |= (read & 0x7f) << (7 * numRead);
    numRead += 1;
    if (numRead > 5) return null;
  } while ((read & 0x80) !== 0);
  return { value: result, size: numRead };
}

function pingServerStatus(address, { timeoutMs = 2500 } = {}) {
  const parsed = parseHostPort(address);
  if (!parsed) return Promise.resolve(null);

  return new Promise((resolve) => {
    let socket;
    try {
      socket = net.createConnection({ host: parsed.host, port: parsed.port });
    } catch {
      // A port like 99999 or 1.5 throws here; it used to reject, failing addServer and
      // leaving an unhandled rejection in listServers' background icon refresh.
      resolve(null);
      return;
    }
    let buf = Buffer.alloc(0);
    let settled = false;
    const startedAt = Date.now();
    let connectedAt = 0;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      try {
        socket.destroy();
      } catch {
        /* ignore */
      }
      resolve(value);
    };

    const timer = setTimeout(() => finish(null), timeoutMs);
    socket.setTimeout(timeoutMs);

    socket.on('connect', () => {
      connectedAt = Date.now();
      try {
        const hostBuf = Buffer.from(parsed.host, 'utf8');
        const handshakeData = Buffer.concat([
          writeVarInt(760),
          writeVarInt(hostBuf.length),
          hostBuf,
          Buffer.from([(parsed.port >> 8) & 0xff, parsed.port & 0xff]),
          writeVarInt(1),
        ]);
        socket.write(buildPacket(0x00, handshakeData));
        socket.write(buildPacket(0x00, Buffer.alloc(0)));
      } catch {
        clearTimeout(timer);
        finish(null);
      }
    });

    socket.on('data', (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      const len = readVarInt(buf, 0);
      if (!len) return;
      if (buf.length < len.size + len.value) return;
      const packet = buf.subarray(len.size, len.size + len.value);
      const pid = readVarInt(packet, 0);
      if (!pid || pid.value !== 0x00) {
        clearTimeout(timer);
        finish(null);
        return;
      }
      const strLen = readVarInt(packet, pid.size);
      if (!strLen) {
        clearTimeout(timer);
        finish(null);
        return;
      }
      const jsonStart = pid.size + strLen.size;
      const jsonBuf = packet.subarray(jsonStart, jsonStart + strLen.value);
      try {
        const json = JSON.parse(jsonBuf.toString('utf8'));
        clearTimeout(timer);
        const favicon = typeof json.favicon === 'string' ? iconToDataUrl(json.favicon) : null;
        const description =
          typeof json.description === 'string'
            ? json.description
            : typeof json.description?.text === 'string'
              ? json.description.text
              : '';
        const latencyMs = Math.max(1, Date.now() - startedAt);
        const connectMs = connectedAt > 0 ? Math.max(1, connectedAt - startedAt) : latencyMs;
        finish({
          online: true,
          players: json.players || null,
          version: json.version || null,
          description,
          icon: favicon,
          latencyMs,
          connectMs,
        });
      } catch {
        clearTimeout(timer);
        finish(null);
      }
    });

    socket.on('error', () => {
      clearTimeout(timer);
      finish(null);
    });
    socket.on('timeout', () => {
      clearTimeout(timer);
      finish(null);
    });
  });
}

function dedupeServers(list) {
  const seen = new Set();
  const out = [];
  for (const s of list) {
    const key = String(s.ip || '')
      .trim()
      .toLowerCase();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(s);
  }
  return out;
}

async function listServers(app) {
  const gamePath = serversDatPath(app);
  let servers = await readServersFile(gamePath);

  if (servers.length === 0) {
    const vanilla = await readServersFile(vanillaServersDatPath(app));
    if (vanilla.length > 0) {
      servers = vanilla;
      try {
        writeServersFile(gamePath, servers);
      } catch {
        /* display-only fallback */
      }
    }
  }

  // Refresh missing icons in the background, never block the Play tab.
  // Re-read servers.dat before writing so concurrent add/ensureServerListed
  // entries are not wiped by a stale snapshot.
  const missing = servers.filter((s) => !s.icon).slice(0, 6);
  if (missing.length) {
    void (async () => {
      const iconByIp = new Map();
      await Promise.all(
        missing.map(async (s) => {
          const status = await pingServerStatus(s.ip, { timeoutMs: 1800 });
          if (status?.icon) iconByIp.set(s.ip.toLowerCase(), status.icon);
        }),
      );
      if (!iconByIp.size) return;
      try {
        const current = await readServersFile(gamePath);
        let changed = false;
        const merged = current.map((s) => {
          const icon = iconByIp.get(String(s.ip || '').toLowerCase());
          if (icon && !s.icon) {
            changed = true;
            return { ...s, icon };
          }
          return s;
        });
        if (changed) writeServersFile(gamePath, merged);
      } catch {
        /* ignore */
      }
    })();
  }

  return {
    ok: true,
    gameDir: path.dirname(gamePath),
    servers: dedupeServers(servers).map((s, index) => ({
      id: s.id || `${index}:${s.ip}`,
      name: s.name,
      ip: s.ip,
      icon: s.icon || null,
    })),
  };
}

async function addServer(app, payload = {}) {
  const ip = normalizeAddress(payload.ip || payload.address);
  if (!ip) {
    return { ok: false, message: 'Enter a valid server IP or address' };
  }
  const name = String(payload.name || ip).trim() || ip;
  const filePath = serversDatPath(app);
  const existing = await readServersFile(filePath);
  const lower = ip.toLowerCase();
  if (existing.some((s) => s.ip.toLowerCase() === lower)) {
    return {
      ok: true,
      alreadyExists: true,
      message: 'Server is already in your list',
      servers: (await listServers(app)).servers,
    };
  }

  let icon = payload.icon ? iconToDataUrl(payload.icon) : null;
  if (!icon) {
    const status = await pingServerStatus(ip);
    icon = status?.icon || null;
  }

  existing.push({ name, ip, icon });
  writeServersFile(filePath, existing);
  const listed = await listServers(app);
  return {
    ok: true,
    message: `Added ${name}`,
    servers: listed.servers,
  };
}

async function ensureServerListed(app, address, name) {
  const ip = normalizeAddress(address);
  if (!ip) return;
  const filePath = serversDatPath(app);
  const existing = await readServersFile(filePath);
  if (existing.some((s) => s.ip.toLowerCase() === ip.toLowerCase())) return;
  let icon = null;
  try {
    const status = await pingServerStatus(ip);
    icon = status?.icon || null;
  } catch {
    /* ignore */
  }
  existing.push({ name: String(name || ip).trim() || ip, ip, icon });
  writeServersFile(filePath, existing);
}

function quickPlayForVersion(mcVersion, address) {
  const ip = normalizeAddress(address);
  if (!ip) return undefined;
  const parsed = parseHostPort(ip);
  const identifier = parsed ? `${parsed.host}:${parsed.port}` : ip;
  // quickPlayMultiplayer landed in 1.20; older builds use --server/--port
  const m = String(mcVersion || '').match(/^(\d+)\.(\d+)/);
  const major = m ? Number(m[1]) : 1;
  const minor = m ? Number(m[2]) : 20;
  const useLegacy = major < 1 || (major === 1 && minor < 20);
  return {
    type: useLegacy ? 'legacy' : 'multiplayer',
    identifier,
  };
}

/**
 * Best-effort latency to a Minecraft server address (status RTT, else TCP connect).
 * @returns {Promise<{ ms: number, source: 'status' | 'connect', address: string } | null>}
 */
async function measureServerLatency(address, { timeoutMs = 2200 } = {}) {
  const ip = normalizeAddress(address);
  if (!ip) return null;
  const parsed = parseHostPort(ip);
  if (!parsed) return null;

  const status = await pingServerStatus(ip, { timeoutMs });
  if (status && typeof status.latencyMs === 'number' && status.latencyMs > 0) {
    return { ms: Math.round(status.latencyMs), source: 'status', address: ip };
  }

  return new Promise((resolve) => {
    const startedAt = Date.now();
    let settled = false;
    let socket;
    try {
      socket = net.createConnection({ host: parsed.host, port: parsed.port });
    } catch {
      resolve(null); // bad port (see pingServerStatus)
      return;
    }
    const finish = (value) => {
      if (settled) return;
      settled = true;
      try {
        socket.destroy();
      } catch {
        /* ignore */
      }
      resolve(value);
    };
    const timer = setTimeout(() => finish(null), timeoutMs);
    socket.setTimeout(timeoutMs);
    socket.on('connect', () => {
      clearTimeout(timer);
      finish({
        ms: Math.max(1, Math.round(Date.now() - startedAt)),
        source: 'connect',
        address: ip,
      });
    });
    socket.on('error', () => {
      clearTimeout(timer);
      finish(null);
    });
    socket.on('timeout', () => {
      clearTimeout(timer);
      finish(null);
    });
  });
}

function lastServerPath(app) {
  return path.join(xClientDir(app), 'last-server.json');
}

function loadLastServer(app) {
  try {
    const file = lastServerPath(app);
    if (!fs.existsSync(file)) return null;
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return normalizeAddress(raw?.address || raw?.ip || '') || null;
  } catch {
    return null;
  }
}

function saveLastServer(app, address) {
  const ip = normalizeAddress(address);
  try {
    fs.mkdirSync(xClientDir(app), { recursive: true });
    if (!ip) {
      try {
        fs.unlinkSync(lastServerPath(app));
      } catch {
        /* ignore */
      }
      return null;
    }
    fs.writeFileSync(
      lastServerPath(app),
      JSON.stringify({ address: ip, updatedAt: Date.now() }, null, 2),
      'utf8',
    );
    return ip;
  } catch {
    return ip;
  }
}

module.exports = {
  listServers,
  addServer,
  ensureServerListed,
  normalizeAddress,
  parseHostPort,
  pingServerStatus,
  measureServerLatency,
  loadLastServer,
  saveLastServer,
  quickPlayForVersion,
};
