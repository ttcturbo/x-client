/**
 * Persistent PowerShell host for the Win32 helpers in winFocus.cjs / winInput.cjs.
 *
 * Spawning powershell.exe + Add-Type (a C# compile) per call costs ~0.3–1s of CPU,
 * and the in-game focus watch used to do that every 750ms. This keeps ONE helper
 * process alive while requests keep coming, compiles the types once, and answers
 * line-based requests over stdin/stdout. It exits on its own after a short idle
 * period (or when our stdin closes). Callers fall back to the one-shot helpers
 * when request() resolves null.
 */
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const FG_CS = `using System;
using System.Runtime.InteropServices;
public static class XClientFg {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  public static uint Pid() {
    uint pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    return pid;
  }
}`;

const INPUT_CS = `using System;
using System.Text;
using System.Runtime.InteropServices;
public static class XClientInput {
  public const int VK_ESCAPE = 0x1B;
  public const uint KEYEVENTF_KEYUP = 0x0002;
  public const uint INPUT_KEYBOARD = 1;
  public const int SW_RESTORE = 9;

  [StructLayout(LayoutKind.Sequential)]
  public struct KEYBDINPUT {
    public ushort wVk;
    public ushort wScan;
    public uint dwFlags;
    public uint time;
    public IntPtr dwExtraInfo;
  }

  [StructLayout(LayoutKind.Explicit)]
  public struct INPUTUNION {
    [FieldOffset(0)] public KEYBDINPUT ki;
  }

  [StructLayout(LayoutKind.Sequential)]
  public struct INPUT {
    public uint type;
    public INPUTUNION u;
  }

  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left, Top, Right, Bottom; }

  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern int GetWindowTextLength(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
  [DllImport("user32.dll")] public static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

  public static IntPtr FindMainWindow(uint targetPid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((hWnd, lParam) => {
      uint pid = 0;
      GetWindowThreadProcessId(hWnd, out pid);
      if (pid != targetPid) return true;
      if (!IsWindowVisible(hWnd)) return true;
      if (GetWindowTextLength(hWnd) <= 0) return true;
      found = hWnd;
      return false;
    }, IntPtr.Zero);
    return found;
  }

  public static bool FocusPid(uint pid) {
    IntPtr h = FindMainWindow(pid);
    if (h == IntPtr.Zero) return false;
    if (IsIconic(h)) ShowWindow(h, SW_RESTORE);
    return SetForegroundWindow(h);
  }

  public static void SendEscape() {
    INPUT[] inputs = new INPUT[2];
    inputs[0].type = INPUT_KEYBOARD;
    inputs[0].u.ki.wVk = VK_ESCAPE;
    inputs[1].type = INPUT_KEYBOARD;
    inputs[1].u.ki.wVk = VK_ESCAPE;
    inputs[1].u.ki.dwFlags = KEYEVENTF_KEYUP;
    SendInput(2, inputs, Marshal.SizeOf(typeof(INPUT)));
  }

  public static void SendKey(ushort vk) {
    INPUT[] inputs = new INPUT[2];
    inputs[0].type = INPUT_KEYBOARD;
    inputs[0].u.ki.wVk = vk;
    inputs[1].type = INPUT_KEYBOARD;
    inputs[1].u.ki.wVk = vk;
    inputs[1].u.ki.dwFlags = KEYEVENTF_KEYUP;
    SendInput(2, inputs, Marshal.SizeOf(typeof(INPUT)));
  }

  public static string WindowBounds(uint pid) {
    IntPtr h = FindMainWindow(pid);
    if (h == IntPtr.Zero) return "";
    RECT rc;
    if (!GetWindowRect(h, out rc)) return "";
    int w = rc.Right - rc.Left;
    int hgt = rc.Bottom - rc.Top;
    if (w < 32 || hgt < 32) return "";
    return rc.Left + "," + rc.Top + "," + w + "," + hgt;
  }
}`;

// Request: "<id> <mode> <arg>"  →  Response: "<id>\t<lines joined by |>"
const SERVER_SCRIPT = `# X Client persistent Win32 helper host
$ErrorActionPreference = 'SilentlyContinue'
Add-Type @"
${FG_CS}
"@
Add-Type @"
${INPUT_CS}
"@
function Get-Tree([int]$root) {
  $pids = New-Object 'System.Collections.Generic.HashSet[int]'
  [void]$pids.Add($root)
  try {
    $procs = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId
    $changed = $true
    while ($changed) {
      $changed = $false
      foreach ($p in $procs) {
        $ppid = [int]$p.ParentProcessId
        $cpid = [int]$p.ProcessId
        if ($pids.Contains($ppid) -and -not $pids.Contains($cpid)) {
          [void]$pids.Add($cpid)
          $changed = $true
        }
      }
    }
  } catch {}
  return (($pids | Sort-Object) -join ',')
}
$stdin = [Console]::In
$stdout = [Console]::Out
[Console]::WriteLine('ready')
while ($true) {
  $line = $stdin.ReadLine()
  if ($null -eq $line) { break }
  $parts = $line.Split(' ')
  if ($parts.Length -lt 2) { continue }
  $id = $parts[0]
  $mode = $parts[1]
  $n = 0
  if ($parts.Length -ge 3) { [int]::TryParse($parts[2], [ref]$n) | Out-Null }
  $k = 0
  if ($parts.Length -ge 4) { [int]::TryParse($parts[3], [ref]$k) | Out-Null }
  $out = ''
  try {
    switch ($mode) {
      'fg' { $out = [string][XClientFg]::Pid() }
      'tree' {
        $fg = [XClientFg]::Pid()
        if ($n -le 0) { $out = [string]$fg } else { $out = [string]$fg + '|' + (Get-Tree $n) }
      }
      'escape' { [XClientInput]::SendEscape() }
      'focus-escape' {
        $ok = $false
        if ($n -gt 0) { $ok = [XClientInput]::FocusPid([uint32]$n) }
        if ($ok) { Start-Sleep -Milliseconds 25; [XClientInput]::SendEscape(); $out = '1' } else { $out = '0' }
      }
      'focus' {
        if ($n -gt 0 -and [XClientInput]::FocusPid([uint32]$n)) { $out = '1' } else { $out = '0' }
      }
      'focus-key' {
        $ok = $false
        if ($n -gt 0 -and $k -gt 0 -and $k -lt 256) { $ok = [XClientInput]::FocusPid([uint32]$n) }
        if ($ok) { Start-Sleep -Milliseconds 25; [XClientInput]::SendKey([uint16]$k); $out = '1' } else { $out = '0' }
      }
      'bounds' { if ($n -gt 0) { $out = [XClientInput]::WindowBounds([uint32]$n) } }
    }
  } catch { $out = '' }
  $stdout.WriteLine($id + [char]9 + $out)
  $stdout.Flush()
}
`;

const scriptPath = path.join(os.tmpdir(), 'xclient-ps-host-v1.ps1');
const IDLE_EXIT_MS = 20000;

/** @type {import('child_process').ChildProcess | null} */
let child = null;
/** True once the host failed to start, stop retrying and use one-shot helpers. */
let broken = false;
let nextId = 1;
let buf = '';
/** @type {Map<string, { resolve: (v: string | null) => void, timer: NodeJS.Timeout }>} */
const pending = new Map();
/** @type {NodeJS.Timeout | null} */
let idleTimer = null;

function failAll() {
  for (const { resolve, timer } of pending.values()) {
    clearTimeout(timer);
    resolve(null);
  }
  pending.clear();
}

function stop() {
  if (idleTimer) {
    clearTimeout(idleTimer);
    idleTimer = null;
  }
  const c = child;
  child = null;
  buf = '';
  failAll();
  if (c) {
    try {
      c.stdin?.end();
    } catch {
      /* ignore */
    }
    try {
      c.kill();
    } catch {
      /* ignore */
    }
  }
}

function armIdle() {
  if (idleTimer) clearTimeout(idleTimer);
  idleTimer = setTimeout(() => {
    idleTimer = null;
    if (!pending.size) stop();
    else armIdle();
  }, IDLE_EXIT_MS);
}

function ensureChild() {
  if (child) return child;
  if (broken || process.platform !== 'win32') return null;
  try {
    fs.writeFileSync(scriptPath, SERVER_SCRIPT, 'utf8');
    const c = spawn(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', scriptPath],
      { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] },
    );
    let ready = false;
    c.stdout.setEncoding('utf8');
    c.stdout.on('data', (chunk) => {
      if (child !== c) return;
      buf += chunk;
      let nl;
      while ((nl = buf.indexOf('\n')) >= 0) {
        const line = buf.slice(0, nl).replace(/\r$/, '');
        buf = buf.slice(nl + 1);
        const tab = line.indexOf('\t');
        if (line === 'ready') ready = true;
        if (tab < 0) continue;
        const entry = pending.get(line.slice(0, tab));
        if (!entry) continue;
        pending.delete(line.slice(0, tab));
        clearTimeout(entry.timer);
        entry.resolve(line.slice(tab + 1).split('|').join('\n'));
      }
    });
    c.on('error', () => {
      broken = true;
      if (child === c) stop();
    });
    c.on('exit', () => {
      // Died before compiling its types (policy / AV block): stop respawning it.
      // (stop() clears `child` first, so our own kills don't count.)
      if (!ready && child === c) broken = true;
      if (child === c) {
        child = null;
        buf = '';
        failAll();
      }
    });
    c.stdin.on('error', () => {
      /* host died mid-write: exit handler fails pending requests */
    });
    child = c;
    return c;
  } catch {
    broken = true;
    return null;
  }
}

/**
 * @param {string} mode fg | tree | focus | focus-escape | focus-key | bounds | escape
 * @param {number} [arg]
 * @param {number} [timeoutMs]
 * @param {number} [arg2] second number (focus-key: the virtual-key code)
 * @returns {Promise<string | null>} trimmed output, or null when the host is unavailable
 */
function request(mode, arg = 0, timeoutMs = 4000, arg2 = 0) {
  const c = ensureChild();
  if (!c || !c.stdin || c.stdin.destroyed) return Promise.resolve(null);
  armIdle();
  return new Promise((resolve) => {
    const id = String(nextId++);
    const timer = setTimeout(() => {
      pending.delete(id);
      // A wedged host would stall every later request, restart it next time.
      stop();
      resolve('');
    }, timeoutMs);
    pending.set(id, { resolve: (v) => resolve(v == null ? null : v.trim()), timer });
    try {
      c.stdin.write(`${id} ${mode} ${Math.trunc(Number(arg) || 0)} ${Math.trunc(Number(arg2) || 0)}\n`);
    } catch {
      pending.delete(id);
      clearTimeout(timer);
      resolve(null);
    }
  });
}

module.exports = { request, stop };
