#!/usr/bin/env node
/**
 * Parity check: run the same calls through the Node original (electron/*.cjs) and the Rust
 * port (xclient-parity), and fail on any difference in return values, in the files left on
 * disk, or (for network modules) in the requests sent. A module counts as ported only when
 * this passes.
 *
 *   node rust/parity/run.cjs                     every case file
 *   node rust/parity/run.cjs resourcePacks       one module
 *   node rust/parity/run.cjs resourcePacks --seed 42 --count 5000
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn, spawnSync } = require('child_process');
const { snapshot, buildFixture } = require('./lib/fixtures.cjs');
const { makeRng } = require('./lib/rng.cjs');
const { startMockServer } = require('./lib/mockServer.cjs');

const ROOT = path.resolve(__dirname, '..', '..');
const RUST = path.resolve(__dirname, '..');
const argv = process.argv.slice(2);
const flag = (name, def) => {
  const i = argv.indexOf(`--${name}`);
  return i >= 0 ? argv[i + 1] : def;
};
const seed = Number(flag('seed', Date.now() % 1e9));
const count = Number(flag('count', 1500));
const only = argv.filter((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));

function buildRust() {
  const r = spawnSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(RUST, 'cargo.ps1'), 'build', '-q', '-p', 'xclient-parity'], {
    stdio: 'inherit',
  });
  if (r.status !== 0) throw new Error('cargo build failed');
  const target = process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target');
  return path.join(target, 'debug', 'xclient-parity.exe');
}

/** Async so the mock server in this process keeps answering while Rust runs. */
function runRust(exe, calls) {
  return new Promise((resolve, reject) => {
    const child = spawn(exe, [], { env: process.env });
    const out = [];
    const err = [];
    child.stdout.on('data', (d) => out.push(d));
    child.stderr.on('data', (d) => err.push(d));
    child.on('close', (code) => {
      if (code !== 0) return reject(new Error(`xclient-parity exited ${code}\n${Buffer.concat(err)}`));
      resolve(JSON.parse(Buffer.concat(out).toString('utf8')));
    });
    child.stdin.end(JSON.stringify(calls));
  });
}

async function runNode(mod, spec, c) {
  try {
    const fn = spec.node?.[c.fn] || ((m, args) => m[c.fn](...args));
    const value = await fn(mod, c.args);
    return { ok: value === undefined ? null : JSON.parse(JSON.stringify(value)) };
  } catch (err) {
    return { error: spec.errorClass ? spec.errorClass(err) : String(err?.message || err) };
  }
}

const escapeForJson = (s) => JSON.stringify(s).slice(1, -1);
const subst = (args, dir, host) =>
  JSON.parse(JSON.stringify(args).split('$DIR').join(escapeForJson(dir)).split('$HOST').join(escapeForJson(host)));

/**
 * File contents in a fixture may name the case folder: `$JDIR` as it appears inside JSON
 * (escaped), `$DIR` as a raw path. Only contents are touched, never the fixture's file names.
 */
function contentDirs(fixture, dir) {
  const fill = (s) => s.split('$JDIR').join(escapeForJson(dir)).split('$DIR').join(dir);
  return Object.fromEntries(
    Object.entries(fixture).map(([k, v]) => [k, typeof v === 'string' ? fill(v) : v && typeof v.text === 'string' ? { ...v, text: fill(v.text) } : v]),
  );
}

/** After copying the Node side's fixture, files that name the Node folder name the Rust one. */
function retargetFiles(nodeDir, rustDir) {
  const pairs = [
    [escapeForJson(nodeDir), escapeForJson(rustDir)],
    [nodeDir, rustDir],
  ];
  const walk = (d) => {
    for (const ent of fs.readdirSync(d, { withFileTypes: true })) {
      const full = path.join(d, ent.name);
      if (ent.isDirectory()) {
        walk(full);
        continue;
      }
      const buf = fs.readFileSync(full);
      if (!buf.includes(nodeDir) && !buf.includes(escapeForJson(nodeDir))) continue;
      let text = buf.toString('utf8');
      for (const [from, to] of pairs) text = text.split(from).join(to);
      const st = fs.statSync(full);
      fs.writeFileSync(full, text);
      fs.utimesSync(full, st.atime, st.mtime);
    }
  };
  walk(rustDir);
}

/**
 * cpSync keeps file times only, and folders get the time they were made. Code that reads a
 * folder's mtime (shader folder packs) needs both sides alike: every fixture folder gets one
 * fixed whole-second time on both.
 */
function copyDirTimes(src, dst) {
  for (const ent of fs.readdirSync(src, { withFileTypes: true })) {
    if (ent.isDirectory()) copyDirTimes(path.join(src, ent.name), path.join(dst, ent.name));
  }
  const fixed = 1_700_000_000;
  fs.utimesSync(src, fixed, fixed);
  fs.utimesSync(dst, fixed, fixed);
}

/** Key order is not meaningful; sort keys so {a,b} and {b,a} compare equal. */
function canonical(v) {
  if (Array.isArray(v)) return v.map(canonical);
  if (v && typeof v === 'object') return Object.fromEntries(Object.keys(v).sort().map((k) => [k, canonical(v[k])]));
  return v;
}

async function checkModule(file, exe) {
  const spec = require(path.join(__dirname, 'cases', file));
  try {
    spec.before?.();
    return await checkModuleInner(spec, exe);
  } finally {
    spec.after?.();
  }
}

async function checkModuleInner(spec, exe) {
  const server = spec.mock ? await startMockServer(spec.mock) : null;
  const host = server?.base || '';
  // Extra servers a case file runs itself (e.g. fake Minecraft servers); their `vars` are
  // substituted in args and fixtures like $HOST.
  const extra = spec.startServers ? await spec.startServers() : null;
  const fillVars = (v) => {
    if (!extra) return v;
    let text = JSON.stringify(v);
    for (const [k, val] of Object.entries(extra.vars)) text = text.split(k).join(String(val));
    return JSON.parse(text);
  };
  if (server) process.env.XCLIENT_MODRINTH_API = host;
  if (server) process.env.XCLIENT_HOST_PROXY = host;
  // Fresh Node modules per case file, like the fresh Rust process: otherwise a module loaded by
  // an earlier file keeps that file's state and API host (a closed mock server).
  const electronDir = path.join(ROOT, 'electron') + path.sep;
  for (const k of Object.keys(require.cache)) if (k.startsWith(electronDir)) delete require.cache[k];
  const mod = require(path.join(ROOT, 'electron', spec.module));
  const rng = makeRng(seed);
  const cases = spec.cases(rng, count);
  // `$DIRmods` (a lost separator) points both sides at a folder that doesn't exist, and they
  // then agree about nothing. Refuse such cases instead of passing them.
  for (const c of cases) {
    const bad = JSON.stringify(c.args).match(/\$DIR(?!\\\\|\/|")[^"]{0,20}/);
    if (bad) throw new Error(`${spec.name}: path without a separator after $DIR: ${bad[0]}`);
  }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), `xclient-parity-${spec.name}-`));

  const nodeResults = [];
  const rustCalls = [];
  for (const [i, c] of cases.entries()) {
    const nodeDir = path.join(tmp, String(i), 'node');
    const rustDir = path.join(tmp, String(i), 'rust');
    if (c.fixture) {
      // Build once and copy: zips carry timestamps, so two builds would differ byte-for-byte.
      // `$HOST` may appear inside fixture files too (download links in a pack's index).
      buildFixture(nodeDir, contentDirs(fillVars(host ? JSON.parse(JSON.stringify(c.fixture).split('$HOST').join(host)) : c.fixture), nodeDir));
      fs.cpSync(nodeDir, rustDir, { recursive: true, preserveTimestamps: true });
      retargetFiles(nodeDir, rustDir);
      copyDirTimes(nodeDir, rustDir);
    }
    nodeResults.push(await runNode(mod, spec, { ...c, args: fillVars(subst(c.args, nodeDir, host)) }));
    rustCalls.push({ fn: `${spec.name}.${c.fn}`, args: fillVars(subst(c.args, rustDir, host)) });
  }
  const nodeLog = server ? server.log.splice(0) : [];
  const rustResults = await runRust(exe, rustCalls);
  // coverage.cjs reads these for modules that need the mock server (it can't run them itself).
  if (process.env.PARITY_DUMP) {
    fs.mkdirSync(process.env.PARITY_DUMP, { recursive: true });
    fs.writeFileSync(path.join(process.env.PARITY_DUMP, `${spec.name}.json`), JSON.stringify({ cases, results: nodeResults }));
  }
  const rustLog = server ? server.log.splice(0) : [];
  // Both request logs in the order sent (a case's own requests follow its /mode/ line).
  if (process.env.PARITY_DUMP && server) {
    fs.writeFileSync(path.join(process.env.PARITY_DUMP, `${spec.name}.log.json`), JSON.stringify({ nodeLog, rustLog }));
  }
  if (server) await server.close();
  if (extra) await extra.close();

  const failures = [];
  cases.forEach((c, i) => {
    const nodeDir = path.join(tmp, String(i), 'node');
    const rustDir = path.join(tmp, String(i), 'rust');
    // Paths differ between the two runs only by the node/rust folder name.
    const norm = (v) =>
      JSON.stringify(canonical(v)).split(escapeForJson(nodeDir)).join('$DIR').split(escapeForJson(rustDir)).join('$DIR');
    // Optional per-module cleanup of text that legitimately differs (OS error wording).
    const clean = spec.normalize || ((v) => v);
    // `normalizeText` (optional) cleans the final strings of results and files alike, e.g. ids
    // derived from a file's path.
    const text = spec.normalizeText || ((s) => s);
    const a = text(norm(clean(nodeResults[i])));
    const b = text(norm(clean(rustResults[i])));
    let fsA = '';
    let fsB = '';
    if (c.fixture) {
      // Files can hold the folder too (a library.json listing absolute paths), escaped twice
      // once the file's text sits inside the snapshot JSON.
      const swap = (s, dir) => s.split(escapeForJson(escapeForJson(dir))).join('$DIR').split(escapeForJson(dir)).join('$DIR');
      fsA = text(swap(JSON.stringify(snapshot(nodeDir)), nodeDir));
      fsB = text(swap(JSON.stringify(snapshot(rustDir)), rustDir));
    }
    if (a !== b || fsA !== fsB) failures.push({ i, c, node: a, rust: b, fsNode: fsA, fsRust: fsB });
  });

  // Optional per-module rewrite of logged requests whose bytes may differ legitimately (a PNG
  // compressed by another deflate), into what must match (its pixels).
  if (spec.normalizeRequest) {
    nodeLog.splice(0, nodeLog.length, ...nodeLog.map(spec.normalizeRequest));
    rustLog.splice(0, rustLog.length, ...rustLog.map(spec.normalizeRequest));
  }
  // Modules that download several files at once send the same requests in varying order.
  if (spec.unorderedRequests) {
    nodeLog.sort();
    rustLog.sort();
  }
  const logDiff = [];
  for (let i = 0; i < Math.max(nodeLog.length, rustLog.length); i++) {
    if (nodeLog[i] !== rustLog[i]) logDiff.push({ i, node: nodeLog[i], rust: rustLog[i] });
  }

  // PARITY_FAILS=<file>: every failing case in full, for diffing.
  if (process.env.PARITY_FAILS) fs.writeFileSync(process.env.PARITY_FAILS, JSON.stringify(failures.map((x) => ({ i: x.i, node: x.node, rust: x.rust, fsNode: x.fsNode, fsRust: x.fsRust }))));
  if (!failures.length && !logDiff.length) fs.rmSync(tmp, { recursive: true, force: true });
  return { name: spec.name, total: cases.length, failures, logDiff, requests: nodeLog.length, tmp };
}

async function main() {
  const files = fs
    .readdirSync(path.join(__dirname, 'cases'))
    .filter((f) => f.endsWith('.cjs'))
    .filter((f) => !only.length || only.includes(path.basename(f, '.cjs')));
  const exe = buildRust();

  let failed = 0;
  console.log(`seed ${seed}`);
  for (const f of files) {
    const r = await checkModule(f, exe);
    const reqNote = r.requests ? `, ${r.requests} HTTP requests identical` : '';
    if (!r.failures.length && !r.logDiff.length) {
      console.log(`PASS ${r.name}: ${r.total} cases match${reqNote}`);
      continue;
    }
    failed += 1;
    console.log(`FAIL ${r.name}: ${r.failures.length}/${r.total} cases differ (fixtures kept in ${r.tmp})`);
    for (const x of r.failures.slice(0, 6)) {
      console.log(`  #${x.i} ${x.c.fn}`);
      console.log(`    args: ${JSON.stringify(x.c.args).slice(0, 300)}`);
      // Around the first difference, so long results show what actually differs.
      let at = 0;
      while (at < x.node.length && x.node[at] === x.rust[at]) at++;
      const from = Math.max(0, at - 120);
      console.log(`    node: ${from ? '…' : ''}${x.node.slice(from, at + 200)}`);
      console.log(`    rust: ${from ? '…' : ''}${x.rust.slice(from, at + 200)}`);
      if (x.fsNode !== x.fsRust) {
        console.log(`    files node: ${x.fsNode.slice(0, 300)}`);
        console.log(`    files rust: ${x.fsRust.slice(0, 300)}`);
      }
    }
    if (r.logDiff.length) {
      console.log(`  ${r.logDiff.length} HTTP request differences, first:`);
      for (const d of r.logDiff.slice(0, 4)) console.log(`    [${d.i}] node: ${d.node}\n         rust: ${d.rust}`);
    }
  }
  process.exit(failed ? 1 : 0);
}

main().catch((err) => {
  console.error(err);
  process.exit(2);
});
