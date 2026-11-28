/**
 * Lightweight Windows foreground-window helpers for game-overlay focus checks.
 * Uses a cached PowerShell helper (user32 GetForegroundWindow).
 */
const { execFile } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const psHost = require('./psHost.cjs');

const helperPath = path.join(os.tmpdir(), 'xclient-fg-focus.ps1');

const HELPER_SCRIPT = `# X Client foreground PID + process-tree helper
$ErrorActionPreference = 'SilentlyContinue'
if (-not ('XClientFg' -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class XClientFg {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  public static uint Pid() {
    uint pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    return pid;
  }
}
"@
}
$mode = $args[0]
if ($mode -eq 'fg') {
  Write-Output ([XClientFg]::Pid())
  exit 0
}
$root = 0
[int]::TryParse([string]$args[1], [ref]$root) | Out-Null
$fg = [XClientFg]::Pid()
Write-Output $fg
if ($root -le 0) {
  Write-Output ''
  exit 0
}
$pids = New-Object 'System.Collections.Generic.HashSet[int]'
[void]$pids.Add($root)
try {
  $procs = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId
  $changed = $true
  while ($changed) {
    $changed = $false
    foreach ($p in $procs) {
      $ppid = [int]$p.ParentProcessId
      $procId = [int]$p.ProcessId
      if ($pids.Contains($ppid) -and -not $pids.Contains($procId)) {
        [void]$pids.Add($procId)
        $changed = $true
      }
    }
  }
} catch {}
Write-Output (($pids | Sort-Object) -join ',')
`;

let helperReady = false;

function ensureHelper() {
  if (helperReady && fs.existsSync(helperPath)) return;
  fs.writeFileSync(helperPath, HELPER_SCRIPT, 'utf8');
  helperReady = true;
}

async function runHelper(args, timeoutMs = 2500) {
  if (process.platform !== 'win32') return '';
  // Persistent host avoids a powershell.exe spawn + C# compile on every focus tick.
  const hosted = await psHost.request(args[0], Number(args[1]) || 0);
  if (hosted !== null) return hosted;
  return runHelperOnce(args, timeoutMs);
}

function runHelperOnce(args, timeoutMs) {
  return new Promise((resolve) => {
    try {
      ensureHelper();
    } catch {
      resolve('');
      return;
    }
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', helperPath, ...args],
      { windowsHide: true, timeout: timeoutMs, encoding: 'utf8' },
      (err, stdout) => {
        if (err) {
          resolve('');
          return;
        }
        resolve(String(stdout || '').trim());
      },
    );
  });
}

/**
 * @returns {Promise<number>} foreground process id, or 0
 */
async function getForegroundPid() {
  const out = await runHelper(['fg'], 1500);
  const pid = parseInt(String(out).split(/\r?\n/)[0], 10);
  return Number.isFinite(pid) && pid > 0 ? pid : 0;
}

/**
 * @param {number} rootPid
 * @returns {Promise<{ fgPid: number, relatedPids: number[], gameFocused: boolean }>}
 */
async function queryGameFocus(rootPid) {
  if (process.platform !== 'win32') {
    // Non-Windows: no reliable FG check here, treat running game as focused.
    return {
      fgPid: 0,
      relatedPids: rootPid ? [rootPid] : [],
      gameFocused: Boolean(rootPid),
    };
  }
  if (!rootPid) {
    return { fgPid: 0, relatedPids: [], gameFocused: false };
  }
  const out = await runHelper(['tree', String(rootPid)], 3500);
  const lines = String(out || '')
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  const fgPid = parseInt(lines[0], 10) || 0;
  const relatedPids = String(lines[1] || '')
    .split(',')
    .map((s) => parseInt(s, 10))
    .filter((n) => Number.isFinite(n) && n > 0);
  if (!relatedPids.includes(rootPid)) relatedPids.push(rootPid);
  const gameFocused = fgPid > 0 && relatedPids.includes(fgPid);
  return { fgPid, relatedPids, gameFocused };
}

module.exports = {
  getForegroundPid,
  queryGameFocus,
};
