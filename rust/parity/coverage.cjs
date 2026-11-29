#!/usr/bin/env node
/**
 * Sanity check that the random cases reach the interesting paths (a parity PASS means little
 * if every case takes the boring branch). Runs the Node side only and counts outcomes.
 *   node rust/parity/coverage.cjs
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { makeRng } = require('./lib/rng.cjs');
const { buildFixture } = require('./lib/fixtures.cjs');

const ROOT = path.resolve(__dirname, '..', '..');
const tally = {};
const bump = (k) => (tally[k] = (tally[k] || 0) + 1);

function run(name, inspect) {
  const spec = require(`./cases/${name}.cjs`);
  spec.before?.();
  const mod = require(path.join(ROOT, 'electron', spec.module));
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-cov-'));
  spec.cases(makeRng(1), 1500).forEach((c, i) => {
    const dir = path.join(tmp, String(i));
    if (c.fixture) buildFixture(dir, c.fixture);
    const args = JSON.parse(JSON.stringify(c.args).split('$DIR').join(JSON.stringify(dir).slice(1, -1)));
    const fn = spec.node?.[c.fn] || ((m, a) => m[c.fn](...a));
    try {
      inspect(c.fn, fn(mod, args), bump, args, mod);
    } catch {
      bump(`${name}: threw`);
    }
  });
  spec.after?.();
  fs.rmSync(tmp, { recursive: true, force: true });
}

run('incompatibleMods', (_, r, b) => {
  if (!r) return b('incompatibleMods: null');
  b('incompatibleMods: report');
  for (const f of r.fixes) b(`incompatibleMods: fix ${f.kind}`);
  if (r.issues.some((i) => i.reason.includes('. '))) b('incompatibleMods: merged reasons');
  if (r.subtitle.startsWith('A leftover')) b('incompatibleMods: locked jar');
});
run('optionsVault', (fn, r, b) => {
  if (fn !== 'restoreOptions') return;
  for (const l of r.logs) b(`optionsVault: ${l.replace(/\d+/g, 'N').slice(0, 60)}`);
});
run('playtime', (_, r, b) => {
  for (const x of r) {
    if (x && typeof x === 'object' && x.totalMs > 0) b('playtime: getPlaytime with time');
    if (x && x.running) b('playtime: running session');
    if (typeof x === 'number' && x > 0) b('playtime: endSession counted');
  }
});
run('modOps', (_, r, b) => {
  for (const x of r) {
    if (x.ok?.result?.applied > 0) b('modOps: pending ops applied');
    if (x.ok?.result?.remaining > 0) b('modOps: ops left queued (locked/failed)');
    if (x.ok === true) b('modOps: true results');
  }
});
run('modSanitize', (fn, r, b, args, mod) => {
  if (fn === 'sanitizeModsForVersion') {
    if (r.result.disabled > 0) b('modSanitize: sanitize disabled jars');
    for (const l of r.logs) b(`modSanitize: log ${l.replace(/· [^·]+ · /, '· <jar> · ').replace(/\(?[\d.]+\)?$|for .*$/, '').slice(0, 70)}`);
  }
  if (fn === 'jarWrongForMcVersion' && r) {
    const info = mod.readFabricMod(args[0]);
    const byName = mod.filenameWrongFor(args[1], args[2] || path.basename(args[0]));
    const byRange = info.minecraft && mod.rangeWrongFor(args[1], info.minecraft);
    b(`modSanitize: jarWrong via ${byName ? 'file name' : byRange ? 'own range' : 'nested jar'}`);
  }
  if (fn === 'readFabricMod' && r.nested.length) b('modSanitize: read nested mods');
  if (fn === 'readFabricMod' && r.provides.length > 1) b('modSanitize: read provides');
  if (/WrongFor$/.test(fn)) b(`modSanitize: ${fn} ${r}`);
});
run('hudBridgeInject', (_, r, b) => {
  for (const x of r) {
    if (x?.result?.installed?.length) b('hud: installed jars');
    if (x?.result?.removed?.length) b('hud: removed jars (unsupported version)');
    if (x?.error) b('hud: ensure threw');
    if (x && typeof x === 'object' && 'stale' in x) b(`hud: bridge stale=${x.stale}`);
    for (const l of x?.logs || []) b(`hud: log ${l.replace(/·.*|Minecraft .*|: .*/, '').slice(0, 60)}`);
  }
});
run('gameFont', (fn, r, b, args) => {
  if (fn === 'state') return b(`gameFont: state id=${r.id}`);
  b(`gameFont: apply ${args[1]} → ${r.ok ? `ok ${r.id}` : 'not installed'}`);
  const opts = path.join(args[0], 'appdata', '.xclient', 'options.txt');
  if (r.ok && fs.existsSync(opts) && fs.statSync(opts).isFile()) {
    const t = fs.readFileSync(opts, 'utf8');
    if (/^incompatibleResourcePacks:.*\$&/m.test(t)) b('gameFont: kept a $& pack name');
    if (/\r/.test(t)) b('gameFont: options.txt with CR line ends');
  }
});
run('performance', (fn, r, b, args) => {
  const save = (x) => {
    if (x.applied?.parkedMods?.length) b('performance: save parked mods');
    if (x.applied?.camera?.ok) b('performance: save applied video options');
    if (x.applied?.modsToggledOff) b('performance: save mods toggled off');
    if (x.pinLauncher === false) b('performance: save pinLauncher kept (until reload)');
  };
  if (fn === 'saveSettings') save(r);
  if (fn === 'script') r.slice(1).forEach(save);
  if (fn === 'loadSettings') b(`performance: load enabled=${r.enabled} video=${r.applyVideoSettings} high=${r.highPriority}`);
  if (fn === 'applySodiumStutterFixes') b(`performance: sodium ${JSON.stringify(r)}`);
  if (fn === 'applyCameraStutterFixes') b(`performance: camera optionsChanged=${r.optionsChanged} sodium=${JSON.stringify(r.sodium)}`);
  if (fn === 'applyVideoOptions') b(`performance: video ${JSON.stringify(r)}`);
  if (fn === 'mergeJvmArgs') b(`performance: merge ${r.length > 20 ? 'with G1 tuning' : r.length > args[0]?.length ? 'diagnostics only' : 'unchanged'}`);
  if (/boosted/.test(fn)) b(`performance: ${fn} ${String(r) === String(args[0]) ? 'kept' : 'changed'}`);
});
run('skindex', (fn, r, b, args) => {
  if (fn === 'parse') {
    b(`skindex: parse ${r.length ? 'found skins' : 'none'}`);
    for (const it of r) {
      b(`skindex: title from ${/^Skin \d/.test(it.title) ? 'id' : args[0].includes(`alt="${it.title}`) || /&|'|"|<|  /.test(it.title) ? 'alt' : 'slug or alt'}`);
      if (/%/.test(it.iconUrl)) b('skindex: url percent-encoded');
    }
    const blocks = (args[0].match(/(?:😀){196,198}/gu) || []).map((s) => [...s].length);
    for (const n of blocks) b(`skindex: gap of ${n} emoji (${n * 2} units)`);
  }
  if (fn === 'detectHasMore') b(`skindex: hasMore=${r}`);
});
/**
 * Modules that talk to the mock server: tally the Node results run.cjs saved with
 * PARITY_DUMP=<dir> (node rust/parity/run.cjs perfMods with that variable set, then this).
 */
function fromDump(name, inspect) {
  const file = path.join(process.env.PARITY_DUMP || '', `${name}.json`);
  if (!process.env.PARITY_DUMP || !fs.existsSync(file)) return bump(`${name}: no dump (set PARITY_DUMP and run run.cjs first)`);
  const { cases, results } = JSON.parse(fs.readFileSync(file, 'utf8'));
  cases.forEach((c, i) => inspect(c.fn, results[i].ok, bump, c.args, results[i]));
}
const logKey = (l) => l.replace(/\d[\w.+-]*\.jar(\.disabled)?/gi, '<jar>').replace(/[\w.-]+\.jar(\.disabled)?/gi, '<jar>').replace(/\d[\d.]*/g, 'N').slice(0, 80);
fromDump('perfMods', (fn, r, b) => {
  if (!r || typeof r !== 'object') return;
  if (r.error) b(`perfMods: ${fn} ${r.error}`);
  const x = r.result;
  if (x?.installed?.length) b(`perfMods: ${fn} installed something`);
  if (x?.parked?.length) b(`perfMods: ${fn} parked jars`);
  if (x?.managed?.length) b(`perfMods: ${fn} managed jars kept`);
  if (x?.sodiumOk) b('perfMods: sodiumOk');
  if (x?.kept) b('perfMods: fabric api kept');
  for (const l of r.logs || []) b(`perfMods: log ${logKey(l)}`);
});
fromDump('modMigrate', (fn, r, b, args) => {
  if (fn === 'check' && r) {
    if (!r.ok) b(`modMigrate: check not ok${r.offline ? ` (offline: ${String(r.message).slice(0, 30)})` : ''}`);
    for (const m of r.mods || []) b(`modMigrate: check ${m.kind} ${m.status}${m.fromVersion ? ' (by hash)' : ''}`);
    if ((r.mods || []).some((m) => m.title === 'Sodium Pro' || m.title === 'Third')) b('modMigrate: check title from Modrinth');
  }
  if (fn === 'migrate' && r) {
    if (r.error) b('modMigrate: migrate threw');
    for (const u of r.result?.updated || []) b('modMigrate: migrate updated');
    for (const f of r.result?.failed || []) b(`modMigrate: migrate failed: ${f.message.replace(/'.*'|\S+$/, '…').slice(0, 50)}`);
  }
});
fromDump('modDownload', (fn, r, b) => {
  if (!r || typeof r !== 'object' || !('logs' in r)) return;
  if (r.error) b(`modDownload: ${fn} threw: ${r.error.slice(0, 40)}`);
  const x = r.result;
  if (x && typeof x === 'object') {
    if ('ok' in x) b(`modDownload: ${fn} ok=${x.ok}${x.offline ? ' offline' : ''}${x.partial ? ' partial' : ''}${x.skipped ? ' skipped' : ''}`);
    if (x.missingDeps?.length) b(`modDownload: ${fn} missingDeps`);
    if (x.files?.length > 2) b(`modDownload: ${fn} 3+ files (deps)`);
    if (x.downloaded > 0) b('modDownload: ensure installed deps');
  }
  if (typeof x === 'number' && x > 0) b('modDownload: placed jars');
  for (const l of r.logs) b(`modDownload: log ${l.replace(/ · .*| [A-Z0-9]+:.*|\(.*\)|\S+$/, '').slice(0, 60)}`);
});
fromDump('modpacks', (fn, r, b) => {
  if (fn !== 'installModpack' || !r) return;
  if (r.error) return b(`modpacks: threw ${r.error.slice(0, 40)}`);
  const x = r.result;
  b(`modpacks: ${x.kind}${x.loader ? ` ${x.loader}` : ''}${x.warning ? ' (warning)' : ''}`);
  if (x.downloaded) b(`modpacks: ${x.kind} downloaded files`);
  if (x.failed) b(`modpacks: ${x.kind} failed downloads`);
  if (x.skipped) b(`modpacks: ${x.kind} skipped files`);
  if (x.overrides) b(`modpacks: ${x.kind} overrides`);
  for (const l of r.logs) b(`modpacks: log ${l.replace(/ · .*|: .*| \d.*|CurseForge file .*/, '').slice(0, 50)}`);
});
fromDump('servers', (fn, r, b, args) => {
  if (fn === 'pingServerStatus' || fn === 'measureServerLatency') {
    if (!r) return b(`servers: ${fn} null`);
    if (fn === 'measureServerLatency') return b(`servers: measure via ${r.source}`);
    b(`servers: ping ok${r.icon ? ' +icon' : ''}${/\|/.test(r.description) ? ' (handshake echoed)' : ''}`);
    return;
  }
  if (fn === 'listServers' && r) {
    b(`servers: list ${r.servers.length ? 'with servers' : 'empty'}`);
    if (r.servers.some((s) => s.icon)) b('servers: list has icons');
  }
  if (fn === 'addServer' && r) b(`servers: add ${r.ok ? (r.alreadyExists ? 'exists' : 'added') : 'rejected'}${r.servers?.some((s) => s.icon) ? ' (icons)' : ''}`);
  if (fn === 'addServer' && r === undefined) b('servers: add threw');
  if (fn === 'quickPlayForVersion' && r) b(`servers: quickPlay ${r.type}`);
});
fromDump('javaRuntime', (fn, r, b, args) => {
  if (!['install', 'ensureTemurin', 'getJavaRequirement', 'findJdk25', 'findJavaInDir'].includes(fn)) return;
  if (fn === 'findJdk25' || fn === 'findJavaInDir') return b(`javaRuntime: ${fn} ${r ? `found ${String(r).split('\\').slice(-3).join('\\')}` : 'none'}`);
  if (fn === 'getJavaRequirement') {
    if (!r) return b('javaRuntime: requirement threw');
    const from = r.javaPath == null ? 'nothing' : /temurin/.test(r.javaPath) ? 'temurin' : /system-java/.test(r.javaPath) ? 'system' : r.programFilesJdk25 && r.javaPath === r.programFilesJdk25 ? 'program files' : 'local runtime';
    return b(`javaRuntime: requirement Java ${r.major} from ${from}`);
  }
  if (r?.error) return b(`javaRuntime: ${fn} error ${r.error.replace(/ for .*| \(.*|: .*/, '')}`);
  const x = r?.result;
  if (fn === 'install') b(`javaRuntime: install ${x.alreadyInstalled ? 'already there' : `installed ${x.component}`}`);
  if (fn === 'ensureTemurin') b(`javaRuntime: temurin ${x.updated ? 'updated' : x.message ? x.message.replace(/: .*/, '') : x.javaPath ? 'kept installed' : 'none'}${x.release ? ' +release' : ''}`);
  if (r?.progress?.length) b(`javaRuntime: ${fn} progress events`);
});
fromDump('shaders', (fn, r, b) => {
  if (fn === 'ensure' && r) {
    if (r.error) return b(`shaders: ensure threw`);
    const x = r.result;
    b(`shaders: ensure ${x.skipped ? 'skipped' : x.ok ? `ok ${x.installed.join('+')}` : `failed: ${x.message.slice(0, 45)}`}`);
    for (const l of r.logs) if (/updating|downloading/.test(l)) b(`shaders: log ${l.replace(/[\d.]+.*$/, '').slice(0, 50)}`);
  }
  if (fn === 'download' && r) b(`shaders: download ${r.ok ? 'ok' : r.error ? `error ${r.error.slice(0, 30)}` : r.message}`);
  if (fn === 'setActive' && r) b(`shaders: setActive ${r.message.replace(/^.* will load/, '<pack> will load')}`);
  if ((fn === 'list') && r) b(`shaders: list ${r.packs.length} packs, active=${Boolean(r.active)}, problem=${Boolean(r.loaderProblem)}`);
});
fromDump('cosmetics', (fn, r, b) => {
  if (r === undefined) return b(`cosmetics: ${fn} threw`);
  if (r?.threw) return b(`cosmetics: ${fn} threw ${r.threw.slice(0, 30)}`);
  const extra = r.entry ? (r.entry.reused ? ' (reused existing)' : ' (new entry)') : '';
  b(`cosmetics: ${fn} ${r.ok ? 'ok' : 'not ok'} ${String(r.message || '').replace(/“.*”/, '“…”').slice(0, 50)}${extra}`);
  if (fn === 'list' && r.capes?.some((c) => c.source === 'builtin')) b('cosmetics: list has the built-in cape');
  if (r.skins?.length > 100) b('cosmetics: big library (trim)');
});
fromDump('totem', (fn, r, b) => {
  if (r === undefined) return b(`totem: ${fn} threw`);
  if (fn === 'listPackTotems') return b(`totem: packs found ${r.packs.length ? `${Math.min(r.packs.length, 3)}+` : 0}${r.packs.some((p) => p.frames > 1) ? ' (animated)' : ''}`);
  if (fn === 'ensureTotemPack') return b(`totem: ensure enabled=${r.enabled}`);
  const m = String(r.message || '').replace(/·.*|\d[\d.]*s/g, '…').slice(0, 55);
  b(`totem: ${fn} ${r.ok ? 'ok' : 'not ok'} ${m}${r.needsClip ? ' [needsClip]' : ''}${r.textureFrames > 1 ? ' [animated]' : ''}${r.xTotem ? ' [x totem]' : ''}`);
});
fromDump('discs', (fn, r, b, args) => {
  if (['cleanDisplayName', 'parseFfmpegDuration', 'isYoutubeUrl', 'youtubeFailMessage'].includes(fn)) return b(`discs: ${fn} -> ${typeof r === 'string' ? (r ? 'text' : 'empty') : r}`);
  if (r === undefined) return b(`discs: ${fn} threw`);
  if (fn === 'ensureDiscPack') return b(`discs: ensure enabled=${r.enabled} count=${Math.min(r.count, 3)}${r.count > 3 ? '+' : ''}`);
  if (fn === 'previewDisc') return b(`discs: preview ${r.ok ? (String(r.preview).startsWith('data:audio/ogg') ? 'ogg' : 'other') : r.message}`);
  const m = String(r.message || '').replace(/^(Replaced|Saved) .*? as .*? ·/, '$1 … as … ·').replace(/^\S+ (plays|is back)/, '… $1').slice(0, 70);
  b(`discs: ${fn} ${r.ok ? 'ok' : 'not ok'} ${m}`);
  if (r.discs) {
    b(`discs: state custom=${Math.min(r.customCount, 3)}${r.customCount > 3 ? '+' : ''}`);
    if (r.discs.some((d) => d.icon)) b('discs: state has icons');
    if (r.discs.some((d) => d.source === 'youtube')) b('discs: state has a YouTube disc');
    if (r.discs.some((d) => d.playback === 'ears')) b('discs: state has an ears disc');
    if (r.discs.some((d) => d.volume !== 100)) b('discs: state has a volume change');
    if (r.discs.some((d) => d.sourceName && typeof d.sourceName !== 'string')) b('discs: state has a non-text name');
  }
});
console.log(Object.entries(tally).sort().map(([k, v]) => `${String(v).padStart(5)}  ${k}`).join('\n'));
