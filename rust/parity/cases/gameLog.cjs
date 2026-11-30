/**
 * launchGame.cjs's log side vs xclient_core::game_log: appending game output (line splitting,
 * levels, hidden session tokens, the 8000-line cap), Copy logs (latest.log, X Client's lines,
 * crash reports, kill lines), crash reports and the log tail, the progress payload, and the
 * extra-arguments / environment parsers.
 *
 * Electron is a stub (windows record what they're sent, the clipboard what's copied); the clock
 * and Math.random are fixed. Args are [dir, steps].
 */
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;

async function run(_m, [dir, steps]) {
  const file = path.join(ROOT, 'electron', 'launchGame.cjs');
  const electronPath = require.resolve('electron', { paths: [path.join(ROOT, 'electron')] });
  const events = [];
  let clip = null;
  const electron = {
    app: { getPath: () => path.join(dir, 'appdata') },
    BrowserWindow: { getAllWindows: () => [{ webContents: { send: (ch, payload) => events.push([ch, payload ?? null]) } }] },
    clipboard: { writeText: (t) => (clip = t) },
  };
  const realElectron = require.cache[electronPath];
  require.cache[electronPath] = { id: electronPath, filename: electronPath, loaded: true, exports: electron };
  delete require.cache[file];
  const m = require(file);
  const t = m.__test;
  const real = { Date: global.Date, random: Math.random };
  let now = NOW;
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [now]));
    }
    static now() {
      return now;
    }
  };
  Math.random = () => 0.5;
  const game = path.join(dir, 'game');
  const out = [];
  try {
    for (const s of steps) {
      let r = null;
      switch (s.op) {
        case 'append':
          m.appendLog(s.text, s.level);
          break;
        case 'many':
          for (let i = 0; i < s.n; i++) m.appendLog(`line ${i}`);
          events.splice(0);
          break;
        case 'logs':
          r = m.getLogs();
          r = r.length > 50 ? { count: r.length, first: r.slice(0, 3), last: r.slice(-3) } : r;
          break;
        case 'clear':
          m.clearLogs();
          break;
        case 'copy':
          clip = null;
          r = { ...m.copyLogs(s.opts), text: clip };
          break;
        case 'classify':
          r = s.texts.map((x) => t.classifyLogLine(x));
          break;
        case 'redact':
          r = s.texts.map((x) => t.redactSecrets(x));
          break;
        case 'kill':
          r = s.texts.map((x) => t.isKillLogLine(x));
          break;
        case 'args':
          r = s.raws.map((x) => t.parseArgString(x));
          break;
        case 'env':
          r = s.raws.map((x) => t.parseEnvString(x));
          break;
        case 'crash':
          r = t.readNewestCrashReport(game, s.since);
          break;
        case 'tail':
          r = t.readLatestLogTail(game, s.max);
          break;
        case 'progress':
          t.broadcastLaunchProgress(s.percent, s.message);
          break;
        case 'advance':
          now += s.ms;
          break;
        default:
          throw new Error(`unknown op ${s.op}`);
      }
      out.push([r ?? null, events.splice(0)]);
    }
  } finally {
    m.clearLogs();
    global.Date = real.Date;
    Math.random = real.random;
    delete require.cache[file];
    if (realElectron) require.cache[electronPath] = realElectron;
    else delete require.cache[electronPath];
  }
  return out;
}

const LINES = [
  '[12:00:00] [Render thread/INFO]: Loading',
  '[12:00:01] [main/WARN]: Something odd',
  'java.lang.NullPointerException: x',
  'ERROR here',
  'errors are fine',
  'Debug mode',
  'debugging',
  'FATAL: no',
  'severe!',
  'warning: hot',
  'prewarn',
  '[X Client] Writing log',
  '---- Minecraft Crash Report ----',
  'Minecraft crashed!',
  '----- BEGIN CRASH REPORT -----',
  'Steve was slain by Zombie',
  'Alex fell from a high place',
  "Notch didn't want to live in the same world as Herobrine",
  '[CHAT] Bob killed Carl',
  '[System] [CHAT] ok died?',
  'deathless run',
  'He DIED',
  'Éric was SLAIN by ſkeleton',
  'eliminated_by',
  '--accessToken eyJabc.def --uuid 123 --xuid 2535 --clientId abc --version 1.21',
  '--accessToken\teyJ --accessTokenX y',
  '--ACCESSTOKEN z',
  '--xuid   2535 --clientId		abc',
  '',
  'ünïcödé ✓ 😀',
];

module.exports = {
  name: 'gameLog',
  module: 'launchGame.cjs',
  node: { run },
  // The random part of each entry's id (Math.random is fixed, but its base-36 text isn't worth
  // porting for an id nobody reads).
  normalizeText: (s) => s.replace(/("id":\s*\\*"\d+-\d+-)[0-9a-z]*/g, '$1<r>'),
  cases(r, count) {
    const out = [];
    const add = (steps, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', steps], fixture });
    const X = 'appdata/.xclient';

    add([{ op: 'classify', texts: LINES }, { op: 'redact', texts: LINES }, { op: 'kill', texts: LINES }]);
    const RAWS = [undefined, null, '', '   ', '-Xmx4G -Xms1G', ' -Da="b c"  -De=\'f g\' x', '"unterminated arg', 'a""b c\'\'d', 'tab\tsep\nnew\u00a0nbsp\u2028ls', '"" \'\'', 5, ['-a', '-b'], '--x=1   --y="2 3"'];
    add([{ op: 'args', raws: RAWS }]);
    const ENVS = [undefined, '', 'A=1', 'A=1;B=2\nC = 3 \r\nD==4', '#C=1\n=nokey\nnoeq\n E =  x y ', 'A=1;A=2', '2=two;1=one;b=bee', ';;;\n\n', 'PATH=C:\\x;y', 'K=v=w', 7];
    add([{ op: 'env', raws: ENVS }]);
    for (const p of [undefined, null, 0, 12.5, 12.4, '33', -5, 150, 'x', NaN, [7], { a: 1 }, true]) {
      for (const msg of [undefined, '', 'Downloading', 0, 'x'.repeat(3), ['a']]) add([{ op: 'progress', percent: p, message: msg }]);
    }
    // Appending: mixed line endings, trailing newlines, levels, tokens, null / numbers.
    const appendTexts = [
      'one\ntwo\r\nthree\rfour',
      'trailing\n',
      'mid\n\nblank\n',
      '\n',
      '',
      '--accessToken secret --version x\n[12:00] [main/ERROR]: bad',
      'Sound engine started',
      5,
      null,
      undefined,
      ['a', 'b'],
      LINES.join('\n'),
    ];
    for (const text of appendTexts) for (const level of [undefined, '', 'warn', 'info']) add([{ op: 'append', text, level }, { op: 'logs' }]);
    add([{ op: 'append', text: 'a' }, { op: 'advance', ms: 5 }, { op: 'append', text: 'b\nc' }, { op: 'clear' }, { op: 'append', text: 'd' }, { op: 'logs' }]);
    add([{ op: 'many', n: 8005 }, { op: 'append', text: 'last' }, { op: 'logs' }]);
    // Copy logs: with and without latest.log, X Client lines, crash reports, kill lines.
    const LATEST = ['[main/INFO] start', 'Steve was slain by Zombie', '[X Client] in file', '', 'Bob died', 'end'].join('\r\n');
    const CRASH = '---- Minecraft Crash Report ----\nTime: now\n';
    const fixtures = [
      {},
      { [`${X}/logs/latest.log`]: LATEST },
      { [`${X}/logs/latest.log`]: '' },
      { [`${X}/logs/latest.log`]: { dir: true } },
      { [`${X}/logs/latest.log`]: LATEST, [`${X}/crash-reports/crash-1.txt`]: CRASH },
      { [`${X}/logs/latest.log`]: `${LATEST}\n----- BEGIN CRASH REPORT -----`, [`${X}/crash-reports/crash-1.txt`]: CRASH },
      { [`${X}/crash-reports/crash-1.txt`]: '' },
      { [`${X}/crash-reports/crash-1.txt`]: { dir: true }, [`${X}/crash-reports/b.log`]: { text: 'B', mtime: 1_700_000_000 } },
    ];
    for (const fx of fixtures) {
      for (const opts of [undefined, {}, { killOnly: true }, { killOnly: 1 }]) {
        add([{ op: 'append', text: '[X Client] Launching\nSteve was slain by Zombie\nplain line\nMinecraft crashed hard\n\nBob died' }, { op: 'copy', opts }], fx);
      }
      add([{ op: 'copy', opts: {} }], fx);
    }
    // Crash reports and log tails in the game folder.
    const G = 'game';
    const crashSets = [
      {},
      { [`${G}/crash-reports`]: 'a file' },
      { [`${G}/crash-reports/a.txt`]: { text: 'A', mtime: 1_759_999_000 }, [`${G}/crash-reports/b.LOG`]: { text: 'B', mtime: 1_759_999_500 }, [`${G}/crash-reports/c.json`]: { text: 'C', mtime: 1_760_000_000 } },
      { [`${G}/crash-reports/old.txt`]: { text: 'old', mtime: 1_759_990_000 } },
      { [`${G}/crash-reports/x.txt`]: { text: 'same', mtime: 1_759_999_000 }, [`${G}/crash-reports/A.txt`]: { text: 'same2', mtime: 1_759_999_000 } },
    ];
    for (const fx of crashSets) for (const since of [undefined, 0, NOW, NOW - 2_000_000, 1_759_999_500_000 + 2000, 1_759_999_500_000 + 2001]) add([{ op: 'crash', since }], fx);
    const tails = [
      {},
      { [`${G}/logs/latest.log`]: 'a\r\nb\nc\r\n' },
      { [`${G}/logs/debug.log`]: Array.from({ length: 200 }, (_, i) => `d${i}`).join('\n') },
      { [`${G}/logs/latest.log`]: { dir: true }, [`${G}/logs/debug.log`]: 'fallback' },
      { [`${G}/logs/latest.log`]: '' },
    ];
    for (const fx of tails) for (const max of [undefined, 1, 3, 120, 0]) add([{ op: 'tail', max }], fx);

    // Random output streams.
    const n = Math.max(30, Math.floor(count / 10));
    for (let i = 0; i < n; i++) {
      const steps = [];
      for (let k = 0; k < 1 + r.int(5); k++) {
        const parts = Array.from({ length: 1 + r.int(5) }, () => r.pick(LINES));
        const sep = r.pick(['\n', '\r\n', '\r']);
        steps.push({ op: 'append', text: parts.join(sep) + (r.chance(0.5) ? sep : ''), level: r.chance(0.2) ? 'error' : undefined });
        if (r.chance(0.2)) steps.push({ op: 'advance', ms: r.int(3000) });
      }
      steps.push({ op: 'logs' }, { op: 'copy', opts: { killOnly: r.chance(0.5) } });
      add(steps, r.chance(0.5) ? r.pick(fixtures) : {});
    }
    return out;
  },
};
