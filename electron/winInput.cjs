/**
 * Windows helpers: focus a process main window + synthesize Escape (pause/unpause MC).
 */
const { execFile } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');
const psHost = require('./psHost.cjs');

const helperPath = path.join(os.tmpdir(), 'xclient-win-input-v4.ps1');

const HELPER_SCRIPT = `# X Client focus + Escape SendInput + window bounds helper
$ErrorActionPreference = 'SilentlyContinue'
if (-not ('XClientInput' -as [type])) {
Add-Type @"
using System;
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
}
"@
}
$mode = $args[0]
if ($mode -eq 'escape') {
  [XClientInput]::SendEscape()
  exit 0
}
if ($mode -eq 'focus-escape') {
  $procId = 0
  [uint]::TryParse([string]$args[1], [ref]$procId) | Out-Null
  $ok = $false
  if ($procId -gt 0) { $ok = [XClientInput]::FocusPid($procId) }
  if ($ok) {
    Start-Sleep -Milliseconds 25
    [XClientInput]::SendEscape()
    Write-Output '1'
  } else {
    Write-Output '0'
  }
  exit 0
}
if ($mode -eq 'focus-key') {
  $procId = 0
  $vk = 0
  [uint]::TryParse([string]$args[1], [ref]$procId) | Out-Null
  [int]::TryParse([string]$args[2], [ref]$vk) | Out-Null
  if ($procId -gt 0 -and $vk -gt 0 -and $vk -lt 256 -and [XClientInput]::FocusPid($procId)) {
    Start-Sleep -Milliseconds 25
    [XClientInput]::SendKey([uint16]$vk)
    Write-Output '1'
  } else { Write-Output '0' }
  exit 0
}
if ($mode -eq 'focus') {
  $procId = 0
  [uint]::TryParse([string]$args[1], [ref]$procId) | Out-Null
  if ($procId -gt 0) {
    if ([XClientInput]::FocusPid($procId)) { Write-Output '1' } else { Write-Output '0' }
  } else { Write-Output '0' }
  exit 0
}
if ($mode -eq 'bounds') {
  $procId = 0
  [uint]::TryParse([string]$args[1], [ref]$procId) | Out-Null
  if ($procId -gt 0) {
    Write-Output ([XClientInput]::WindowBounds($procId))
  }
  exit 0
}
`;

let helperReady = false;

function ensureHelper() {
  if (helperReady && fs.existsSync(helperPath)) return;
  fs.writeFileSync(helperPath, HELPER_SCRIPT, 'utf8');
  helperReady = true;
}

async function runHelper(args, timeoutMs = 2500) {
  if (process.platform !== 'win32') return '';
  // Persistent host avoids a powershell.exe spawn + C# compile per call.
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

/** Focus the main window for a process id. */
async function focusProcess(pid) {
  if (!pid) return false;
  const out = await runHelper(['focus', String(pid)], 2000);
  return out.startsWith('1');
}

/**
 * Focus game process then synthesize Escape (open/close Minecraft pause).
 * @returns {Promise<boolean>} true only when the game window was focused and Escape was sent.
 */
async function focusAndSendEscape(pid) {
  if (process.platform !== 'win32') return false;
  if (!pid) return false;
  const out = await runHelper(['focus-escape', String(pid)], 2500);
  return out.startsWith('1');
}

/**
 * Focus the game process then tap one key (a Win32 virtual-key code).
 * @returns {Promise<boolean>} true when the window was focused and the key was sent.
 */
async function focusAndSendKey(pid, vk) {
  if (process.platform !== 'win32' || !pid || !vk) return false;
  const hosted = await psHost.request('focus-key', pid, 2500, vk);
  const out = hosted !== null ? hosted : await runHelperOnce(['focus-key', String(pid), String(vk)], 2500);
  return out.startsWith('1');
}

/**
 * Win32 GetWindowRect for the process main window.
 * @returns {Promise<{ x: number, y: number, width: number, height: number } | null>}
 */
async function getMainWindowBounds(pid) {
  if (!pid || process.platform !== 'win32') return null;
  const out = await runHelper(['bounds', String(pid)], 2000);
  if (!out) return null;
  const parts = out.split(',').map((s) => parseInt(s, 10));
  if (parts.length !== 4 || parts.some((n) => !Number.isFinite(n))) return null;
  const [x, y, width, height] = parts;
  if (width < 32 || height < 32) return null;
  return { x, y, width, height };
}

module.exports = {
  focusProcess,
  focusAndSendEscape,
  focusAndSendKey,
  getMainWindowBounds,
};
