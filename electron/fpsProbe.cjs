/**
 * Sample real Minecraft window presents by BitBlt hash-differencing the game HWND.
 * Not the Electron overlay rAF, tied to getGamePid()'s main window client area.
 */
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const helperPath = path.join(os.tmpdir(), 'xclient-fps-probe-v2.ps1');

const HELPER_SCRIPT = `# X Client Minecraft window FPS probe (BitBlt frame-change sampling)
$ErrorActionPreference = 'SilentlyContinue'
if (-not ('XClientFps' -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Diagnostics;

public static class XClientFps {
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr hWnd);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);
  [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hWnd);
  [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hWnd, IntPtr hDC);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr hdc);
  [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleBitmap(IntPtr hdc, int nWidth, int nHeight);
  [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr hdc, IntPtr hgdiobj);
  [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr hdcDest, int x, int y, int cx, int cy, IntPtr hdcSrc, int x1, int y1, uint rop);
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr hObject);
  [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr hdc);
  [DllImport("gdi32.dll")] static extern int GetBitmapBits(IntPtr hbmp, int cbBuffer, byte[] lpvBits);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hWnd);

  public const uint SRCCOPY = 0x00CC0020;
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left, Top, Right, Bottom; }

  public static IntPtr FindMainWindow(uint targetPid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((hWnd, lParam) => {
      uint pid = 0;
      GetWindowThreadProcessId(hWnd, out pid);
      if (pid != targetPid) return true;
      if (!IsWindowVisible(hWnd) || IsIconic(hWnd)) return true;
      if (GetWindowTextLength(hWnd) <= 0) return true;
      found = hWnd;
      return false;
    }, IntPtr.Zero);
    return found;
  }

  static ulong HashBits(byte[] bits, int len) {
    ulong h = 14695981039346656037UL;
    int step = Math.Max(1, len / 2048);
    for (int i = 0; i < len; i += step) {
      h ^= bits[i];
      h *= 1099511628211UL;
    }
    return h;
  }

  public static int SampleFps(uint pid, int sampleMs) {
    IntPtr hwnd = FindMainWindow(pid);
    if (hwnd == IntPtr.Zero) return -1;
    RECT rc;
    if (!GetClientRect(hwnd, out rc)) return -1;
    int cw = rc.Right - rc.Left;
    int ch = rc.Bottom - rc.Top;
    if (cw < 32 || ch < 32) return -1;

    int sw = 96;
    int sh = 54;
    int sx = Math.Max(0, (cw - sw) / 2);
    int sy = Math.Max(0, (ch - sh) / 3);

    IntPtr hdcWin = GetDC(hwnd);
    if (hdcWin == IntPtr.Zero) return -1;
    IntPtr hdcMem = CreateCompatibleDC(hdcWin);
    IntPtr hbmp = CreateCompatibleBitmap(hdcWin, sw, sh);
    IntPtr old = SelectObject(hdcMem, hbmp);
    byte[] buf = new byte[sw * sh * 4];
    int changes = 0;
    int samples = 0;
    ulong last = 0;
    bool haveLast = false;
    var swatch = Stopwatch.StartNew();
    while (swatch.ElapsedMilliseconds < sampleMs) {
      BitBlt(hdcMem, 0, 0, sw, sh, hdcWin, sx, sy, SRCCOPY);
      int got = GetBitmapBits(hbmp, buf.Length, buf);
      if (got > 0) {
        ulong h = HashBits(buf, got);
        if (haveLast && h != last) changes++;
        last = h;
        haveLast = true;
        samples++;
      }
      // ~120 Hz sample cadence
      System.Threading.Thread.Sleep(8);
    }
    SelectObject(hdcMem, old);
    DeleteObject(hbmp);
    DeleteDC(hdcMem);
    ReleaseDC(hwnd, hdcWin);

    if (samples < 4) return -1;
    double seconds = Math.Max(0.001, swatch.Elapsed.TotalSeconds);
    // changes ≈ presents-1 in the window; scale to per-second
    int fps = (int)Math.Round(changes / seconds);
    if (fps < 0) fps = 0;
    if (fps > 1000) fps = 1000;
    return fps;
  }
}
"@
}
$procId = 0
[uint]::TryParse([string]$args[0], [ref]$procId) | Out-Null
if ($procId -le 0) { Write-Output 'fps:-1'; exit 1 }
while ($true) {
  try {
    $v = [XClientFps]::SampleFps($procId, 500)
    Write-Output ("fps:" + $v)
  } catch {
    Write-Output 'fps:-1'
  }
  [Console]::Out.Flush()
}
`;

let helperReady = false;
/** @type {import('child_process').ChildProcess | null} */
let child = null;
let lastFps = null;
/** @type {number[]} */
let avgWindow = [];
let runningPid = 0;

function ensureHelper() {
  if (helperReady && fs.existsSync(helperPath)) return;
  fs.writeFileSync(helperPath, HELPER_SCRIPT, 'utf8');
  helperReady = true;
}

function smoothed() {
  if (!avgWindow.length) return null;
  const sum = avgWindow.reduce((a, b) => a + b, 0);
  return Math.round(sum / avgWindow.length);
}

function stopFpsProbe() {
  const proc = child;
  child = null;
  runningPid = 0;
  lastFps = null;
  avgWindow = [];
  if (!proc) return;
  const pid = proc.pid;
  try {
    proc.kill();
  } catch {
    /* ignore */
  }
  if (process.platform === 'win32' && pid) {
    try {
      spawn('taskkill', ['/PID', String(pid), '/T', '/F'], {
        detached: true,
        stdio: 'ignore',
        windowsHide: true,
      }).unref();
    } catch {
      /* ignore */
    }
  }
}

/**
 * @param {number | null | undefined} pid
 * @param {{ onFps?: (fps: number | null) => void }} [opts]
 */
function startFpsProbe(pid, opts = {}) {
  const onFps = typeof opts.onFps === 'function' ? opts.onFps : () => {};
  if (process.platform !== 'win32' || !pid) {
    stopFpsProbe();
    onFps(null);
    return;
  }
  if (child && runningPid === pid) return;

  stopFpsProbe();
  runningPid = pid;
  try {
    ensureHelper();
  } catch {
    onFps(null);
    return;
  }

  child = spawn(
    'powershell.exe',
    ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', helperPath, String(pid)],
    { windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] },
  );

  let buf = '';
  child.stdout.setEncoding('utf8');
  child.stdout.on('data', (chunk) => {
    buf += chunk;
    const lines = buf.split(/\r?\n/);
    buf = lines.pop() || '';
    for (const line of lines) {
      const m = /^fps:(-?\d+)/.exec(String(line).trim());
      if (!m) continue;
      const raw = parseInt(m[1], 10);
      if (!Number.isFinite(raw) || raw < 0) {
        lastFps = null;
        avgWindow = [];
        onFps(null);
        continue;
      }
      avgWindow.push(raw);
      if (avgWindow.length > 3) avgWindow.shift();
      lastFps = smoothed();
      onFps(lastFps);
    }
  });

  child.on('exit', () => {
    if (runningPid === pid) {
      child = null;
      lastFps = null;
      avgWindow = [];
      onFps(null);
    }
  });
}

function getLastFps() {
  return lastFps;
}

module.exports = {
  startFpsProbe,
  stopFpsProbe,
  getLastFps,
};
