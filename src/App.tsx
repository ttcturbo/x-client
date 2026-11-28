import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Sidebar, type NavId, type LibraryActionKind, type LibraryActionMode } from './components/Sidebar';
import { TopBar } from './components/TopBar';
import { PlayHub } from './components/PlayHub';
import { TitleBar } from './components/TitleBar';
import { XLoadingOverlay } from './components/XLoadingOverlay';
import { JavaDownloadModal } from './components/JavaDownloadModal';
import { useLibrary } from './hooks/useLibrary';
import { formatPlaytime, usePlaytime } from './hooks/usePlaytime';
import { applyAppearance, applyUiScale, loadAppearance, UI_SCALE_KEY, ACCENT_COLOR_KEY, ACCENT_MODE_KEY, MILITARY_TIME_KEY } from './appearance';
import type { CatalogMod } from './data/curatedMods';
import type { IncompatibleModsInfo, JavaInstallProgress, ModVersionCheck, ModVersionRow, MsProfile, RunningGame } from './types/xclient';
import { IncompatibleModsModal } from './components/IncompatibleModsModal';
import { VersionSwitchModal } from './components/VersionSwitchModal';
import './index.css';
import './loading-hud.css';
import './styles/handmade.css';

const LogsView = lazy(() =>
  import('./components/LogsView').then((m) => ({ default: m.LogsView })),
);
const ModBrowser = lazy(() =>
  import('./components/ModBrowser').then((m) => ({ default: m.ModBrowser })),
);
const LibraryView = lazy(() =>
  import('./components/LibraryView').then((m) => ({ default: m.LibraryView })),
);
const ImportZone = lazy(() =>
  import('./components/ImportZone').then((m) => ({ default: m.ImportZone })),
);
const SettingsView = lazy(() =>
  import('./components/SettingsView').then((m) => ({ default: m.SettingsView })),
);
const SkinsView = lazy(() =>
  import('./components/SkinsView').then((m) => ({ default: m.SkinsView })),
);
const TotemsView = lazy(() =>
  import('./components/TotemsView').then((m) => ({ default: m.TotemsView })),
);
const ScreenshotsView = lazy(() =>
  import('./components/ScreenshotsView').then((m) => ({ default: m.ScreenshotsView })),
);
const ShadersView = lazy(() =>
  import('./components/ShadersView').then((m) => ({ default: m.ShadersView })),
);
const AboutView = lazy(() =>
  import('./components/AboutView').then((m) => ({ default: m.AboutView })),
);

const TITLES: Record<NavId, string> = {
  play: 'Play',
  logs: 'Minecraft Logs',
  browse: 'Browse Mods',
  library: 'My Mods',
  packs: 'Mod Packs',
  resources: 'Resource Packs',
  shaders: 'Shaders',
  skins: 'Skins',
  totems: 'Totem/discs',
  screenshots: 'Screenshots',
  settings: 'Settings',
  about: 'About',
};

export default function App() {
  useEffect(() => {
    void (async () => {
      let prefs = loadAppearance();
      try {
        const disk = await window.xclient?.getAppearance?.();
        if (disk && typeof disk.uiScale === 'number') {
          prefs = {
            uiScale: disk.uiScale,
            accentColor: disk.accentColor || prefs.accentColor,
            accentMode: disk.accentMode === 'rainbow' ? 'rainbow' : 'solid',
            militaryTime: Boolean(disk.militaryTime),
          };
          try {
            localStorage.setItem(UI_SCALE_KEY, String(prefs.uiScale));
            localStorage.setItem(ACCENT_COLOR_KEY, prefs.accentColor);
            localStorage.setItem(ACCENT_MODE_KEY, prefs.accentMode);
            localStorage.setItem(MILITARY_TIME_KEY, prefs.militaryTime ? '1' : '0');
          } catch {
            /* ignore */
          }
        }
      } catch {
        /* use localStorage prefs */
      }
      applyAppearance(prefs);
      void window.xclient?.setAppearance?.(prefs);
    })();
  }, []);

  const [page, setPage] = useState<NavId>('play');
  const [search, setSearch] = useState('');
  const [launching, setLaunching] = useState(false);
  const [launchProgress, setLaunchProgress] = useState(0);
  const [launchLabel, setLaunchLabel] = useState('Launching Minecraft…');
  const [launchOverlayHidden, setLaunchOverlayHidden] = useState(false);
  const [gameRunning, setGameRunning] = useState(false);
  const [games, setGames] = useState<RunningGame[]>([]);
  const [status, setStatus] = useState('Ready');
  const [account, setAccount] = useState<MsProfile | null>(null);
  const [accounts, setAccounts] = useState<MsProfile[]>([]);
  const [accountLoading, setAccountLoading] = useState(false);
  const [bootAnimDone, setBootAnimDone] = useState(false);
  const [sessionReady, setSessionReady] = useState(false);
  const [bootVisible, setBootVisible] = useState(true);
  const [bootFading, setBootFading] = useState(false);
  const [uiRevealed, setUiRevealed] = useState(false);
  const [bootProgress, setBootProgress] = useState(0);
  const [javaPrompt, setJavaPrompt] = useState<{
    major: number;
    label: string;
    mcVersion: string;
  } | null>(null);
  const [javaInstalling, setJavaInstalling] = useState(false);
  const [javaProgress, setJavaProgress] = useState<JavaInstallProgress | null>(null);
  const [javaError, setJavaError] = useState<string | null>(null);
  const [playAfterJava, setPlayAfterJava] = useState(false);
  const pendingJoinRef = useRef<{ serverAddress?: string; serverName?: string } | null>(null);

  useEffect(() => {
    // #app-scale mounts after boot: re-apply so inline transform/box match prefs.
    if (!uiRevealed) return;
    applyUiScale(loadAppearance().uiScale, { animate: false });
  }, [uiRevealed]);

  const bootComplete = bootAnimDone && sessionReady;

  const {
    library,
    launchLibrary,
    profile,
    profiles,
    setProfile,
    selectProfile,
    createProfile,
    duplicateProfile,
    deleteProfile,
    renameProfile,
    isInstalled,
    installMod,
    uninstall,
    toggleEnabled,
    setEnabled,
    updateItemFiles,
    addLocalFile,
    exportActiveProfileCode,
    importProfileCode,
  } = useLibrary();
  const launchLibraryRef = useRef(launchLibrary);
  const profileRef = useRef(profile);
  launchLibraryRef.current = launchLibrary;
  profileRef.current = profile;

  const syncLibraryToGame = useCallback(() => {
    if (!window.xclient?.syncGameLibrary) return;
    const prof = profileRef.current;
    const lib = launchLibraryRef.current;
    void window.xclient
      .syncGameLibrary({
        mcVersion: prof.mcVersion,
        loader: prof.loader,
        library: lib.map((i) => ({
          id: i.id,
          kind: i.kind,
          filePath: i.filePath,
          fileName: i.fileName,
          enabled: i.enabled !== false,
          source: i.source,
          title: i.title,
          loader: i.loader,
          version: i.version,
        })),
      })
      .catch(() => {
        /* ignore background sync errors */
      });
  }, []);

  const playtime = usePlaytime(profile.id, gameRunning);

  // Changing the Minecraft version on a profile with mods: offer to bring the mods along.
  // Playtime is stored per profile, so it carries over to the new version untouched.
  type ProfilePatch = Parameters<typeof setProfile>[0];
  const [versionSwitch, setVersionSwitch] = useState<{
    from: string;
    patch: ProfilePatch;
    check: ModVersionCheck | null;
    busy: boolean;
    note: string | null;
  } | null>(null);

  const handleProfileChange = (patch: ProfilePatch) => {
    const nextVersion = patch.mcVersion;
    const mods = launchLibrary.filter((i) => i.kind === 'mod');
    if (
      !nextVersion ||
      nextVersion === profile.mcVersion ||
      !mods.length ||
      !window.xclient?.checkModsForVersion
    ) {
      setProfile(patch);
      return;
    }
    const loader = patch.loader || profile.loader;
    setVersionSwitch({ from: profile.mcVersion, patch, check: null, busy: false, note: null });
    void window.xclient
      .checkModsForVersion({
        items: mods.map((i) => ({ id: i.id, title: i.title, kind: i.kind, filePath: i.filePath, fileName: i.fileName })),
        mcVersion: nextVersion,
        loader,
      })
      .then((check) =>
        setVersionSwitch((cur) => (cur && cur.patch.mcVersion === nextVersion ? { ...cur, check } : cur)),
      )
      .catch((err) =>
        setVersionSwitch((cur) =>
          cur ? { ...cur, check: { ok: false, message: err instanceof Error ? err.message : String(err), mods: [] } } : cur,
        ),
      );
  };

  const finishVersionSwitch = async (updateMods: boolean) => {
    const vs = versionSwitch;
    if (!vs) return;
    const to = vs.patch.mcVersion || profile.mcVersion;
    if (updateMods && vs.check?.ok && window.xclient?.migrateModsToVersion) {
      const updates = vs.check.mods.filter((m) => m.status === 'update');
      const missing = vs.check.mods.filter((m) => m.status === 'missing');
      setVersionSwitch({ ...vs, busy: true, note: `Downloading ${updates.length} mod${updates.length === 1 ? '' : 's'} for ${to}…` });
      try {
        const byId = new Map(launchLibrary.map((i) => [i.id, i]));
        // Profiles share library items. Keep the old jar when another profile on a different version still owns
        // the mod: at its next launch X Client re-points it at a build for its own version, and this saves a re-download.
        const keepPaths = updates
          .filter((m) => profiles.some((p) => p.id !== profile.id && p.mcVersion !== to && p.ownedIds.includes(m.id)))
          .map((m) => byId.get(m.id)?.filePath)
          .filter((p): p is string => Boolean(p));
        const result = updates.length
          ? await window.xclient.migrateModsToVersion({
              keepPaths,
              mods: updates.map((m) => ({ ...m, fromPath: byId.get(m.id)?.filePath })),
            })
          : { ok: true, updated: [], failed: [], message: '' };
        updateItemFiles(result.updated.map((u) => ({ id: u.id, filePath: u.filePath, fileName: u.fileName, version: to })));
        for (const m of missing) setEnabled(m.id, false);
        setProfile(vs.patch);
        const parts = [
          `Switched to Minecraft ${to}`,
          result.updated.length ? `updated ${result.updated.length} mod${result.updated.length === 1 ? '' : 's'}` : '',
          missing.length ? `turned off ${missing.length} without a ${to} build` : '',
          result.failed.length ? `${result.failed.length} failed to download` : '',
        ].filter(Boolean);
        setStatus(parts.join(' · '));
        setVersionSwitch(null);
      } catch (err) {
        setVersionSwitch({ ...vs, busy: false, note: err instanceof Error ? err.message : 'Could not update mods' });
      }
      return;
    }
    setProfile(vs.patch);
    setStatus(`Switched to Minecraft ${to}`);
    setVersionSwitch(null);
  };

  // My Mods update check: the newest Modrinth build of each mod for this profile's version and loader.
  const [modUpdates, setModUpdates] = useState<Record<string, ModVersionRow>>({});
  const [modUpdateCheck, setModUpdateCheck] = useState<'idle' | 'checking' | 'failed'>('idle');
  const [updatingMods, setUpdatingMods] = useState<ReadonlySet<string>>(new Set());
  // Mods and resource packs both get the newest build for this profile's version.
  const libraryMods = useMemo(
    () => library.filter((i) => i.kind === 'mod' || i.kind === 'resourcepack'),
    [library],
  );
  // Re-check only when a mod's file or the profile's version changes, not on enable/disable.
  const modUpdateKey = `${profile.mcVersion}/${profile.loader}|${libraryMods
    .map((i) => `${i.id}:${i.filePath || i.fileName || ''}`)
    .join('|')}`;
  useEffect(() => {
    const api = window.xclient;
    if (!api?.checkModsForVersion || !libraryMods.length) {
      setModUpdates({});
      setModUpdateCheck('idle');
      return;
    }
    let live = true;
    setModUpdateCheck('checking');
    const timer = window.setTimeout(() => {
      api
        .checkModsForVersion({
          items: libraryMods.map((i) => ({ id: i.id, title: i.title, kind: i.kind, filePath: i.filePath, fileName: i.fileName })),
          mcVersion: profile.mcVersion,
          loader: profile.loader,
        })
        .then((check) => {
          if (!live) return;
          if (!check.ok) {
            setModUpdateCheck('failed');
            return;
          }
          setModUpdates(Object.fromEntries(check.mods.map((m) => [m.id, m])));
          setModUpdateCheck('idle');
        })
        .catch(() => live && setModUpdateCheck('failed'));
    }, 600);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modUpdateKey]);

  const updateMod = async (id: string) => {
    const row = modUpdates[id];
    const item = library.find((i) => i.id === id);
    if (!row || row.status !== 'update' || !window.xclient?.migrateModsToVersion) return;
    setUpdatingMods((s) => new Set(s).add(id));
    try {
      const to = profile.mcVersion;
      // Keep the old jar while another profile on a different version still uses it.
      const keepPaths =
        item?.filePath && profiles.some((p) => p.id !== profile.id && p.mcVersion !== to && p.ownedIds.includes(id))
          ? [item.filePath]
          : [];
      const result = await window.xclient.migrateModsToVersion({ keepPaths, mods: [{ ...row, fromPath: item?.filePath }] });
      updateItemFiles(result.updated.map((u) => ({ id: u.id, filePath: u.filePath, fileName: u.fileName, version: to })));
      setStatus(
        result.updated.length
          ? `Updated ${row.title} to ${row.toVersion || row.toFile}`
          : `Could not update ${row.title}: ${result.failed[0]?.message || 'download failed'}`,
      );
    } catch (err) {
      setStatus(`Could not update ${row.title}: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setUpdatingMods((s) => {
        const next = new Set(s);
        next.delete(id);
        return next;
      });
    }
  };

  // Every mod and resource pack that has a newer build for this profile's version.
  const pendingUpdates = useMemo(
    () =>
      Object.values(modUpdates).filter(
        (r) => r.status === 'update' && !(r.fromVersion && r.fromVersion === r.toVersion),
      ),
    [modUpdates],
  );
  const updateAll = async () => {
    if (!pendingUpdates.length || !window.xclient?.migrateModsToVersion) return;
    const ids = pendingUpdates.map((r) => r.id);
    setUpdatingMods((s) => new Set([...s, ...ids]));
    setStatus(`Updating ${ids.length} item${ids.length === 1 ? '' : 's'} for ${profile.mcVersion}…`);
    try {
      const to = profile.mcVersion;
      const byId = new Map(library.map((i) => [i.id, i]));
      const keepPaths = pendingUpdates
        .filter((r) => profiles.some((p) => p.id !== profile.id && p.mcVersion !== to && p.ownedIds.includes(r.id)))
        .map((r) => byId.get(r.id)?.filePath)
        .filter((p): p is string => Boolean(p));
      const result = await window.xclient.migrateModsToVersion({
        keepPaths,
        mods: pendingUpdates.map((r) => ({ ...r, fromPath: byId.get(r.id)?.filePath })),
      });
      updateItemFiles(result.updated.map((u) => ({ id: u.id, filePath: u.filePath, fileName: u.fileName, version: to })));
      window.setTimeout(() => syncLibraryToGame(), 400);
      setStatus(
        `Updated ${result.updated.length} of ${ids.length}` +
          (result.failed.length ? ` · ${result.failed.length} failed` : ''),
      );
    } catch (err) {
      setStatus(`Could not update: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setUpdatingMods((s) => {
        const next = new Set(s);
        for (const id of ids) next.delete(id);
        return next;
      });
    }
  };
  const [crashed, setCrashed] = useState(false);
  const [incompatible, setIncompatible] = useState<IncompatibleModsInfo | null>(null);

  const packItems = useMemo(
    () => library.filter((i) => i.kind === 'modpack'),
    [library],
  );
  const resourceItems = useMemo(
    () => library.filter((i) => i.kind === 'resourcepack'),
    [library],
  );

  // Self-update: a newer X-Client.exe downloads in the background and installs on close.
  const [appUpdate, setAppUpdate] = useState<{ status: string; latest?: string | null } | null>(null);
  useEffect(() => {
    const api = window.xclient;
    if (!api?.onAppUpdate) return;
    void api.getAppUpdate?.().then((s) => s && setAppUpdate(s));
    return api.onAppUpdate((s) => setAppUpdate(s));
  }, []);

  useEffect(() => {
    const duration = 900;
    const started = performance.now();
    let frame = 0;
    let lastPct = -1;

    const easeOutCubic = (t: number) => 1 - (1 - t) ** 3;

    const step = (now: number) => {
      const t = Math.min(1, (now - started) / duration);
      const next = easeOutCubic(t) * 92;
      // Throttle React updates: rAF every frame was re-rendering the whole tree
      if (Math.abs(next - lastPct) >= 0.4 || t >= 1) {
        lastPct = next;
        setBootProgress(next);
      }
      if (t < 1) {
        frame = requestAnimationFrame(step);
      } else {
        setBootAnimDone(true);
      }
    };

    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, []);

  useEffect(() => {
    if (!bootComplete) return;

    // Reveal UI under the overlay, then crossfade out
    setBootProgress(100);
    setUiRevealed(true);

    const fadeStart = window.setTimeout(() => setBootFading(true), 120);
    const hide = window.setTimeout(() => setBootVisible(false), 580);

    return () => {
      window.clearTimeout(fadeStart);
      window.clearTimeout(hide);
    };
  }, [bootComplete]);

  useEffect(() => {
    if (!window.xclient) {
      setSessionReady(true);
      return;
    }

    let cancelled = false;
    const failSafe = window.setTimeout(() => {
      if (!cancelled) setSessionReady(true);
    }, 1800);

    void (async () => {
      try {
        const info = await window.xclient?.getAccount?.();
        if (cancelled) return;
        setAccount(info?.profile ?? null);
        setAccounts(info?.accounts ?? []);
        if (!info?.signedIn) setStatus('Sign in with Microsoft to play');
      } catch {
        /* ignore */
      } finally {
        if (!cancelled) setSessionReady(true);
      }
    })();

    // Game-running check can wait a tick, not needed for first paint
    const gameCheck = window.setTimeout(() => {
      if (cancelled) return;
      void window.xclient?.isGameRunning().then((r) => {
        if (!cancelled) setGameRunning(r.running);
      });
    }, 250);

    void window.xclient.listGames?.().then((list) => {
      if (!cancelled) setGames(list);
    });
    const stopGames = window.xclient.onGamesChanged?.(setGames);
    const unsubscribe = window.xclient.onGameState?.((state) => {
      setGameRunning(Boolean(state.running));
      if (state.running) {
        setCrashed(false);
        setIncompatible(null);
        return;
      }
      if (state.incompatible) {
        setIncompatible(state.incompatible);
        setCrashed(Boolean(state.crashed));
        setStatus('Incompatible mods. Minecraft could not start');
      } else if (state.crashed) {
        setCrashed(true);
        setPage('logs');
        setStatus(
          state.exitCode
            ? `Minecraft crashed (exit ${state.exitCode}). See Logs`
            : 'Minecraft crashed. See Logs',
        );
      } else {
        setStatus('Minecraft closed');
        // Retry mod disable/enable sync once jars are no longer locked by the game.
        window.setTimeout(() => syncLibraryToGame(), 400);
      }
    });

    const unsubSkins = window.xclient.onSkinProfileUpdated?.((payload) => {
      if (payload?.notices?.length) setStatus(payload.notices.join(' · '));
    });

    return () => {
      cancelled = true;
      window.clearTimeout(failSafe);
      window.clearTimeout(gameCheck);
      unsubscribe?.();
      stopGames?.();
      unsubSkins?.();
    };
  }, [syncLibraryToGame]);

  useEffect(() => {
    if (!uiRevealed || !window.xclient?.updateDiscordPresence) return;
    const timer = window.setTimeout(() => {
      void window.xclient?.updateDiscordPresence?.({
        profileName: profile.name,
        mcVersion: profile.mcVersion,
        loader: profile.loader,
        inGame: gameRunning,
      });
    }, 300);
    return () => window.clearTimeout(timer);
  }, [uiRevealed, profile.id, profile.name, profile.mcVersion, profile.loader, gameRunning]);

  // Keep the Right Shift mod menu in sync, after UI is up so init can finish
  useEffect(() => {
    if (!uiRevealed || !window.xclient?.pushModMenuState) return;
    const timer = window.setTimeout(() => {
      void window.xclient?.pushModMenuState?.({
        gameRunning,
        mods: launchLibrary
          .filter((i) => i.kind === 'mod')
          .map((i) => ({
            id: i.id,
            title: i.title,
            kind: i.kind,
            version: i.version,
            enabled: i.enabled !== false,
            projectId: i.id.replace(/^mr(rp)?-/, ''),
          })),
      });
    }, 450);
    return () => window.clearTimeout(timer);
  }, [uiRevealed, launchLibrary, gameRunning]);

  useEffect(() => {
    if (!window.xclient?.onModMenuToggleMod) return;
    return window.xclient.onModMenuToggleMod((payload) => {
      setEnabled(payload.id, payload.enabled);
      window.xclient?.replyModMenu?.(payload.reply, {
        ok: true,
        message: payload.enabled ? 'Mod enabled' : 'Mod disabled',
      });
    });
  }, [setEnabled]);

  useEffect(() => {
    if (!window.xclient?.onModMenuAddAddon) return;
    return window.xclient.onModMenuAddAddon((payload) => {
      void (async () => {
        const addon = payload.addon;
        if (!addon?.projectId) {
          window.xclient?.replyModMenu?.(payload.reply, {
            ok: false,
            message: 'Missing project id',
          });
          return;
        }
        try {
          const result = await installMod(
            {
              id: `mr-${addon.projectId}`,
              slug: addon.projectId,
              title: addon.title,
              description: 'Added from X Client mod menu',
              source: 'modrinth',
              categories: [],
              downloads: 0,
              versions: [profile.mcVersion],
              loaders: [profile.loader],
              clientSide: 'required',
              kind: addon.kind === 'resourcepack' ? 'resourcepack' : 'mod',
            },
            profile.mcVersion,
            profile.loader,
          );
          if (!result?.ok) {
            window.xclient?.replyModMenu?.(payload.reply, {
              ok: false,
              message: result?.message || `Could not add ${addon.title}`,
            });
            return;
          }
          window.xclient?.replyModMenu?.(payload.reply, {
            ok: true,
            message: gameRunning
              ? `${addon.title} added. Restart Minecraft to use it.`
              : result.message || `${addon.title} added to your library.`,
          });
        } catch (err) {
          window.xclient?.replyModMenu?.(payload.reply, {
            ok: false,
            message: err instanceof Error ? err.message : `Could not add ${addon.title}`,
          });
        }
      })();
    });
  }, [installMod, profile.mcVersion, profile.loader, gameRunning]);

  const applyAccountResult = (result: {
    profile?: MsProfile | null;
    accounts?: MsProfile[];
    signedIn?: boolean;
    message?: string;
  }) => {
    if (result.accounts) setAccounts(result.accounts);
    if (result.signedIn === false || result.profile === null) {
      setAccount(result.profile ?? null);
    } else if (result.profile) {
      setAccount(result.profile);
    }
    if (result.message) setStatus(result.message);
  };

  const isPlaying = (uuid?: string | null) => {
    const id = String(uuid || '').replace(/-/g, '').toLowerCase();
    return games.some((g) => (g.uuid ? g.uuid === id : g.main));
  };
  // The Play / Close button belongs to the selected account; other accounts' games stay open.
  const accountPlaying = window.xclient?.listGames ? isPlaying(account?.uuid) : gameRunning;

  /** Play as another saved account, alongside any game that's already open. */
  const handlePlayAccount = (uuid: string) => runLaunch(null, { accountId: uuid });

  const handleLogin = async () => {
    if (!window.xclient?.loginMicrosoft) {
      setStatus('Microsoft sign-in is only available in the desktop app');
      return;
    }
    setAccountLoading(true);
    setStatus('Opening Microsoft sign-in…');
    try {
      const result = await window.xclient.loginMicrosoft();
      if (result.ok && result.profile) {
        applyAccountResult(result);
      } else {
        setStatus(result.message || 'Sign-in cancelled');
      }
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Microsoft sign-in failed');
    } finally {
      setAccountLoading(false);
    }
  };

  const handleLogout = async () => {
    if (!window.xclient?.logoutMicrosoft) {
      setAccount(null);
      setAccounts([]);
      return;
    }
    const result = await window.xclient.logoutMicrosoft();
    applyAccountResult({
      ...result,
      profile: result.profile ?? null,
      signedIn: result.signedIn,
    });
  };

  const handleSwitchAccount = async (uuid: string) => {
    if (!window.xclient?.switchAccount) return;
    try {
      const result = await window.xclient.switchAccount(uuid);
      applyAccountResult(result);
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not switch account');
    }
  };

  const handleRemoveAccount = async (uuid: string) => {
    if (!window.xclient?.removeAccount) return;
    try {
      const result = await window.xclient.removeAccount(uuid);
      applyAccountResult(result);
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not remove account');
    }
  };

  const handleInstall = (mod: CatalogMod) => {
    void installMod(mod, profile.mcVersion, profile.loader).then((result) => {
      if (result && !result.ok) {
        setStatus(result.message || `Could not install ${mod.title}`);
        return;
      }
      const missing = (result as { missingDeps?: Array<{ projectId?: string; title?: string }> })
        ?.missingDeps;
      if (missing?.length) {
        setStatus(result?.message || `Installed ${mod.title}, but some dependencies failed`);
        setIncompatible({
          title: 'Missing dependencies',
          subtitle:
            result?.message ||
            `${mod.title} needs more mods. Install them below, then Play again.`,
          mods: [],
          fixes: missing.map((d) => ({
            kind: 'install' as const,
            modId: d.projectId || d.title || '',
            label: d.title || d.projectId || 'mod',
          })),
        });
        return;
      }
      setStatus(
        result?.message ||
          (mod.kind === 'resourcepack'
            ? `Added resource pack · ${mod.title}`
            : `Installed ${mod.title}`),
      );
    });
  };

  const handleInstallMissingFixes = async (fixes: IncompatibleModsInfo['fixes']) => {
    const list = (fixes || []).filter((f) => f?.modId);
    if (!list.length || !window.xclient?.installMissingMods) {
      setStatus('No missing mods to install');
      return;
    }
    setStatus(`Installing ${list.length} missing mod${list.length === 1 ? '' : 's'}…`);
    try {
      const result = await window.xclient.installMissingMods({
        fixes: list,
        mcVersion: profile.mcVersion,
        loader: profile.loader,
      });
      for (const inst of result.installed || []) {
        if (!inst.projectId) continue;
        await installMod(
          {
            id: `mr-${inst.projectId}`,
            slug: inst.slug || inst.projectId,
            title: inst.title || inst.slug || inst.modId,
            description: 'Required dependency',
            source: 'modrinth',
            categories: [],
            downloads: 0,
            versions: [profile.mcVersion],
            loaders: [profile.loader],
            clientSide: 'required',
            kind: 'mod',
          },
          profile.mcVersion,
          profile.loader,
        );
      }
      if (result.ok || (result.installed?.length || 0) > 0) {
        setIncompatible(null);
        setStatus(result.message || 'Missing mods installed');
        // After React commits the library rows installMod just updated, or the sync would copy the old jars back.
        window.setTimeout(() => syncLibraryToGame(), 400);
      } else {
        setStatus(result.message || 'Could not install missing mods');
      }
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Could not install missing mods');
    }
  };

  useEffect(() => {
    if (!window.xclient?.onJavaInstallProgress) return;
    return window.xclient.onJavaInstallProgress((progress) => {
      setJavaProgress(progress);
    });
  }, []);

  useEffect(() => {
    if (!window.xclient?.onLaunchProgress) return;
    return window.xclient.onLaunchProgress((progress) => {
      if (typeof progress?.percent === 'number') {
        setLaunchProgress((prev) => Math.max(prev, progress.percent));
      }
      if (progress?.message) {
        setLaunchLabel(progress.message);
      }
    });
  }, []);

  // Keep the Minecraft mods/resourcepacks folders in sync with enable/disable.
  // Disable renames to *.disabled (never mass-deletes). Uninstall deletes explicitly.
  const skipLibrarySyncOnce = useRef(true);
  useEffect(() => {
    if (!window.xclient?.syncGameLibrary) return;
    if (skipLibrarySyncOnce.current) {
      skipLibrarySyncOnce.current = false;
      return;
    }
    if (launching) return;

    const timer = window.setTimeout(() => {
      syncLibraryToGame();
    }, 450);

    return () => window.clearTimeout(timer);
  }, [launchLibrary, profile.mcVersion, profile.loader, launching, syncLibraryToGame]);

  // Soft climb so the bar never sits still between IPC milestones
  useEffect(() => {
    if (!launching) return;
    const started = performance.now();
    let frame = 0;
    const tick = (now: number) => {
      const elapsed = now - started;
      // Ease toward ~85% over ~12s if backend is quiet
      const soft = Math.min(85, 8 + (elapsed / 12000) * 77);
      // Only commit visible steps: a new value every frame re-rendered the whole App at 60fps.
      setLaunchProgress((prev) => (prev >= 95 || soft - prev < 0.5 ? prev : soft));
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [launching]);

  const runLaunch = async (
    join?: { serverAddress?: string; serverName?: string } | null,
    { accountId }: { accountId?: string } = {},
  ) => {
    const target = join ?? pendingJoinRef.current;
    pendingJoinRef.current = null;
    const hasEnabledMods = launchLibrary.some(
      (i) =>
        i.enabled !== false &&
        i.kind !== 'resourcepack' &&
        i.kind !== 'modpack',
    );
    const launchLoader =
      profile.loader === 'vanilla' && hasEnabledMods ? 'fabric' : profile.loader;
    if (launchLoader !== profile.loader) {
      setProfile({ loader: launchLoader });
    }
    setLaunching(true);
    setLaunchOverlayHidden(false);
    setLaunchProgress(2);
    setLaunchLabel(target?.serverAddress ? `Joining ${target.serverName || target.serverAddress}…` : 'Launching Minecraft…');
    setCrashed(false);
    setStatus(
      target?.serverAddress
        ? `Launching into ${target.serverName || target.serverAddress}…`
        : `Launching ${profile.name} · MC ${profile.mcVersion} (${launchLoader})…`,
    );
    setPage('logs');

    if (!window.xclient?.launchMinecraft) {
      const started = performance.now();
      const animate = (now: number) => {
        const t = Math.min(1, (now - started) / 900);
        setLaunchProgress(Math.round(t * 100));
        if (t < 1) {
          requestAnimationFrame(animate);
          return;
        }
        setLaunching(false);
        setGameRunning(true);
        setStatus('Game running (browser preview)');
      };
      requestAnimationFrame(animate);
      return;
    }

    try {
      const result = await window.xclient.launchMinecraft({
        profileId: profile.id,
        accountId: accountId ?? account?.uuid,
        mcVersion: profile.mcVersion,
        loader: launchLoader,
        memoryMax: `${profile.memoryMaxGb ?? 4}G`,
        memoryMin: `${Math.max(1, Math.min(2, Math.floor((profile.memoryMaxGb ?? 4) / 2)))}G`,
        serverAddress: target?.serverAddress,
        serverName: target?.serverName,
        javaArgs: profile.javaArgs,
        envVars: profile.envVars,
        preLaunchHook: profile.preLaunchHook,
        wrapperCommand: profile.wrapperCommand,
        postExitHook: profile.postExitHook,
        library: launchLibrary.map((i) => ({
          id: i.id,
          kind: i.kind,
          filePath: i.filePath,
          fileName: i.fileName,
          enabled: i.enabled !== false,
          source: i.source,
          title: i.title,
          loader: i.loader,
          version: i.version,
        })),
      });
      setStatus(result.message);
      if (result.secondInstance) {
        setPage('play');
      } else if (result.cancelled) {
        setLaunchProgress(0);
        setGameRunning(false);
        setCrashed(false);
        setPage('play');
      } else if (result.needsLogin) {
        setAccount(null);
        setPage('play');
        void handleLogin();
      } else if (result.needsJavaDownload) {
        if (target?.serverAddress) pendingJoinRef.current = target;
        setPage('play');
        setJavaPrompt({
          major: result.javaMajor || 21,
          label: result.javaLabel || `Java ${result.javaMajor || 21}`,
          mcVersion: profile.mcVersion,
        });
        setPlayAfterJava(true);
        setJavaError(null);
        setJavaProgress(null);
      } else if (result.ok) {
        setLaunchProgress(100);
        setLaunchLabel('Minecraft started');
        setGameRunning(true);
        setCrashed(false);
        setPage('logs');
      } else if (result.incompatible) {
        setIncompatible(result.incompatible);
        setCrashed(true);
        setGameRunning(false);
      } else if (result.crashed) {
        setCrashed(true);
        setGameRunning(false);
        setPage('logs');
      }
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to launch Minecraft');
      void window.xclient.isGameRunning().then((r) => setGameRunning(r.running));
    } finally {
      setLaunching(false);
      setLaunchProgress(0);
      setLaunchLabel('Launching Minecraft…');
    }
  };

  const handleCancelLaunch = async () => {
    setStatus('Cancelling launch…');
    if (!window.xclient?.cancelLaunch) {
      setLaunching(false);
      setGameRunning(false);
      setStatus('Launch cancelled');
      setPage('play');
      return;
    }
    try {
      const result = await window.xclient.cancelLaunch();
      setStatus(result.message || 'Launch cancelled');
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Launch cancelled');
    }
    void window.xclient.isGameRunning().then((r) => setGameRunning(r.running));
    setCrashed(false);
  };

  const handlePlay = async (join?: { serverAddress?: string; serverName?: string }) => {
    if (window.xclient && !account) {
      setStatus('Sign in with Microsoft before playing');
      void handleLogin();
      return;
    }

    if (window.xclient?.getJavaStatus) {
      try {
        const java = await window.xclient.getJavaStatus(profile.mcVersion);
        if (java.needsDownload) {
          pendingJoinRef.current = join || null;
          setJavaPrompt({
            major: java.major,
            label: java.label,
            mcVersion: profile.mcVersion,
          });
          setPlayAfterJava(true);
          setJavaError(null);
          setJavaProgress(null);
          setStatus(`${java.label} is required. Confirm the download to continue`);
          return;
        }
      } catch {
        /* fall through to launch; backend will re-check */
      }
    }

    await runLaunch(join || null);
  };

  const handleJavaDownloadConfirm = async () => {
    if (!javaPrompt || !window.xclient?.installJava) return;
    setJavaInstalling(true);
    setJavaError(null);
    setJavaProgress({ phase: 'resolve', percent: 0, message: `Looking up ${javaPrompt.label}…` });
    setStatus(`Downloading ${javaPrompt.label}…`);
    try {
      const result = await window.xclient.installJava({ major: javaPrompt.major });
      if (!result.ok) {
        setJavaError(result.message || 'Download failed');
        setStatus(result.message || 'Java download failed');
        return;
      }
      setStatus(result.message);
      setJavaPrompt(null);
      setJavaProgress(null);
      if (playAfterJava) {
        setPlayAfterJava(false);
        await runLaunch();
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Java download failed';
      setJavaError(msg);
      setStatus(msg);
    } finally {
      setJavaInstalling(false);
    }
  };

  const handleClose = async () => {
    setStatus('Closing Minecraft…');
    setCrashed(false);
    if (!window.xclient?.closeMinecraft) {
      setGameRunning(false);
      setStatus('Minecraft closed');
      return;
    }
    try {
      const result = await window.xclient.closeMinecraft(account?.uuid);
      setStatus(result.message);
    } catch (err) {
      setStatus(err instanceof Error ? err.message : 'Failed to close Minecraft');
    } finally {
      void window.xclient.isGameRunning().then((r) => setGameRunning(r.running));
    }
  };

  const handleLibraryAction = async (kind: LibraryActionKind, mode: LibraryActionMode) => {
    if (!window.xclient?.exportLibraryZip) {
      setStatus('Export is only available in the desktop app');
      return;
    }
    const label = kind === 'mods' ? 'mods' : 'resource packs';
    setStatus(mode === 'share' ? `Preparing ${label} to share…` : `Exporting ${label}…`);
    try {
      const result = await window.xclient.exportLibraryZip({ kind, mode });
      if (result.cancelled) {
        setStatus('Export cancelled');
        return;
      }
      setStatus(result.message || (result.ok ? 'Done' : `Could not ${mode} ${label}`));
    } catch (err) {
      setStatus(err instanceof Error ? err.message : `Could not ${mode} ${label}`);
    }
  };

  return (
    <div className={`shell${window.xclient?.isDesktop ? ' shell-desktop' : ''}`}>
      <TitleBar />
      {uiRevealed && (
        <div className="app-scale-host">
          <div
            id="app-scale"
            className={`app app-enter${launching ? ' app-launching' : ''}`}
          >
          {launching && !launchOverlayHidden && (
            <XLoadingOverlay
              label={launchLabel}
              variant="launch"
              progress={launchProgress}
              onCancel={() => void handleCancelLaunch()}
              onDismiss={() => setLaunchOverlayHidden(true)}
            />
          )}
          <Sidebar
            active={page}
            onNavigate={(id) => {
              setPage(id);
              setSearch('');
            }}
            account={account}
            accounts={accounts}
            accountLoading={accountLoading}
            onLogin={() => void handleLogin()}
            onLogout={() => void handleLogout()}
            onSwitchAccount={(uuid) => void handleSwitchAccount(uuid)}
            onRemoveAccount={(uuid) => void handleRemoveAccount(uuid)}
            onPlayAccount={(uuid) => void handlePlayAccount(uuid)}
            isPlaying={isPlaying}
            gameRunning={games.length > 0}
            playDisabled={launching}
            onLibraryAction={(kind, mode) => void handleLibraryAction(kind, mode)}
          />
          <div className="main">
            {appUpdate?.status === 'ready' && (
              <div className="app-update-bar" role="status">
                <span>X Client {appUpdate.latest} is ready. It installs when you close X Client.</span>
                <button
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void window.xclient?.restartToUpdate?.()}
                >
                  Restart now
                </button>
              </div>
            )}
            <TopBar
              title={page === 'play' ? '' : TITLES[page]}
              profile={profile}
              profiles={profiles}
              onProfileChange={handleProfileChange}
              onSelectProfile={(id) => {
                selectProfile(id);
                const name = profiles.find((p) => p.id === id)?.name;
                if (name) setStatus(`Switched to profile · ${name}`);
              }}
              showSearch={page === 'browse' || page === 'library' || page === 'resources'}
              search={search}
              onSearchChange={setSearch}
              searchPlaceholder={
                page === 'resources'
                  ? 'Search resource packs…'
                  : page === 'library'
                    ? 'Search my mods…'
                    : 'Search mods…'
              }
            />
            {/* key: remount per page so the enter transition plays on every switch */}
            <main className="content" key={page}>
              <Suspense fallback={<div className="page-fallback" aria-hidden />}>
              {page === 'play' && (
                <PlayHub
                  profile={profile}
                  library={library}
                  launching={launching}
                  gameRunning={accountPlaying}
                  anyGameRunning={gameRunning || games.length > 0}
                  account={account}
                  onPlay={() => void handlePlay()}
                  onJoinServer={(server) =>
                    void handlePlay({ serverAddress: server.ip, serverName: server.name })
                  }
                  onClose={() => void handleClose()}
                  onBrowse={() => setPage('browse')}
                  onLogin={() => void handleLogin()}
                />
              )}
              {page === 'logs' && (
                <LogsView
                  gameRunning={gameRunning}
                  crashed={crashed}
                  onDismissCrash={() => setCrashed(false)}
                />
              )}
              {page === 'browse' && (
                <ModBrowser
                  query={search}
                  mcVersion={profile.mcVersion}
                  loader={profile.loader}
                  isInstalled={isInstalled}
                  onInstall={handleInstall}
                  onUninstall={(id) => {
                    void (async () => {
                      const result = await uninstall(id);
                      setStatus(result?.message || 'Mod removed');
                    })();
                  }}
                />
              )}
              {(page === 'library' || page === 'resources') && (
                <div className="update-all-bar">
                  <span className="lib-update-note">
                    {modUpdateCheck === 'checking'
                      ? `Checking for updates for ${profile.mcVersion}…`
                      : modUpdateCheck === 'failed'
                        ? "Can't reach Modrinth to check updates"
                        : pendingUpdates.length
                          ? `${pendingUpdates.length} mod/resource pack update${pendingUpdates.length === 1 ? '' : 's'} for ${profile.mcVersion}`
                          : `Mods and resource packs are up to date for ${profile.mcVersion}`}
                  </span>
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={!pendingUpdates.length || updatingMods.size > 0}
                    onClick={() => void updateAll()}
                  >
                    {updatingMods.size > 0 ? 'Updating…' : 'Update all'}
                  </button>
                </div>
              )}
              {page === 'library' && (
                <>
                  <ImportZone
                    kind="mod"
                    title="Import client mods"
                    subtitle="Drop in .jar files from anywhere: Fabric, Forge, or NeoForge client mods."
                    accept=".jar"
                    items={[]}
                    showList={false}
                    onAdd={(file, kind) => {
                      addLocalFile(file, kind);
                      setStatus(`Imported ${file.name}`);
                    }}
                    onRemove={(id) => {
                      void (async () => {
                        const result = await uninstall(id);
                        setStatus(result?.message || 'Mod removed');
                      })();
                    }}
                  />
                  <LibraryView
                    items={library}
                    query={search}
                    onRemove={(id) => {
                      void (async () => {
                        const result = await uninstall(id);
                        setStatus(result?.message || 'Mod removed');
                      })();
                    }}
                    onToggleEnabled={(id) => {
                      toggleEnabled(id);
                      const item = library.find((i) => i.id === id);
                      const nextEnabled = item ? item.enabled === false : true;
                      setStatus(
                        nextEnabled
                          ? `Enabled ${item?.title ?? 'mod'} on ${profile.name}`
                          : `Disabled ${item?.title ?? 'mod'} on ${profile.name}`,
                      );
                    }}
                    updates={modUpdates}
                    updateCheck={modUpdateCheck}
                    updating={updatingMods}
                    onUpdate={(id) => void updateMod(id)}
                  />
                </>
              )}
              {page === 'packs' && (
                <ImportZone
                  kind="modpack"
                  title="Add your own mod packs"
                  subtitle={`Import Modrinth (.mrpack), CurseForge, Prism/MultiMC, or bundled .zip packs for “${profile.name}”. Enable/disable is per profile.`}
                  accept=".mrpack,.zip"
                  items={packItems}
                  onAdd={(file, kind) => {
                    addLocalFile(file, kind);
                    setStatus(
                      file.path
                        ? `Installing mod pack · ${file.name}`
                        : `Mod pack added · ${file.name}. Use Add files so the path is saved`,
                    );
                  }}
                  onRemove={(id) => {
                    void (async () => {
                      const result = await uninstall(id);
                      setStatus(result?.message || 'Pack removed');
                    })();
                  }}
                  onToggleEnabled={(id) => {
                    toggleEnabled(id);
                    const item = library.find((i) => i.id === id);
                    const nextEnabled = item ? item.enabled === false : true;
                    setStatus(
                      nextEnabled
                        ? `Enabled ${item?.title ?? 'pack'} on ${profile.name}`
                        : `Disabled ${item?.title ?? 'pack'} on ${profile.name}`,
                    );
                  }}
                />
              )}
              {page === 'resources' && (
                <ImportZone
                  kind="resourcepack"
                  title="Custom resource packs"
                  subtitle={`Resource packs for profile “${profile.name}”. They get copied into the game's resourcepacks folder when enabled.`}
                  accept=".zip"
                  items={resourceItems}
                  query={search}
                  onAdd={(file, kind) => {
                    addLocalFile(file, kind);
                    setStatus(
                      file.path
                        ? `Resource pack added · ${file.name} → resourcepacks folder`
                        : `Resource pack added · ${file.name}. Use Add files so the path is saved`,
                    );
                  }}
                  onRemove={(id) => {
                    void (async () => {
                      const result = await uninstall(id);
                      setStatus(result?.message || 'Resource pack removed');
                    })();
                  }}
                  onToggleEnabled={(id) => {
                    toggleEnabled(id);
                    const item = library.find((i) => i.id === id);
                    const nextEnabled = item ? item.enabled === false : true;
                    setStatus(
                      nextEnabled
                        ? `Enabled ${item?.title ?? 'resource pack'} on ${profile.name}`
                        : `Disabled ${item?.title ?? 'resource pack'} on ${profile.name}`,
                    );
                  }}
                />
              )}
              {page === 'skins' && (
                <SkinsView
                  account={account}
                  onLogin={() => void handleLogin()}
                  onStatus={setStatus}
                />
              )}
              {page === 'totems' && (
                <TotemsView account={account} onStatus={setStatus} />
              )}
              {page === 'shaders' && (
                <ShadersView mcVersion={profile.mcVersion} loader={profile.loader} onStatus={setStatus} />
              )}
              {page === 'screenshots' && <ScreenshotsView onStatus={setStatus} />}
              {page === 'about' && <AboutView />}
              {page === 'settings' && (
                <SettingsView
                  profile={profile}
                  profiles={profiles}
                  account={account}
                  accounts={accounts}
                  accountLoading={accountLoading}
                  onProfileChange={handleProfileChange}
                  onSelectProfile={selectProfile}
                  onCreateProfile={() => createProfile()}
                  onDuplicateProfile={() => duplicateProfile()}
                  onDeleteProfile={deleteProfile}
                  onRenameProfile={renameProfile}
                  onExportCode={exportActiveProfileCode}
                  onImportCode={importProfileCode}
                  onLogin={() => void handleLogin()}
                  onSwitchAccount={(uuid) => void handleSwitchAccount(uuid)}
                  onRemoveAccount={(uuid) => void handleRemoveAccount(uuid)}
                  onStatus={setStatus}
                />
              )}
              </Suspense>
            </main>
            <footer className="status-bar">
              <span
                className={`dot${gameRunning ? ' running' : launching ? ' launching' : ''}`}
                aria-hidden
              />
              <span>{status}</span>
              <span style={{ marginLeft: 'auto' }}>
                {account ? account.name : 'Not signed in'} · {profile.name} ·{' '}
                {formatPlaytime(playtime.totalMs)}
                {gameRunning ? ` · session ${formatPlaytime(playtime.sessionMs)}` : ''} · MC{' '}
                {profile.mcVersion} · {profile.loader} · {profile.memoryMaxGb ?? 4} GB
              </span>
            </footer>
          </div>
          </div>
        </div>
      )}

      {bootVisible && (
        <XLoadingOverlay
          label="Loading X Client…"
          variant="boot"
          fading={bootFading}
          progress={bootProgress}
        />
      )}

      {incompatible && (
        <IncompatibleModsModal
          info={incompatible}
          account={account}
          onClose={() => setIncompatible(null)}
          onOpenLogs={() => {
            setIncompatible(null);
            setPage('logs');
          }}
          onInstallFixes={(fixes) => handleInstallMissingFixes(fixes)}
          onDisable={(mods) => {
            let n = 0;
            for (const mod of mods) {
              const needle = (mod.slug || mod.title || '').toLowerCase();
              if (!needle) continue;
              const hit = library.find((item) => {
                if (item.kind !== 'mod') return false;
                const hay = `${item.title || ''} ${item.fileName || ''} ${item.id || ''}`.toLowerCase();
                return hay.includes(needle) || hay.includes(mod.title.toLowerCase());
              });
              if (hit) {
                setEnabled(hit.id, false);
                n += 1;
              }
            }
            setIncompatible(null);
            setStatus(n ? `Disabled ${n} incompatible mod${n === 1 ? '' : 's'}` : 'No matching mods in your library');
            setPage('library');
          }}
        />
      )}

      {versionSwitch && (
        <VersionSwitchModal
          from={versionSwitch.from}
          to={versionSwitch.patch.mcVersion || profile.mcVersion}
          check={versionSwitch.check}
          busy={versionSwitch.busy}
          note={versionSwitch.note}
          onUpdate={() => void finishVersionSwitch(true)}
          onSwitchOnly={() => void finishVersionSwitch(false)}
          onCancel={() => setVersionSwitch(null)}
        />
      )}

      <JavaDownloadModal
        open={Boolean(javaPrompt)}
        label={javaPrompt?.label || 'Java'}
        major={javaPrompt?.major || 21}
        mcVersion={javaPrompt?.mcVersion || profile.mcVersion}
        installing={javaInstalling}
        progress={javaProgress}
        error={javaError}
        onConfirm={() => void handleJavaDownloadConfirm()}
        onCancel={() => {
          if (javaInstalling) return;
          setJavaPrompt(null);
          setPlayAfterJava(false);
          setJavaError(null);
          setJavaProgress(null);
          setStatus('Java download cancelled');
        }}
      />
    </div>
  );
}
