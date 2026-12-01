/**
 * Live check of xclient_core::win32 against winFocus.cjs / winInput.cjs (the PowerShell host)
 * on this machine: the foreground process, a process tree we start ourselves (cmd → ping and
 * its console host), and main window bounds of Explorer and of the foreground app.
 * Read-only: nothing is focused and no key is sent.
 *
 *   node rust/parity/live/win32.cjs
 */
const path = require('path');
const { spawn, execFileSync } = require('child_process');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const exe = path.join(process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target'), 'debug', 'xclient-parity.exe');

function rust(calls) {
  const out = execFileSync(exe, [], { input: JSON.stringify(calls), encoding: 'utf8' });
  return JSON.parse(out).map((r) => ('ok' in r ? r.ok : r));
}

function pidsOf(image) {
  const out = execFileSync('tasklist', ['/FI', `IMAGENAME eq ${image}`, '/FO', 'CSV', '/NH'], { encoding: 'utf8' });
  return out.split(/\r?\n/).map((l) => parseInt((l.split('","')[1] || '').replace(/"/g, ''), 10)).filter((n) => n > 0);
}

(async () => {
  const winFocus = require(path.join(ROOT, 'electron', 'winFocus.cjs'));
  const winInput = require(path.join(ROOT, 'electron', 'winInput.cjs'));
  const psHost = require(path.join(ROOT, 'electron', 'psHost.cjs'));
  const tree = spawn('cmd.exe', ['/c', 'ping -n 30 127.0.0.1 >nul'], { windowsHide: true, stdio: 'ignore' });
  await new Promise((r) => setTimeout(r, 1500));
  const explorer = pidsOf('explorer.exe')[0] || 0;
  // Warm the PowerShell host first so both sides answer close together.
  await winFocus.getForegroundPid();
  const fg = await winFocus.getForegroundPid();
  const node = {
    fg,
    tree: await winFocus.queryGameFocus(tree.pid),
    none: await winFocus.queryGameFocus(0),
    explorer: await winInput.getMainWindowBounds(explorer),
    fgBounds: await winInput.getMainWindowBounds(fg),
    missing: await winInput.getMainWindowBounds(4),
  };
  const [rfg, rtree, rnone, rexp, rfgb, rmiss] = rust([
    { fn: 'win32.foregroundPid', args: [] },
    { fn: 'win32.queryGameFocus', args: [tree.pid] },
    { fn: 'win32.queryGameFocus', args: [0] },
    { fn: 'win32.mainWindowBounds', args: [explorer] },
    { fn: 'win32.mainWindowBounds', args: [fg] },
    { fn: 'win32.mainWindowBounds', args: [4] },
  ]);
  const got = { fg: rfg, tree: rtree, none: rnone, explorer: rexp, fgBounds: rfgb, missing: rmiss };
  tree.kill();
  psHost.stop();
  let bad = 0;
  for (const k of Object.keys(node)) {
    const same = JSON.stringify(node[k]) === JSON.stringify(got[k]);
    if (!same) bad++;
    console.log(`${same ? 'same' : 'DIFF'} ${k}: node ${JSON.stringify(node[k])}${same ? '' : ` rust ${JSON.stringify(got[k])}`}`);
  }
  console.log(bad ? `FAIL win32: ${bad} differ` : 'PASS win32: all match');
  process.exit(bad ? 1 : 0);
})();
