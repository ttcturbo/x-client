/**
 * Keeps keybinds and settings across Minecraft versions.
 *
 * Every version shares one options.txt, but Minecraft rewrites it with only the options it
 * knows. Launching a version (or profile) without a keybind's mod or a newer setting silently
 * deletes it. The vault remembers every option ever seen (latest value wins) and, before a
 * launch, puts back any that are missing. Options already in options.txt are never overwritten,
 * so whatever the user changed last always wins.
 */
const fs = require('fs');
const path = require('path');

const VAULT_FILE = 'options-vault.json';
/** Per-file bookkeeping that must come from the version that wrote it. */
const SKIP_KEYS = new Set(['version']);

function parseOptions(text) {
  const map = new Map();
  for (const line of String(text || '').split(/\r?\n/)) {
    const i = line.indexOf(':');
    if (i <= 0) continue;
    map.set(line.slice(0, i), line.slice(i + 1));
  }
  return map;
}

function readVault(gameDir) {
  try {
    const raw = JSON.parse(fs.readFileSync(path.join(gameDir, VAULT_FILE), 'utf8'));
    return raw && typeof raw.options === 'object' && raw.options ? raw.options : {};
  } catch {
    return {};
  }
}

function writeVault(gameDir, options) {
  const file = path.join(gameDir, VAULT_FILE);
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify({ savedAt: Date.now(), options }, null, 1));
  fs.renameSync(tmp, file);
}

/** Merge the current options.txt into the vault. Call after the game closes. */
function captureOptions(gameDir, onLog) {
  try {
    const file = path.join(gameDir, 'options.txt');
    if (!fs.existsSync(file)) return;
    const current = parseOptions(fs.readFileSync(file, 'utf8'));
    if (!current.size) return;
    const vault = readVault(gameDir);
    for (const [key, value] of current) {
      if (!SKIP_KEYS.has(key)) vault[key] = value;
    }
    writeVault(gameDir, vault);
  } catch (err) {
    onLog?.(`[X Client] Could not back up settings: ${err instanceof Error ? err.message : err}`);
  }
}

/** Put back options (keybinds, mod keys, newer settings) a different version dropped. Call before launch. */
function restoreOptions(gameDir, onLog) {
  try {
    const file = path.join(gameDir, 'options.txt');
    if (!fs.existsSync(file)) return;
    // Capture first so changes from a session whose exit we missed (crash, launcher closed) are kept.
    captureOptions(gameDir, onLog);
    const text = fs.readFileSync(file, 'utf8');
    const current = parseOptions(text);
    const vault = readVault(gameDir);
    const missing = Object.keys(vault).filter((k) => !SKIP_KEYS.has(k) && !current.has(k));
    if (!missing.length) return;
    const eol = text.includes('\r\n') ? '\r\n' : '\n';
    const body = text.endsWith('\n') || !text.length ? text : text + eol;
    fs.writeFileSync(file, body + missing.map((k) => `${k}:${vault[k]}`).join(eol) + eol);
    const keys = missing.filter((k) => k.startsWith('key_')).length;
    onLog?.(`[X Client] Restored ${missing.length} saved setting(s)${keys ? `, including ${keys} keybind(s)` : ''}`);
  } catch (err) {
    onLog?.(`[X Client] Could not restore settings: ${err instanceof Error ? err.message : err}`);
  }
}

module.exports = { captureOptions, restoreOptions, parseOptions };
