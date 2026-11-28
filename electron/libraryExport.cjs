const fs = require('fs');
const path = require('path');
const os = require('os');
const { dialog, shell, clipboard, BrowserWindow } = require('electron');
const AdmZip = require('adm-zip');

/** X Client bridge / injected jars, export user content only. */
function isBridgeOrInjectedJar(fileName) {
  const n = String(fileName || '').replace(/\.disabled$/i, '');
  return (
    /^cape-provider.*\.jar$/i.test(n) ||
    /^xclient-hud-.*\.jar$/i.test(n) ||
    /^xclient-title-.*\.jar$/i.test(n) ||
    /^xclient-viewmodel-.*\.jar$/i.test(n) ||
    /^armor-hud-.*\.jar$/i.test(n) ||
    /^fps-hud-.*\.jar$/i.test(n) ||
    /^crosshair-hud-.*\.jar$/i.test(n) ||
    /^keystrokes-hud-.*\.jar$/i.test(n)
  );
}

function shouldSkipExportEntry(name) {
  const n = String(name || '');
  if (!n || n === '.' || n === '..') return true;
  if (n.startsWith('.')) return true;
  if (/^(temp|tmp|cache)$/i.test(n)) return true;
  if (/\.tmp$/i.test(n) || /\.temp$/i.test(n)) return true;
  if (/^\.xclient/i.test(n)) return true;
  if (isBridgeOrInjectedJar(n)) return true;
  return false;
}

function dateStamp() {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}${m}${day}`;
}

function kindMeta(kind) {
  if (kind === 'resourcepacks') {
    return {
      folder: 'resourcepacks',
      label: 'resource packs',
      title: 'Export resource packs',
      defaultName: `xclient-resourcepacks-${dateStamp()}.zip`,
    };
  }
  return {
    folder: 'mods',
    label: 'mods',
    title: 'Export mods',
    defaultName: `xclient-mods-${dateStamp()}.zip`,
  };
}

function collectEntries(sourceDir) {
  if (!fs.existsSync(sourceDir)) return [];
  /** @type {Array<{ name: string, full: string, isDir: boolean }>} */
  const out = [];
  for (const entry of fs.readdirSync(sourceDir, { withFileTypes: true })) {
    if (shouldSkipExportEntry(entry.name)) continue;
    if (!entry.isFile() && !entry.isDirectory()) continue;
    out.push({
      name: entry.name,
      full: path.join(sourceDir, entry.name),
      isDir: entry.isDirectory(),
    });
  }
  return out;
}

function ensureZipExt(filePath) {
  return /\.zip$/i.test(filePath) ? filePath : `${filePath}.zip`;
}

/**
 * Zip user mods or resource packs from %APPDATA%\.xclient\{mods|resourcepacks}.
 * @param {import('electron').App} app
 * @param {{ kind?: 'mods' | 'resourcepacks', mode?: 'export' | 'share' }} [opts]
 */
async function exportLibraryZip(app, opts = {}) {
  const kind = opts.kind === 'resourcepacks' ? 'resourcepacks' : 'mods';
  const mode = opts.mode === 'share' ? 'share' : 'export';
  const meta = kindMeta(kind);
  const sourceDir = path.join(app.getPath('appData'), '.xclient', meta.folder);
  const entries = collectEntries(sourceDir);

  if (entries.length === 0) {
    return {
      ok: false,
      count: 0,
      message: `No ${meta.label} to ${mode === 'share' ? 'share' : 'export'}`,
    };
  }

  let destPath;
  if (mode === 'export') {
    const win = BrowserWindow.getFocusedWindow();
    const result = await dialog.showSaveDialog(win || undefined, {
      title: meta.title,
      defaultPath: path.join(app.getPath('documents'), meta.defaultName),
      filters: [{ name: 'Zip archive', extensions: ['zip'] }],
    });
    if (result.canceled || !result.filePath) {
      return { ok: false, cancelled: true, message: 'Export cancelled' };
    }
    destPath = ensureZipExt(result.filePath);
  } else {
    destPath = path.join(os.tmpdir(), meta.defaultName);
  }

  try {
    const zip = new AdmZip();
    for (const entry of entries) {
      if (entry.isDir) {
        zip.addLocalFolder(entry.full, entry.name);
      } else {
        zip.addLocalFile(entry.full, '', entry.name);
      }
    }
    zip.writeZip(destPath);
  } catch (err) {
    return {
      ok: false,
      count: entries.length,
      message: err instanceof Error ? err.message : `Could not create ${meta.label} zip`,
    };
  }

  try {
    clipboard.writeText(destPath);
  } catch {
    /* ignore */
  }

  if (mode === 'share') {
    try {
      shell.showItemInFolder(destPath);
    } catch {
      /* ignore */
    }
  }

  return {
    ok: true,
    path: destPath,
    count: entries.length,
    kind,
    mode,
    message:
      mode === 'share'
        ? `Shared ${entries.length} ${meta.label} · path copied · shown in folder`
        : `Exported ${entries.length} ${meta.label}`,
  };
}

module.exports = {
  exportLibraryZip,
  isBridgeOrInjectedJar,
  shouldSkipExportEntry,
};
