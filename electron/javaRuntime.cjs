const path = require('path');
const fs = require('fs');
const https = require('https');
const http = require('http');
const crypto = require('crypto');
const { URL } = require('url');

// The parity harness sends these fixed hosts to a local fake server (unset: the real ones).
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);

const RUNTIME_ALL_URL =
  'https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json';

const COMPONENT_BY_MAJOR = [
  { min: 25, component: 'java-runtime-epsilon', label: 'Java 25' },
  { min: 21, component: 'java-runtime-delta', label: 'Java 21' },
  { min: 17, component: 'java-runtime-gamma', label: 'Java 17' },
  { min: 16, component: 'java-runtime-alpha', label: 'Java 16' },
  { min: 8, component: 'jre-legacy', label: 'Java 8' },
];

function platformKey() {
  if (process.platform === 'win32') {
    return process.arch === 'ia32' ? 'windows-x86' : 'windows-x64';
  }
  if (process.platform === 'darwin') {
    return process.arch === 'arm64' ? 'mac-os-arm64' : 'mac-os';
  }
  return process.arch === 'arm64' ? 'linux-arm64' : 'linux';
}

function requiredJavaMajor(mcVersion) {
  const id = String(mcVersion || '');
  // Year-based IDs (26.1+, 26.3-snapshot-*, …) require Java 25
  const yearMatch = id.match(/^(\d{2})\.(\d+)/);
  if (yearMatch) {
    const year = Number(yearMatch[1]);
    const drop = Number(yearMatch[2]);
    if (year > 26 || (year === 26 && drop >= 1)) return 25;
    return 21;
  }
  const m = id.match(/^(\d+)\.(\d+)/);
  if (!m) return 21;
  const major = Number(m[1]);
  const minor = Number(m[2]);
  if (major > 1 || (major === 1 && minor >= 21)) return 21;
  if (major === 1 && minor >= 17) return 17;
  if (major === 1 && minor >= 12) return 8;
  return 8;
}

function componentForMajor(major) {
  for (const row of COMPONENT_BY_MAJOR) {
    if (major >= row.min) return row;
  }
  return COMPONENT_BY_MAJOR[COMPONENT_BY_MAJOR.length - 1];
}

function runtimeRoot(app) {
  return path.join(app.getPath('appData'), '.xclient', 'runtime');
}

function componentInstallDir(app, component) {
  return path.join(runtimeRoot(app), platformKey(), component);
}

function findJavaInDir(root) {
  if (!root || !fs.existsSync(root)) return null;
  const stack = [{ dir: root, depth: 0 }];
  while (stack.length) {
    const { dir, depth } = stack.pop();
    if (depth > 8) continue;
    let entries = [];
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const ent of entries) {
      const full = path.join(dir, ent.name);
      if (ent.isDirectory()) {
        if (ent.name === 'bin') {
          const javaw = path.join(full, process.platform === 'win32' ? 'javaw.exe' : 'java');
          if (fs.existsSync(javaw)) return javaw;
          const java = path.join(full, process.platform === 'win32' ? 'java.exe' : 'java');
          if (fs.existsSync(java)) return java;
        } else {
          stack.push({ dir: full, depth: depth + 1 });
        }
      }
    }
  }
  return null;
}

/**
 * Resolve a JDK 25 install by scanning Program Files for folders named jdk-25*.
 * Required root: C:\Program Files\Java. Also checks Eclipse Adoptium / Microsoft
 * (same roots already used by collectJavaCandidates) when Java has no match.
 * Prefers javaw.exe (windowless game launch) then java.exe. Newest name wins.
 * @returns {string|null} Absolute path to the Java executable, or null.
 */
function findJdk25UnderProgramFiles() {
  if (process.platform !== 'win32') return null;
  const programFiles = process.env.PROGRAMFILES || 'C:\\Program Files';
  const roots = [
    path.join(programFiles, 'Java'),
    path.join(programFiles, 'Eclipse Adoptium'),
    path.join(programFiles, 'Microsoft'),
  ];
  for (const root of roots) {
    const found = findJdk25InVendorRoot(root);
    if (found) return found;
  }
  return null;
}

function findJdk25InVendorRoot(root) {
  if (!root || !fs.existsSync(root)) return null;
  let entries;
  try {
    entries = fs.readdirSync(root, { withFileTypes: true });
  } catch {
    return null;
  }
  const matches = entries
    .filter((ent) => ent.isDirectory() && /^jdk-25/i.test(ent.name))
    .map((ent) => ent.name)
    .sort((a, b) => b.localeCompare(a, undefined, { numeric: true, sensitivity: 'base' }));

  for (const name of matches) {
    const bin = path.join(root, name, 'bin');
    const javaw = path.join(bin, 'javaw.exe');
    if (fs.existsSync(javaw)) return javaw;
    const java = path.join(bin, 'java.exe');
    if (fs.existsSync(java)) return java;
  }
  return null;
}

function fetchJson(url) {
  return new Promise((resolve, reject) => {
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        reject(new Error(`Too many redirects for ${url}`));
        return;
      }
      const lib = current.startsWith('https') ? https : http;
      const req = lib.get(
        current,
        { headers: { 'User-Agent': 'X-Client/1.0', Accept: 'application/json' } },
        (res) => {
          if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
            const next = new URL(res.headers.location, current).toString();
            res.resume();
            dig(next, redirects + 1);
            return;
          }
          let body = '';
          res.setEncoding('utf8');
          res.on('data', (c) => {
            body += c;
          });
          res.on('end', () => {
            if (!res.statusCode || res.statusCode >= 400) {
              reject(new Error(`Request failed (${res.statusCode}) ${current}`));
              return;
            }
            try {
              resolve(JSON.parse(body));
            } catch (err) {
              reject(err);
            }
          });
        },
      );
      req.on('error', reject);
    };
    dig(url);
  });
}

function downloadToFile(url, dest) {
  return new Promise((resolve, reject) => {
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        reject(new Error(`Too many redirects for ${url}`));
        return;
      }
      const lib = current.startsWith('https') ? https : http;
      const req = lib.get(
        current,
        { headers: { 'User-Agent': 'X-Client/1.0', Accept: '*/*' } },
        (res) => {
          if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
            const next = new URL(res.headers.location, current).toString();
            res.resume();
            dig(next, redirects + 1);
            return;
          }
          if (!res.statusCode || res.statusCode >= 400) {
            res.resume();
            reject(new Error(`Download failed (${res.statusCode}) ${current}`));
            return;
          }
          const tmp = `${dest}.part`;
          const out = fs.createWriteStream(tmp);
          // A connection dropped mid-file used to leave the Java install waiting forever.
          let settled = false;
          const fail = (err) => {
            if (settled) return;
            settled = true;
            const cleanup = () => fs.rm(tmp, { force: true }, () => reject(err));
            if (!out.closed) {
              out.once('close', cleanup);
              out.destroy();
            } else cleanup();
          };
          res.on('error', fail);
          res.on('aborted', () => fail(new Error('aborted')));
          res.pipe(out);
          out.on('finish', () => {
            out.close(() => {
              if (settled) return;
              if (!res.complete) {
                fail(new Error('aborted'));
                return;
              }
              try {
                fs.renameSync(tmp, dest);
                settled = true;
                resolve(dest);
              } catch (err) {
                fail(err);
              }
            });
          });
          out.on('error', fail);
        },
      );
      req.on('error', reject);
    };
    dig(url);
  });
}

function sha1File(file) {
  const hash = crypto.createHash('sha1');
  const data = fs.readFileSync(file);
  hash.update(data);
  return hash.digest('hex');
}

function broadcast(channel, payload) {
  try {
    const { BrowserWindow } = require('electron');
    for (const win of BrowserWindow.getAllWindows()) {
      try {
        win.webContents.send(channel, payload);
      } catch {
        /* ignore */
      }
    }
  } catch {
    /* ignore */
  }
}

async function mapPool(items, concurrency, worker) {
  const results = new Array(items.length);
  let idx = 0;
  const runners = Array.from({ length: Math.min(concurrency, items.length) }, async () => {
    while (idx < items.length) {
      const i = idx;
      idx += 1;
      results[i] = await worker(items[i], i);
    }
  });
  await Promise.all(runners);
  return results;
}

/**
 * Install a Mojang-managed Java runtime into %AppData%\.xclient\runtime
 */
async function installJavaRuntime(app, { major, onLog } = {}) {
  const needMajor = major || 21;
  const meta = componentForMajor(needMajor);
  const component = meta.component;
  const destRoot = componentInstallDir(app, component);
  const existing = findJavaInDir(destRoot);
  if (existing) {
    onLog?.(`[X Client] Java already installed: ${existing}`);
    return {
      ok: true,
      alreadyInstalled: true,
      component,
      label: meta.label,
      major: needMajor,
      javaPath: existing,
      message: `${meta.label} is already installed locally.`,
    };
  }

  onLog?.(`[X Client] Downloading ${meta.label} (${component})…`);
  broadcast('java-install-progress', {
    phase: 'resolve',
    component,
    label: meta.label,
    percent: 0,
    message: `Looking up ${meta.label}…`,
  });

  const all = await fetchJson(via(RUNTIME_ALL_URL));
  const plat = platformKey();
  const list = all?.[plat]?.[component];
  if (!Array.isArray(list) || list.length === 0) {
    throw new Error(`No Mojang Java runtime “${component}” for ${plat}`);
  }
  const target = list[0];
  const manifest = await fetchJson(target.manifest.url);
  const entries = Object.entries(manifest.files || {}).filter(([, info]) => info?.type === 'file');
  const total = entries.length;
  let done = 0;

  broadcast('java-install-progress', {
    phase: 'download',
    component,
    label: meta.label,
    percent: 1,
    done: 0,
    total,
    message: `Downloading ${meta.label} (0 / ${total})…`,
  });

  fs.mkdirSync(destRoot, { recursive: true });

  await mapPool(entries, 10, async ([rel, info]) => {
    const dest = path.join(destRoot, ...rel.split('/'));
    const raw = info.downloads?.raw;
    if (!raw?.url) throw new Error(`Missing download for ${rel}`);

    let needs = true;
    if (fs.existsSync(dest)) {
      try {
        if (sha1File(dest) === raw.sha1) needs = false;
      } catch {
        needs = true;
      }
    }
    if (needs) {
      await downloadToFile(raw.url, dest);
      if (raw.sha1 && sha1File(dest) !== raw.sha1) {
        try {
          fs.unlinkSync(dest);
        } catch {
          /* ignore */
        }
        throw new Error(`Checksum failed for ${rel}`);
      }
    }

    done += 1;
    if (done === total || done % 8 === 0) {
      const percent = Math.max(1, Math.min(99, Math.round((done / total) * 100)));
      broadcast('java-install-progress', {
        phase: 'download',
        component,
        label: meta.label,
        percent,
        done,
        total,
        file: rel,
        message: `Downloading ${meta.label} (${done} / ${total})…`,
      });
    }
  });

  const javaPath = findJavaInDir(destRoot);
  if (!javaPath) {
    throw new Error(`Installed ${meta.label} but javaw.exe was not found.`);
  }

  broadcast('java-install-progress', {
    phase: 'done',
    component,
    label: meta.label,
    percent: 100,
    done: total,
    total,
    javaPath,
    message: `${meta.label} installed.`,
  });

  onLog?.(`[X Client] Installed ${meta.label} → ${javaPath}`);
  return {
    ok: true,
    alreadyInstalled: false,
    component,
    label: meta.label,
    major: needMajor,
    javaPath,
    message: `${meta.label} installed into X Client.`,
  };
}

/**
 * Eclipse Temurin for Java 25 on Windows. Mojang's java-runtime-epsilon is still 25.0.1 (Dec 2025), whose
 * jvm.dll crashed Minecraft 26.x on Worker-Main threads (stack guard page lost: 0xC0000005 in __chkstk,
 * 0xC0000409 stack-cookie fail-fast, no hs_err). Temurin gets the 25.0.x fixes; Mojang's runtime stays
 * as the fallback when Adoptium can't be reached.
 */
const TEMURIN_DIR = 'temurin-25';
const TEMURIN_API = 'https://api.adoptium.net/v3/assets/latest/25/hotspot?os=windows&architecture=x64&image_type=jre&vendor=eclipse';
const TEMURIN_RECHECK_MS = 7 * 24 * 60 * 60 * 1000;

function temurinDir(app) {
  return path.join(runtimeRoot(app), platformKey(), TEMURIN_DIR);
}

function findTemurin25(app) {
  if (process.platform !== 'win32' || process.arch !== 'x64') return null;
  return findJavaInDir(temurinDir(app));
}

function sha256File(file) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash('sha256');
    fs.createReadStream(file)
      .on('data', (c) => hash.update(c))
      .on('end', () => resolve(hash.digest('hex')))
      .on('error', reject);
  });
}

/**
 * Install (or update, at most weekly) Temurin 25 into runtime/windows-x64/temurin-25.
 * Never throws: returns { javaPath } or { javaPath: null, message }.
 */
async function ensureTemurin25(app, { onLog } = {}) {
  if (process.platform !== 'win32' || process.arch !== 'x64') return { javaPath: null };
  const dir = temurinDir(app);
  const markerPath = path.join(dir, '.xclient-release.json');
  const installed = findJavaInDir(dir);
  let marker = null;
  try {
    marker = JSON.parse(fs.readFileSync(markerPath, 'utf8'));
  } catch {
    /* none yet */
  }
  if (installed && marker && Date.now() - Number(marker.checkedAt || 0) < TEMURIN_RECHECK_MS) {
    return { javaPath: installed, release: marker.release };
  }

  let asset;
  try {
    const list = await fetchJson(via(TEMURIN_API));
    asset = Array.isArray(list) ? list.find((a) => a?.binary?.package?.link && /\.zip$/i.test(a.binary.package.name)) : null;
    if (!asset) throw new Error('no Windows x64 JRE listed');
  } catch (err) {
    if (installed) return { javaPath: installed, release: marker?.release };
    return { javaPath: null, message: `Temurin lookup failed: ${err instanceof Error ? err.message : err}` };
  }

  const release = asset.release_name;
  if (installed && marker?.release === release) {
    try {
      fs.writeFileSync(markerPath, JSON.stringify({ release, checkedAt: Date.now() }));
    } catch {
      /* ignore */
    }
    return { javaPath: installed, release };
  }

  const base = path.dirname(dir);
  const zipPath = path.join(base, `${TEMURIN_DIR}.download.zip`);
  const stage = path.join(base, `${TEMURIN_DIR}.new`);
  try {
    onLog?.(`[X Client] Downloading Java ${release} (Eclipse Temurin)…`);
    broadcast('java-install-progress', { phase: 'download', label: 'Java 25', percent: 5, message: `Updating Java to ${release}…` });
    await downloadToFile(asset.binary.package.link, zipPath);
    const want = String(asset.binary.package.checksum || '').toLowerCase();
    const got = await sha256File(zipPath);
    if (!want || got !== want) throw new Error('checksum mismatch');
    fs.rmSync(stage, { recursive: true, force: true });
    const AdmZip = require('adm-zip');
    await new Promise((resolve, reject) => {
      new AdmZip(zipPath).extractAllToAsync(stage, true, false, (err) => (err ? reject(err) : resolve()));
    });
    if (!findJavaInDir(stage)) throw new Error('javaw.exe missing from the download');
    fs.writeFileSync(path.join(stage, '.xclient-release.json'), JSON.stringify({ release, checkedAt: Date.now() }));
    fs.rmSync(dir, { recursive: true, force: true });
    fs.renameSync(stage, dir);
    const javaPath = findJavaInDir(dir);
    onLog?.(`[X Client] Installed Java ${release} → ${javaPath}`);
    broadcast('java-install-progress', { phase: 'done', label: 'Java 25', percent: 100, javaPath, message: `Java ${release} installed.` });
    return { javaPath, release, updated: true };
  } catch (err) {
    fs.rmSync(stage, { recursive: true, force: true });
    const still = findJavaInDir(dir);
    const message = `Java update skipped: ${err instanceof Error ? err.message : err}`;
    onLog?.(`[X Client] ${message}`);
    broadcast('java-install-progress', { phase: 'done', label: 'Java 25', percent: 100, message });
    return { javaPath: still, message };
  } finally {
    try {
      fs.rmSync(zipPath, { force: true });
    } catch {
      /* ignore */
    }
  }
}

function listInstalledRuntimes(app) {
  const root = runtimeRoot(app);
  const plat = platformKey();
  const base = path.join(root, plat);
  if (!fs.existsSync(base)) return [];
  const out = [];
  for (const name of fs.readdirSync(base)) {
    const javaPath = findJavaInDir(path.join(base, name));
    if (!javaPath) continue;
    const meta = COMPONENT_BY_MAJOR.find((c) => c.component === name);
    out.push({
      component: name,
      label: meta?.label || name,
      major: meta?.min || 0,
      javaPath,
    });
  }
  return out;
}

function getJavaRequirement(app, mcVersion, findJavaFn) {
  const major = requiredJavaMajor(mcVersion);
  const meta = componentForMajor(major);
  const localDir = componentInstallDir(app, meta.component);
  const localJava = findJavaInDir(localDir);
  // Prefer a real Program Files JDK 25 over Mojang-managed / PATH fallbacks
  const programFilesJdk25 = major >= 25 ? findJdk25UnderProgramFiles() : null;
  // Skip the expensive system-wide Java scan (deep readdir + java -version)
  // when we already have a usable runtime for this Minecraft version.
  let systemJava = null;
  if (!programFilesJdk25 && !localJava && typeof findJavaFn === 'function') {
    systemJava = findJavaFn(major);
  }
  const temurin = major >= 25 ? findTemurin25(app) : null;
  const javaPath = temurin || programFilesJdk25 || localJava || systemJava;
  const ready = Boolean(javaPath);
  return {
    ready,
    needsDownload: !ready,
    major,
    component: meta.component,
    label: meta.label,
    javaPath: javaPath || null,
    localJava: localJava || null,
    programFilesJdk25: programFilesJdk25 || null,
    installed: listInstalledRuntimes(app),
    message: ready
      ? `Using ${meta.label}`
      : `${meta.label} is required for Minecraft ${mcVersion}. Download it into X Client?`,
  };
}

module.exports = {
  requiredJavaMajor,
  componentForMajor,
  runtimeRoot,
  findJavaInDir,
  findJdk25UnderProgramFiles,
  installJavaRuntime,
  ensureTemurin25,
  findTemurin25,
  listInstalledRuntimes,
  getJavaRequirement,
  platformKey,
};
