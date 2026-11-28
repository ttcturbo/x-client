import { lazy, Suspense, useCallback, useEffect, useState, type FormEvent } from 'react';
import type { InstalledItem, Profile } from '../hooks/useLibrary';
import { formatPlaytime, usePlaytime } from '../hooks/usePlaytime';
import type { GameServer, MsProfile } from '../types/xclient';
import { HeroX } from './HeroX';
import { ViewErrorBoundary } from './ViewErrorBoundary';

// three.js + skinview3d is ~520 kB; load it after the shell paints instead of up front.
const HomeCharacter = lazy(() =>
  import('./HomeCharacter').then((m) => ({ default: m.HomeCharacter })),
);

type Props = {
  profile: Profile;
  library: InstalledItem[];
  onPlay: () => void;
  onJoinServer: (server: GameServer) => void;
  onClose: () => void;
  onBrowse: () => void;
  onLogin: () => void;
  launching: boolean;
  /** The selected account's own game is open. */
  gameRunning: boolean;
  /** Any account's game is open. */
  anyGameRunning?: boolean;
  account: MsProfile | null;
};

function ServerIcon({ server }: { server: GameServer }) {
  if (server.icon) {
    return (
      <img className="server-icon" src={server.icon} alt="" width={40} height={40} draggable={false} />
    );
  }
  const letter = (server.name || server.ip || '?').trim().charAt(0).toUpperCase() || '?';
  return (
    <div className="server-icon server-icon-fallback" aria-hidden>
      {letter}
    </div>
  );
}

export function PlayHub({
  profile,
  library,
  onPlay,
  onJoinServer,
  onClose,
  onBrowse,
  onLogin,
  launching,
  gameRunning,
  anyGameRunning = gameRunning,
  account,
}: Props) {
  const playtime = usePlaytime(profile.id, gameRunning);
  const mods = library.filter((i) => i.kind === 'mod');
  const modsEnabled = mods.filter((i) => i.enabled !== false).length;
  const packsOn = library.filter((i) => i.kind === 'modpack' && i.enabled !== false).length;
  const packs = library.filter((i) => i.kind === 'modpack').length;
  const resourcesOn = library.filter(
    (i) => i.kind === 'resourcepack' && i.enabled !== false,
  ).length;
  const resources = library.filter((i) => i.kind === 'resourcepack').length;

  const [servers, setServers] = useState<GameServer[]>([]);
  const [serversLoading, setServersLoading] = useState(true);
  const [adding, setAdding] = useState(false);
  const [addOpen, setAddOpen] = useState(false);
  const [newIp, setNewIp] = useState('');
  const [newName, setNewName] = useState('');
  const [serverMsg, setServerMsg] = useState<string | null>(null);

  const refreshServers = useCallback(async () => {
    if (!window.xclient?.listServers) {
      setServers([]);
      setServersLoading(false);
      return;
    }
    setServersLoading(true);
    try {
      const result = await window.xclient.listServers();
      setServers(result.servers || []);
      if (!result.ok && result.message) setServerMsg(result.message);
    } catch (err) {
      setServerMsg(err instanceof Error ? err.message : 'Could not load servers');
    } finally {
      setServersLoading(false);
    }
  }, []);

  useEffect(() => {
    // Defer server list + icon ping until after first paint / boot overlay
    let cancelled = false;
    const first = window.setTimeout(() => {
      if (!cancelled) void refreshServers();
    }, 220);
    const refreshIcons = window.setTimeout(() => {
      if (!cancelled) void refreshServers();
    }, 3200);
    return () => {
      cancelled = true;
      window.clearTimeout(first);
      window.clearTimeout(refreshIcons);
    };
  }, [refreshServers]);

  const handleAddServer = async (e?: FormEvent) => {
    e?.preventDefault();
    const ip = newIp.trim();
    if (!ip || !window.xclient?.addServer) return;
    setAdding(true);
    setServerMsg(null);
    try {
      const result = await window.xclient.addServer({
        ip,
        name: newName.trim() || ip,
      });
      if (result.servers) setServers(result.servers);
      else await refreshServers();
      setServerMsg(result.message || (result.ok ? 'Server added' : 'Could not add server'));
      if (result.ok) {
        setNewIp('');
        setNewName('');
        setAddOpen(false);
      }
    } catch (err) {
      setServerMsg(err instanceof Error ? err.message : 'Could not add server');
    } finally {
      setAdding(false);
    }
  };

  const canJoin = Boolean(account) && !launching && !gameRunning;

  return (
    <div className="play-hub">
      <section className="hero-panel hero-home">
        <div className="hero-home-bg" aria-hidden>
          <div className="hero-home-glow" />
          <div className="hero-home-floor" />
        </div>
        <HeroX className="hero-x" />
        <ViewErrorBoundary fallback={null}>
          <Suspense fallback={null}>
            <HomeCharacter account={account} className="home-character" paused={anyGameRunning} />
          </Suspense>
        </ViewErrorBoundary>
        <div className="hero-copy">
          {account && <p className="hero-kicker">hey {account.name}</p>}
          <h2>
            <span className="hero-wordmark-x">X</span> Client
          </h2>
          <p>
            {account
              ? `${profile.mcVersion} ${profile.loader} · ${profile.name}`
              : 'Sign in with your Microsoft account to play.'}
          </p>
          <div className="hero-cta">
            {account || gameRunning ? (
              <button
                type="button"
                className={`btn ${gameRunning ? 'btn-close-game' : 'btn-play'}`}
                onClick={gameRunning ? onClose : onPlay}
                disabled={launching && !gameRunning}
              >
                {gameRunning ? 'Close game' : launching ? 'Launching…' : 'Play'}
              </button>
            ) : (
              <button type="button" className="btn btn-play" onClick={onLogin}>
                Sign in with Microsoft
              </button>
            )}
            <button type="button" className="btn btn-ghost" onClick={onBrowse}>
              Browse mods
            </button>
            <div className="hero-playtime" title={`${playtime.sessions} session(s)`}>
              <div className="hero-playtime-item">
                <span className="hero-playtime-label">Playtime</span>
                <strong>{formatPlaytime(playtime.totalMs)}</strong>
              </div>
              <div className="hero-playtime-item">
                <span className="hero-playtime-label">Session</span>
                <strong className={gameRunning ? 'playtime-live' : undefined}>
                  {formatPlaytime(playtime.sessionMs)}
                </strong>
              </div>
            </div>
          </div>
        </div>
      </section>

      <aside className="side-panel">
        <div className="servers-sheet">
          <header className="servers-head">
            <div>
              <h3>Servers</h3>
              <p>Join from your Minecraft list</p>
            </div>
            <button
              type="button"
              className="btn btn-ghost btn-server-add"
              onClick={() => {
                setAddOpen((v) => !v);
                setServerMsg(null);
              }}
              disabled={!window.xclient?.addServer}
            >
              {addOpen ? 'Cancel' : 'Add IP'}
            </button>
          </header>

          {addOpen && (
            <form className="server-add-form" onSubmit={(e) => void handleAddServer(e)}>
              <label className="server-field">
                <span>Address</span>
                <input
                  value={newIp}
                  onChange={(e) => setNewIp(e.target.value)}
                  placeholder="play.example.com"
                  autoFocus
                  autoComplete="off"
                  spellCheck={false}
                />
              </label>
              <label className="server-field">
                <span>Name</span>
                <input
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="Optional"
                  autoComplete="off"
                />
              </label>
              <button
                type="submit"
                className="btn btn-play btn-server-submit"
                disabled={adding || !newIp.trim()}
              >
                {adding ? 'Adding…' : 'Save server'}
              </button>
            </form>
          )}

          {serverMsg && <p className="server-msg">{serverMsg}</p>}

          <div className="server-list" role="list">
            {serversLoading && <p className="server-empty">Loading servers…</p>}
            {!serversLoading && servers.length === 0 && (
              <p className="server-empty">No servers yet. Add an IP to jump straight in.</p>
            )}
            {!serversLoading &&
              servers.map((server) => (
                <button
                  key={server.id}
                  type="button"
                  className="server-row"
                  role="listitem"
                  disabled={!canJoin}
                  title={
                    !account
                      ? 'Sign in to join'
                      : gameRunning
                        ? 'This account is already playing'
                        : `Join ${server.ip}`
                  }
                  onClick={() => onJoinServer(server)}
                >
                  <ServerIcon server={server} />
                  <span className="server-meta">
                    <strong>{server.name}</strong>
                    <span>{server.ip}</span>
                  </span>
                  <span className="server-join-label">{launching ? '…' : 'Join'}</span>
                </button>
              ))}
          </div>
        </div>

        <div className="session-sheet session-sheet-compact">
          <header className="session-head">
            <h3>Session</h3>
            <span>{profile.name}</span>
          </header>
          <dl className="session-list">
            <div>
              <dt>Account</dt>
              <dd>{account?.name || 'Not signed in'}</dd>
            </div>
            <div>
              <dt>Minecraft</dt>
              <dd>{profile.mcVersion}</dd>
            </div>
            <div>
              <dt>Loader</dt>
              <dd>{profile.loader}</dd>
            </div>
            <div>
              <dt>Memory</dt>
              <dd>{profile.memoryMaxGb ?? 4} GB</dd>
            </div>
            <div>
              <dt>Mods</dt>
              <dd>
                {modsEnabled}
                {mods.length !== modsEnabled ? ` / ${mods.length}` : ''}
              </dd>
            </div>
            <div>
              <dt>Mod packs</dt>
              <dd>
                {packsOn}
                {packs ? ` / ${packs}` : ''}
              </dd>
            </div>
            <div>
              <dt>Resource packs</dt>
              <dd>
                {resourcesOn}
                {resources ? ` / ${resources}` : ''}
              </dd>
            </div>
          </dl>
        </div>
      </aside>
    </div>
  );
}
