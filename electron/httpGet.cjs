const http = require('http');
const https = require('https');
const fs = require('fs');
const path = require('path');

const JSON_TIMEOUT_MS = 10000;
const DOWNLOAD_IDLE_MS = 20000;
const FAILURE_LIMIT = 2;

/** In-flight ClientRequest objects so Cancel can unblock a stuck launch. */
const inflight = new Set();
let inflightAborted = false;
let consecutiveFailures = 0;
let offlineNoted = false;

function resetNetState() {
  inflightAborted = false;
  consecutiveFailures = 0;
  offlineNoted = false;
}

function isModrinthOffline() {
  return consecutiveFailures >= FAILURE_LIMIT;
}

/** True once per outage, so launch logs the skip message a single time. */
function takeOfflineNotice() {
  if (!isModrinthOffline() || offlineNoted) return false;
  offlineNoted = true;
  return true;
}

function abortInflight() {
  inflightAborted = true;
  for (const req of inflight) {
    req._xclientReason = 'cancel';
    try {
      req.destroy();
    } catch {
      /* ignore */
    }
  }
  inflight.clear();
}

function cancelledError() {
  const err = new Error('Launch cancelled');
  err.code = 'LAUNCH_CANCELLED';
  return err;
}

function offlineError() {
  const err = new Error('Modrinth is not responding');
  err.code = 'MODRINTH_OFFLINE';
  return err;
}

function timeoutError() {
  const err = new Error('Request timed out');
  err.code = 'ETIMEDOUT';
  return err;
}

function track(req) {
  inflight.add(req);
  return () => inflight.delete(req);
}

function noteFailure(err) {
  if (err?.code === 'LAUNCH_CANCELLED' || err?.code === 'MODRINTH_OFFLINE') return err;
  consecutiveFailures += 1;
  if (consecutiveFailures >= FAILURE_LIMIT) return offlineError();
  return err;
}

function noteSuccess() {
  consecutiveFailures = 0;
}

function rejectIfBlocked() {
  if (inflightAborted) return cancelledError();
  if (isModrinthOffline()) return offlineError();
  return null;
}

/**
 * GET JSON. Hangs are capped so a dead Modrinth host cannot freeze launch.
 * After two transport failures, later calls fail immediately until resetNetState().
 */
function requestJson(url, { headers = {}, timeoutMs = JSON_TIMEOUT_MS } = {}) {
  const blocked = rejectIfBlocked();
  if (blocked) return Promise.reject(blocked);

  return new Promise((resolve, reject) => {
    let settled = false;
    const lib = String(url).startsWith('http://') ? http : https;
    const req = lib.get(
      url,
      {
        headers: {
          'User-Agent': 'X-Client/1.0',
          Accept: 'application/json',
          ...headers,
        },
      },
      (res) => {
        const chunks = [];
        res.on('data', (c) => chunks.push(c));
        res.on('error', (err) => finish(noteFailure(err)));
        res.on('end', () => {
          if (!res.statusCode || res.statusCode >= 400) {
            noteSuccess();
            finish(new Error(`Request failed (${res.statusCode})`));
            return;
          }
          noteSuccess();
          try {
            finish(null, JSON.parse(Buffer.concat(chunks).toString('utf8')));
          } catch (err) {
            finish(err);
          }
        });
      },
    );

    const untrack = track(req);
    const timer = setTimeout(() => {
      req._xclientReason = 'timeout';
      try {
        req.destroy();
      } catch {
        /* ignore */
      }
    }, timeoutMs);

    const finish = (err, value) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      untrack();
      if (err) reject(err);
      else resolve(value);
    };

    req.on('error', (err) => {
      if (req._xclientReason === 'cancel') {
        finish(cancelledError());
        return;
      }
      if (req._xclientReason === 'timeout') {
        finish(noteFailure(timeoutError()));
        return;
      }
      finish(noteFailure(err));
    });
  });
}

/**
 * Download to disk. Idle connections are aborted; active transfers keep going.
 */
function downloadFile(url, dest, { headers = {}, idleMs = DOWNLOAD_IDLE_MS } = {}) {
  const blocked = rejectIfBlocked();
  if (blocked) return Promise.reject(blocked);

  return new Promise((resolve, reject) => {
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        reject(new Error('Too many redirects'));
        return;
      }
      const blockedNow = rejectIfBlocked();
      if (blockedNow) {
        reject(blockedNow);
        return;
      }
      const lib = String(current).startsWith('http://') ? http : https;
      const req = lib.get(
        current,
        { headers: { 'User-Agent': 'X-Client/1.0', ...headers } },
        (res) => {
          if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
            clearIdle();
            untrack();
            res.resume();
            dig(new URL(res.headers.location, current).toString(), redirects + 1);
            return;
          }
          if (!res.statusCode || res.statusCode >= 400) {
            clearIdle();
            untrack();
            noteSuccess();
            res.resume();
            reject(new Error(`Download failed (${res.statusCode})`));
            return;
          }
          fs.mkdirSync(path.dirname(dest), { recursive: true });
          const out = fs.createWriteStream(dest);
          res.on('data', bumpIdle);
          res.pipe(out);
          out.on('finish', () => {
            clearIdle();
            untrack();
            noteSuccess();
            out.close(() => resolve(dest));
          });
          out.on('error', (err) => {
            clearIdle();
            untrack();
            reject(noteFailure(err));
          });
          res.on('error', (err) => {
            clearIdle();
            untrack();
            reject(noteFailure(err));
          });
        },
      );
      const untrack = track(req);
      let idleTimer = null;
      const clearIdle = () => {
        if (idleTimer) clearTimeout(idleTimer);
        idleTimer = null;
      };
      const bumpIdle = () => {
        clearIdle();
        idleTimer = setTimeout(() => {
          req._xclientReason = 'timeout';
          try {
            req.destroy();
          } catch {
            /* ignore */
          }
        }, idleMs);
      };
      bumpIdle();
      req.on('error', (err) => {
        clearIdle();
        untrack();
        if (req._xclientReason === 'cancel') {
          reject(cancelledError());
          return;
        }
        if (req._xclientReason === 'timeout') {
          reject(noteFailure(timeoutError()));
          return;
        }
        reject(noteFailure(err));
      });
    };
    dig(url);
  });
}

module.exports = {
  requestJson,
  downloadFile,
  resetNetState,
  abortInflight,
  isModrinthOffline,
  takeOfflineNotice,
};
