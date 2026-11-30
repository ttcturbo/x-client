/**
 * Commands the in-game mod sends to the launcher through %APPDATA%/.xclient/game-command.json.
 *
 *   { "action": "restart", "ts": 1731..., "pid": 1234, "rejoin": "play.example.net" }
 *
 * The launcher answers in game-command-ack.json ({ ts }) so the mod knows someone is listening
 * before it quits. For "restart" the mod then closes Minecraft cleanly (saving the world); we
 * wait for it to exit and launch it again with the same profile, account and settings.
 */
const fs = require('fs');
const path = require('path');

/** Ignore commands older than this, e.g. a file left over from before the launcher started. */
const MAX_AGE_MS = 15000;
/** How long the game gets to save and quit on its own before we close it. */
const EXIT_WAIT_MS = 45000;

let lastTs = 0;
let restarting = false;

function dirOf(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function readCommand(file) {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
}

function ack(app, ts, extra = {}) {
  try {
    fs.writeFileSync(
      path.join(dirOf(app), 'game-command-ack.json'),
      JSON.stringify({ ts, at: Date.now(), ...extra }),
      'utf8',
    );
  } catch {
    /* mod falls back to telling the player to use the launcher */
  }
}

async function waitForExit(lg, ms) {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    if (!lg.isGameRunning()) return true;
    await new Promise((r) => setTimeout(r, 400));
  }
  return !lg.isGameRunning();
}

/**
 * @param {import('electron').App} app
 * @param {{ getLastLaunch: () => any, relaunch: (payload: any) => Promise<any>, log: (line: string, level?: string) => void }} hooks
 */
async function restartGame(app, cmd, hooks) {
  const lg = require('./launchGame.cjs');
  const last = hooks.getLastLaunch();
  if (!last) {
    hooks.log('[X Client] Restart asked for, but this launcher session has not launched a game yet', 'warn');
    return;
  }
  restarting = true;
  try {
    hooks.log('[X Client] Restarting Minecraft…', 'info');
    const exited = await waitForExit(lg, EXIT_WAIT_MS);
    if (!exited) {
      hooks.log('[X Client] Minecraft did not close in time, so closing it for the restart', 'warn');
      lg.closeGame();
      await waitForExit(lg, 10000);
    }
    // Give Windows a moment to release mod jars and the log file.
    await new Promise((r) => setTimeout(r, 1500));
    const payload = { ...last };
    if (cmd.rejoin) {
      payload.serverAddress = String(cmd.rejoin);
      payload.serverName = String(cmd.rejoin);
    } else {
      delete payload.serverAddress;
      delete payload.serverName;
    }
    const result = await hooks.relaunch(payload);
    hooks.log(
      `[X Client] Restart ${result?.ok ? 'done' : 'failed'}${result?.message ? ` · ${result.message}` : ''}`,
      result?.ok ? 'info' : 'error',
    );
  } catch (err) {
    hooks.log(`[X Client] Restart failed: ${err instanceof Error ? err.message : err}`, 'error');
  } finally {
    restarting = false;
  }
}

/** Restart from the Esc menu of another account's game: only that game restarts. */
async function restartSecond(cmd, game, hooks) {
  const lg = require('./launchGame.cjs');
  restarting = true;
  try {
    const until = Date.now() + EXIT_WAIT_MS;
    while (lg.isProcessAlive(cmd.pid) && Date.now() < until) await new Promise((r) => setTimeout(r, 400));
    if (lg.isProcessAlive(cmd.pid)) return;
    lg.listSecondGames();
    await new Promise((r) => setTimeout(r, 1500));
    const payload = { ...game.payload };
    if (cmd.rejoin) payload.serverAddress = String(cmd.rejoin);
    else delete payload.serverAddress;
    const result = await hooks.relaunchSecond(payload);
    hooks.log(`[X Client · ${game.name}] Restart ${result?.ok ? 'done' : 'failed'} · ${result?.message || ''}`, result?.ok ? 'info' : 'error');
  } catch (err) {
    hooks.log(`[X Client] Restart failed: ${err instanceof Error ? err.message : err}`, 'error');
  } finally {
    restarting = false;
  }
}

function handle(app, file, hooks) {
  const cmd = readCommand(file);
  if (!cmd || typeof cmd.ts !== 'number' || cmd.ts <= lastTs) return;
  lastTs = cmd.ts;
  if (Date.now() - cmd.ts > MAX_AGE_MS) return;
  if (cmd.action === 'restart') {
    if (restarting) {
      ack(app, cmd.ts, { busy: true });
      return;
    }
    const lg = require('./launchGame.cjs');
    const second = lg.getSecondGame(cmd.pid);
    if (second) {
      // Found again after X Client restarted: how it was launched is not known, so leave it open.
      if (!second.payload) return;
      ack(app, cmd.ts);
      void restartSecond(cmd, second, hooks);
      return;
    }
    ack(app, cmd.ts);
    void restartGame(app, cmd, hooks);
  }
}

function register(app, hooks) {
  const dir = dirOf(app);
  fs.mkdirSync(dir, { recursive: true });
  const file = path.join(dir, 'game-command.json');
  // Skip whatever is already there from an earlier session.
  const prior = readCommand(file);
  if (prior && typeof prior.ts === 'number') lastTs = prior.ts;
  fs.watchFile(file, { interval: 400 }, () => handle(app, file, hooks));
}

module.exports = { register };
// Parity harness only: reach a command without the file watcher.
module.exports.__test = { handle };
