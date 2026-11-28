import { startTransition, useCallback, useEffect, useRef, useState, type CSSProperties } from 'react';
import {
  ACCENT_PRESETS,
  UI_SCALE_MAX,
  UI_SCALE_MIN,
  applyUiScale,
  loadAppearance,
  saveAppearance,
  type AccentMode,
  type AppearancePrefs,
} from '../appearance';
import {
  BUNDLED_CROSSHAIR_PRESETS,
  loadCrosshairPresets,
  prefsFromPreset,
  presetMatchesPrefs,
  type CrosshairPreset,
  type CrosshairPresetPack,
} from '../data/crosshairPresets';
import { isShortShareCode } from '../data/profileShare';
import type { Profile } from '../hooks/useLibrary';
import type { JavaInstallProgress, JavaRuntimeInfo, JavaStatus, MsProfile, ShortcutState } from '../types/xclient';
import { CrosshairMark, resolveCrosshairPaintColor, type CrosshairPrefs } from './CrosshairMark';
import { RecordingPanel } from './RecordingPanel';
import { SelectMenu } from './SelectMenu';

const HUD_SCALE_MIN = 50;
const HUD_SCALE_MAX = 200;

const CROSSHAIR_STYLES = [
  { value: 'cross', label: 'Classic' },
  { value: 'crossdot', label: 'Cross+' },
  { value: 'dot', label: 'Dot' },
  { value: 'circle', label: 'Circle' },
  { value: 'box', label: 'Box' },
  { value: 'arrow', label: 'Arrow' },
  { value: 'tshape', label: 'T' },
  { value: 'xcross', label: 'X' },
] as const;

const XH_COLORS = [
  { value: 'accent', name: 'Accent color' },
  { value: '#ffffff', name: 'White' },
  { value: '#22d3ee', name: 'Cyan' },
  { value: '#22c55e', name: 'Green' },
  { value: '#facc15', name: 'Yellow' },
  { value: '#f97316', name: 'Orange' },
  { value: '#f43f5e', name: 'Red' },
  { value: '#a855f7', name: 'Purple' },
  { value: '#000000', name: 'Black' },
] as const;

/** Preview backgrounds, to check the crosshair stays visible where you play. */
const XH_BACKDROPS = [
  { name: 'Sky', css: 'linear-gradient(180deg, #6f9df0, #a9c8f7)' },
  { name: 'Grass', css: 'repeating-conic-gradient(#5e9c3a 0% 25%, #568f35 0% 50%) 50% / 16px 16px' },
  { name: 'Stone', css: 'repeating-conic-gradient(#7a7a7a 0% 25%, #6e6e6e 0% 50%) 50% / 16px 16px' },
  { name: 'Night', css: 'radial-gradient(ellipse at center, #141a33 0%, #070912 75%)' },
  { name: 'Snow', css: 'repeating-conic-gradient(#f4f7fa 0% 25%, #e8edf2 0% 50%) 50% / 16px 16px' },
] as const;

const XH_DEFAULTS: CrosshairPrefs = {
  style: 'cross',
  color: 'accent',
  size: 16,
  gap: 4,
  thickness: 2,
  outline: true,
  dot: false,
  dynamic: true,
  showInF5: true,
};

function prefsFromInfo(p: Partial<CrosshairPrefs> | undefined): CrosshairPrefs {
  return {
    style: p?.style || 'cross',
    color: p?.color || 'accent',
    size: p?.size ?? 16,
    gap: p?.gap ?? 4,
    thickness: p?.thickness ?? 2,
    outline: p?.outline !== false,
    dot: p?.dot === true,
    dynamic: p?.dynamic !== false,
    showInF5: p?.showInF5 !== false,
  };
}

/** Accessible on/off switch (role=switch, keyboard and screen-reader friendly). */
function XhSwitch({
  checked,
  onChange,
  labelledBy,
  disabled = false,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  labelledBy: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-labelledby={labelledBy}
      disabled={disabled}
      className={`xh-switch${checked ? ' is-on' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span aria-hidden="true" />
    </button>
  );
}

function clampXh(n: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, Math.round(n)));
}

/** Run after the first paint so Settings chrome appears before IPC / heavy mounts. */
function afterFirstPaint(cb: () => void): () => void {
  let cancelled = false;
  let raf2 = 0;
  let idleId: number | undefined;
  let timeoutId: ReturnType<typeof setTimeout> | undefined;
  const win = window as Window & {
    requestIdleCallback?: (fn: () => void, opts?: { timeout: number }) => number;
    cancelIdleCallback?: (id: number) => void;
  };
  const raf1 = requestAnimationFrame(() => {
    raf2 = requestAnimationFrame(() => {
      const run = () => {
        if (!cancelled) cb();
      };
      if (typeof win.requestIdleCallback === 'function') {
        idleId = win.requestIdleCallback(run, { timeout: 180 });
      } else {
        timeoutId = setTimeout(run, 0);
      }
    });
  });
  return () => {
    cancelled = true;
    cancelAnimationFrame(raf1);
    if (raf2) cancelAnimationFrame(raf2);
    if (idleId != null) win.cancelIdleCallback?.(idleId);
    if (timeoutId != null) clearTimeout(timeoutId);
  };
}

export const MEMORY_OPTIONS = [
  { value: '2', label: '2 GB' },
  { value: '4', label: '4 GB' },
  { value: '6', label: '6 GB' },
  { value: '8', label: '8 GB' },
  { value: '12', label: '12 GB' },
  { value: '16', label: '16 GB' },
];

type Props = {
  profile: Profile;
  profiles: Profile[];
  account: MsProfile | null;
  accounts: MsProfile[];
  accountLoading?: boolean;
  onProfileChange: (patch: Partial<Profile>) => void;
  onSelectProfile: (id: string) => void;
  onCreateProfile: () => void;
  onDuplicateProfile: () => void;
  onDeleteProfile: (id: string) => void;
  onRenameProfile: (id: string, name: string) => void;
  onExportCode: () => Promise<{ code: string; short: boolean }> | { code: string; short: boolean };
  onImportCode: (code: string) =>
    | Promise<{
        profileName: string;
        itemCount: number;
        localOnly: number;
      }>
    | {
        profileName: string;
        itemCount: number;
        localOnly: number;
      };
  onLogin: () => void;
  onSwitchAccount: (uuid: string) => void;
  onRemoveAccount: (uuid: string) => void;
  onStatus?: (message: string) => void;
};

function avatar(account: MsProfile) {
  const id = account.uuid?.replace(/-/g, '');
  return id ? `https://mc-heads.net/avatar/${id}/64` : null;
}

export function SettingsView({
  profile,
  profiles,
  account,
  accounts,
  accountLoading,
  onProfileChange,
  onSelectProfile,
  onCreateProfile,
  onDuplicateProfile,
  onDeleteProfile,
  onRenameProfile,
  onExportCode,
  onImportCode,
  onLogin,
  onSwitchAccount,
  onRemoveAccount,
  onStatus,
}: Props) {
  const [gameDir, setGameDir] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState(profile.name);
  const [exportCode, setExportCode] = useState('');
  const [importCode, setImportCode] = useState('');
  const [javaNeeded, setJavaNeeded] = useState<JavaStatus | null>(null);
  const [javaInstalled, setJavaInstalled] = useState<JavaRuntimeInfo[]>([]);
  const [javaBusy, setJavaBusy] = useState(false);
  const [javaProgress, setJavaProgress] = useState<JavaInstallProgress | null>(null);
  const [shareBusy, setShareBusy] = useState(false);
  const [discordEnabled, setDiscordEnabled] = useState(false);
  const [discordConnected, setDiscordConnected] = useState(false);
  const [discordBusy, setDiscordBusy] = useState(false);
  const [localOnly, setLocalOnly] = useState(true);
  const [privacyBusy, setPrivacyBusy] = useState(false);
  const [fpsBoost, setFpsBoost] = useState({
    enabled: true,
    installPerfMods: true,
    applyVideoSettings: true,
    highPriority: true,
    minimizeLauncher: true,
  });
  const [fpsBoostBusy, setFpsBoostBusy] = useState(false);
  const [appearance, setAppearance] = useState<AppearancePrefs>(() => loadAppearance());
  const [crosshairEnabled, setCrosshairEnabled] = useState(false);
  const [crosshair, setCrosshair] = useState<CrosshairPrefs>(XH_DEFAULTS);
  const [xhBackdrop, setXhBackdrop] = useState(1);
  const xhUsesGap = !['dot', 'circle'].includes(crosshair.style);
  const xhUsesDot = crosshair.style === 'cross' || crosshair.style === 'box';
  const [xhPresets, setXhPresets] = useState<CrosshairPreset[]>(BUNDLED_CROSSHAIR_PRESETS);
  const [xhPresetSource, setXhPresetSource] = useState<CrosshairPresetPack['source']>('bundled');
  const [xhPresetsBusy, setXhPresetsBusy] = useState(false);
  /** Defer mounting the preset CrosshairMark grid until after first paint. */
  const [xhGridReady, setXhGridReady] = useState(false);
  const xhPersistTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const memoryValue = String(profile.memoryMaxGb ?? 4);
  const scalePersistTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [hudScalePct, setHudScalePct] = useState(100);
  const hudScalePersistTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const updateAppearance = (patch: Partial<AppearancePrefs>) => {
    setAppearance(saveAppearance(patch));
  };

  /** Smooth transform-only scale; debounce disk/IPC so dragging stays continuous. */
  const updateUiScaleLive = (raw: number) => {
    const uiScale = Math.min(UI_SCALE_MAX, Math.max(UI_SCALE_MIN, Math.round(raw)));
    // Light React update for the label only, scale is applied on the DOM ref path.
    setAppearance((prev) => (prev.uiScale === uiScale ? prev : { ...prev, uiScale }));
    applyUiScale(uiScale, { animate: true });
    if (scalePersistTimer.current) clearTimeout(scalePersistTimer.current);
    scalePersistTimer.current = setTimeout(() => {
      setAppearance(saveAppearance({ uiScale }));
    }, 120);
  };

  const updateHudScaleLive = (raw: number) => {
    const pct = Math.min(HUD_SCALE_MAX, Math.max(HUD_SCALE_MIN, Math.round(raw / 5) * 5));
    setHudScalePct(pct);
    if (hudScalePersistTimer.current) clearTimeout(hudScalePersistTimer.current);
    hudScalePersistTimer.current = setTimeout(() => {
      void window.xclient?.setHudScale?.({ scale: pct / 100 });
    }, 80);
  };

  useEffect(() => {
    return () => {
      if (scalePersistTimer.current) clearTimeout(scalePersistTimer.current);
      if (hudScalePersistTimer.current) clearTimeout(hudScalePersistTimer.current);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getHudScale) return;
        try {
          const info = await window.xclient.getHudScale();
          if (cancelled || !info?.ok || typeof info.scale !== 'number') return;
          const pct = Math.min(
            HUD_SCALE_MAX,
            Math.max(HUD_SCALE_MIN, Math.round(info.scale * 100)),
          );
          startTransition(() => setHudScalePct(pct));
        } catch {
          /* keep default */
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  useEffect(() => {
    setRenameValue(profile.name);
    setExportCode('');
  }, [profile.id, profile.name]);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        try {
          const dir = await window.xclient?.getGameDir?.();
          if (!cancelled && dir) startTransition(() => setGameDir(dir));
        } catch {
          if (!cancelled) setGameDir(null);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  const refreshJava = useCallback(async () => {
    if (!window.xclient?.getJavaStatus) return;
    try {
      const status = await window.xclient.getJavaStatus(profile.mcVersion);
      startTransition(() => {
        setJavaNeeded(status);
        setJavaInstalled(status.installed || []);
      });
    } catch (err) {
      console.warn('[X Client] Java status check failed:', err);
    }
  }, [profile.mcVersion]);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      if (!cancelled) void refreshJava();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, [refreshJava]);

  useEffect(() => {
    if (!window.xclient?.onJavaInstallProgress) return;
    return window.xclient.onJavaInstallProgress((progress) => {
      setJavaProgress(progress);
    });
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getDiscordSettings) return;
        try {
          const info = await window.xclient.getDiscordSettings();
          if (cancelled) return;
          startTransition(() => {
            setDiscordEnabled(info.enabled);
            setDiscordConnected(Boolean(info.connected));
          });
        } catch (err) {
          console.warn('[X Client] Loading Discord settings failed:', err);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getPerformanceSettings) return;
        try {
          const info = await window.xclient.getPerformanceSettings();
          if (cancelled || !info?.ok) return;
          startTransition(() => {
            setFpsBoost({
              enabled: info.enabled !== false,
              installPerfMods: info.installPerfMods !== false,
              applyVideoSettings: info.applyVideoSettings !== false,
              highPriority: info.highPriority !== false,
              minimizeLauncher: info.minimizeLauncher !== false,
            });
          });
        } catch (err) {
          console.warn('[X Client] Loading performance settings failed:', err);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getPrivacy) return;
        try {
          const info = await window.xclient.getPrivacy();
          if (cancelled || !info) return;
          startTransition(() => {
            setLocalOnly(info.localOnly !== false);
          });
        } catch (err) {
          console.warn('[X Client] Loading privacy settings failed:', err);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  const [startup, setStartup] = useState<{ supported: boolean; openAtLogin: boolean } | null>(null);
  const [startupBusy, setStartupBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getStartup) return;
        try {
          const info = await window.xclient.getStartup();
          if (!cancelled && info) setStartup(info);
        } catch (err) {
          console.warn('[X Client] Loading startup settings failed:', err);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  const [shortcuts, setShortcuts] = useState<ShortcutState | null>(null);
  const [shortcutBusy, setShortcutBusy] = useState<'desktop' | 'startMenu' | null>(null);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void window.xclient?.getShortcuts?.().then(
        (info) => {
          if (!cancelled && info) setShortcuts(info);
        },
        () => {},
      );
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  const saveShortcut = async (which: 'desktop' | 'startMenu', on: boolean) => {
    if (!window.xclient?.setShortcut) return;
    setShortcutBusy(which);
    const where = which === 'desktop' ? 'desktop' : 'Start menu';
    try {
      const info = await window.xclient.setShortcut(which, on);
      setShortcuts(info);
      onStatus?.(on ? `X Client shortcut added to your ${where}` : `Removed the X Client shortcut from your ${where}`);
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not change the shortcut');
    } finally {
      setShortcutBusy(null);
    }
  };

  const saveStartup = async (on: boolean) => {
    if (!window.xclient?.setStartup) return;
    setStartupBusy(true);
    try {
      const info = await window.xclient.setStartup(on);
      setStartup(info);
      onStatus?.(info.openAtLogin ? 'X Client will open when you turn on your PC' : 'X Client won’t open on startup anymore');
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not change the startup setting');
    } finally {
      setStartupBusy(false);
    }
  };

  const savePrivacy = async (nextLocalOnly: boolean) => {
    if (!window.xclient?.setPrivacy) {
      onStatus?.('Privacy lock is only available in the desktop app');
      return;
    }
    setPrivacyBusy(true);
    try {
      const info = await window.xclient.setPrivacy({ localOnly: nextLocalOnly });
      const locked = info.localOnly !== false;
      setLocalOnly(locked);
      if (locked) {
        setDiscordEnabled(false);
        setDiscordConnected(false);
        onStatus?.(
          'Local only is on, so Discord stays off. Share codes and your cape still work for other X Client players.',
        );
      } else {
        onStatus?.(
          'Local only is off, so Discord can share your activity. Share codes and capes were already available.',
        );
      }
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not update privacy settings');
    } finally {
      setPrivacyBusy(false);
    }
  };

  const saveDiscord = async (patch: { enabled?: boolean }) => {
    if (!window.xclient?.setDiscordSettings) {
      onStatus?.('Discord activity is only available in the desktop app');
      return;
    }
    setDiscordBusy(true);
    try {
      const info = await window.xclient.setDiscordSettings({
        ...patch,
        profileName: profile.name,
        mcVersion: profile.mcVersion,
        loader: profile.loader,
      });
      setDiscordEnabled(info.enabled);
      setDiscordConnected(Boolean(info.connected));
      onStatus?.(
        info.enabled
          ? info.connected
            ? 'Discord activity connected. Your Discord profile shows Playing X Client'
            : info.error
              ? `Discord activity: ${info.error}`
              : 'Discord activity enabled. Waiting for the Discord app…'
          : 'Discord activity turned off',
      );
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not update Discord settings');
    } finally {
      setDiscordBusy(false);
    }
  };

  const saveFpsBoost = async (
    patch: Partial<{
      enabled: boolean;
      installPerfMods: boolean;
      applyVideoSettings: boolean;
      highPriority: boolean;
      minimizeLauncher: boolean;
    }>,
  ) => {
    if (!window.xclient?.setPerformanceSettings) {
      onStatus?.('FPS Boost is only available in the desktop app');
      return;
    }
    setFpsBoostBusy(true);
    try {
      const info = await window.xclient.setPerformanceSettings(patch);
      setFpsBoost({
        enabled: info.enabled !== false,
        installPerfMods: info.installPerfMods !== false,
        applyVideoSettings: info.applyVideoSettings !== false,
        highPriority: info.highPriority !== false,
        minimizeLauncher: info.minimizeLauncher !== false,
      });
      const parked = info.applied?.parkedMods?.length ?? 0;
      if (typeof patch.enabled === 'boolean') {
        onStatus?.(
          info.enabled
            ? 'FPS Boost on. Settings apply the next time you Play'
            : parked > 0
              ? `FPS Boost off. Removed ${parked} performance mod(s) from the mods folder`
              : 'FPS Boost off. Using vanilla launch settings',
        );
      } else if (typeof patch.installPerfMods === 'boolean') {
        onStatus?.(
          info.installPerfMods && info.enabled
            ? 'Performance mods on. The Sodium pack installs the next time you Play'
            : parked > 0
              ? `Performance mods off. Removed ${parked} mod(s)`
              : 'Performance mods off',
        );
      } else {
        onStatus?.('FPS Boost settings saved');
      }
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Could not update FPS Boost');
    } finally {
      setFpsBoostBusy(false);
    }
  };

  const downloadJava = async (major: number, label: string) => {
    if (!window.xclient?.installJava) {
      onStatus?.('Java download is only available in the desktop app');
      return;
    }
    const ok = window.confirm(
      `Download ${label} into X Client?\n\nIt installs under %AppData%\\.xclient\\runtime and is only used by this launcher.`,
    );
    if (!ok) return;
    setJavaBusy(true);
    setJavaProgress({ phase: 'resolve', percent: 0, message: `Looking up ${label}…` });
    onStatus?.(`Downloading ${label}…`);
    try {
      const result = await window.xclient.installJava({ major });
      onStatus?.(result.message);
      await refreshJava();
    } catch (err) {
      onStatus?.(err instanceof Error ? err.message : 'Java download failed');
    } finally {
      setJavaBusy(false);
      setJavaProgress(null);
    }
  };

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      void (async () => {
        if (!window.xclient?.getCrosshairPrefs) return;
        try {
          const info = await window.xclient.getCrosshairPrefs();
          if (cancelled || !info?.ok) return;
          startTransition(() => {
            setCrosshairEnabled(Boolean(info.enabled));
            if (info.prefs) setCrosshair(prefsFromInfo(info.prefs));
          });
        } catch (err) {
          console.warn('[X Client] Loading crosshair settings failed:', err);
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const stop = afterFirstPaint(() => {
      startTransition(() => {
        if (!cancelled) setXhGridReady(true);
      });
      void (async () => {
        try {
          const pack = await loadCrosshairPresets();
          if (cancelled) return;
          startTransition(() => {
            setXhPresets(pack.presets);
            setXhPresetSource(pack.source);
          });
        } catch {
          /* keep bundled */
        }
      })();
    });
    return () => {
      cancelled = true;
      stop();
    };
  }, []);

  useEffect(() => {
    return () => {
      if (xhPersistTimer.current) clearTimeout(xhPersistTimer.current);
    };
  }, []);

  const saveCrosshair = async (
    patch: {
      enabled?: boolean;
      prefs?: Partial<CrosshairPrefs>;
    },
    opts?: { quiet?: boolean },
  ) => {
    if (!window.xclient?.setCrosshairPrefs) {
      onStatus?.('Crosshair settings are only available in the desktop app');
      return;
    }
    try {
      const nextPrefs = { ...crosshair, ...(patch.prefs || {}) };
      // Changing style/metrics should turn the custom crosshair on so Settings
      // actually apply in-game (otherwise preview updates but vanilla stays).
      const enableNext =
        typeof patch.enabled === 'boolean'
          ? patch.enabled
          : patch.prefs
            ? true
            : undefined;
      const info = await window.xclient.setCrosshairPrefs({
        enabled: enableNext,
        prefs: nextPrefs,
      });
      setCrosshairEnabled(Boolean(info.enabled));
      if (info.prefs) setCrosshair(prefsFromInfo(info.prefs));
      if (!opts?.quiet) {
        onStatus?.(
          typeof patch.enabled === 'boolean'
            ? patch.enabled
            ? 'Custom crosshair enabled'
            : 'Custom crosshair disabled'
          : 'Crosshair settings saved',
      );
      }
    } catch {
      onStatus?.('Could not save crosshair settings');
    }
  };

  const applyCrosshairLive = (prefs: Partial<CrosshairPrefs>, persistMs = 120) => {
    setCrosshair((prev) => {
      const next = { ...prev, ...prefs };
      if (xhPersistTimer.current) clearTimeout(xhPersistTimer.current);
      xhPersistTimer.current = setTimeout(() => {
        void saveCrosshair({ prefs: next }, { quiet: true });
      }, persistMs);
      return next;
    });
  };

  const applyCrosshairPreset = (preset: CrosshairPreset) => {
    // Presets set the shape; keep the player's own dot / target color / F5 choices.
    const prefs = { ...crosshair, ...prefsFromPreset(preset) };
    setCrosshair(prefs);
    if (xhPersistTimer.current) clearTimeout(xhPersistTimer.current);
    void saveCrosshair({ prefs }, { quiet: true });
    onStatus?.(`Applied ${preset.name} crosshair`);
  };

  const refreshXhPresets = async () => {
    setXhPresetsBusy(true);
    try {
      const pack = await loadCrosshairPresets();
      setXhPresets(pack.presets);
      setXhPresetSource(pack.source);
      onStatus?.(
        pack.source === 'web'
          ? 'Loaded crosshair presets from the web'
          : pack.source === 'local'
            ? 'Loaded local crosshair presets'
            : 'Using built-in crosshair presets',
      );
    } catch {
      onStatus?.('Could not refresh crosshair presets');
    } finally {
      setXhPresetsBusy(false);
    }
  };

  const setXhMetric = (key: 'size' | 'gap' | 'thickness', raw: number) => {
    const ranges = { size: [0, 48], gap: [0, 24], thickness: [0, 8] } as const;
    const [lo, hi] = ranges[key];
    applyCrosshairLive({ [key]: clampXh(raw, lo, hi) });
  };

  return (
    <div className="settings-page">
      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Startup</h3>
          <p>Open X Client by itself when you turn on your PC.</p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Start with Windows</strong>
              <span>
                {startup && !startup.supported
                  ? 'Only works in the X-Client.exe build'
                  : startup?.openAtLogin
                    ? 'Opens when you sign in to Windows'
                    : 'You open it yourself'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${startup?.openAtLogin ? 'btn-primary' : 'btn-ghost'}`}
              disabled={startupBusy || !startup?.supported || !window.xclient?.setStartup}
              onClick={() => void saveStartup(!startup?.openAtLogin)}
            >
              {startupBusy ? 'Saving…' : startup?.openAtLogin ? 'On' : 'Off'}
            </button>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Shortcuts</h3>
          <p>
            Open X Client from your desktop or Start menu. Updates install over the same file, so the
            shortcut always opens the newest version, and if you move X-Client.exe the shortcut follows
            it next time you open X Client.
          </p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Desktop shortcut</strong>
              <span>
                {shortcuts && !shortcuts.supported
                  ? 'Only works in the X-Client.exe build'
                  : shortcuts?.desktop
                    ? 'On your desktop · always opens the latest X Client'
                    : 'No shortcut'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${shortcuts?.desktop ? 'btn-primary' : 'btn-ghost'}`}
              disabled={shortcutBusy !== null || !shortcuts?.supported || !window.xclient?.setShortcut}
              onClick={() => void saveShortcut('desktop', !shortcuts?.desktop)}
            >
              {shortcutBusy === 'desktop' ? 'Saving…' : shortcuts?.desktop ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Start menu shortcut</strong>
              <span>
                {shortcuts && !shortcuts.supported
                  ? 'Only works in the X-Client.exe build'
                  : shortcuts?.startMenu
                    ? 'In Start · search “X Client” or pin it to the taskbar'
                    : 'No shortcut'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${shortcuts?.startMenu ? 'btn-primary' : 'btn-ghost'}`}
              disabled={shortcutBusy !== null || !shortcuts?.supported || !window.xclient?.setShortcut}
              onClick={() => void saveShortcut('startMenu', !shortcuts?.startMenu)}
            >
              {shortcutBusy === 'startMenu' ? 'Saving…' : shortcuts?.startMenu ? 'On' : 'Off'}
            </button>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Privacy</h3>
          <p>
            Keep X Client on this PC. Microsoft sign-in still works so you can play. Custom capes
            still show to other people using X Client.
          </p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Local only</strong>
              <span>
                {localOnly
                  ? 'Discord stays off. Copy share code still sends that profile to a friend. Your cape still uploads so other X Client players can see it in-game.'
                  : 'Discord activity can send extra data off this PC. Share codes and capes are shared when you use them.'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${localOnly ? 'btn-primary' : 'btn-ghost'}`}
              disabled={privacyBusy || !window.xclient?.setPrivacy}
              onClick={() => void savePrivacy(!localOnly)}
            >
              {privacyBusy ? 'Saving…' : localOnly ? 'On' : 'Off'}
            </button>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Appearance</h3>
          <p>Launcher chrome, accent, and how big the in-game HUD is.</p>
        </div>
        <div className="settings-card settings-card-stack">
          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>UI scale</strong>
                <span>
                  Shrink or enlarge the launcher interface ({appearance.uiScale}%). Default 100%.
                </span>
              </div>
              <div className="settings-scale-controls">
                <input
                  type="range"
                  min={UI_SCALE_MIN}
                  max={UI_SCALE_MAX}
                  step={5}
                  value={appearance.uiScale}
                  aria-label="UI scale"
                  onChange={(e) => updateUiScaleLive(Number(e.target.value))}
                />
                <div className="settings-scale-actions">
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() =>
                      updateUiScaleLive(Math.max(UI_SCALE_MIN, appearance.uiScale - 5))
                    }
                  >
                    −
                  </button>
                  <span className="settings-scale-value">{appearance.uiScale}%</span>
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() =>
                      updateUiScaleLive(Math.min(UI_SCALE_MAX, appearance.uiScale + 5))
                    }
                  >
                    +
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() => updateUiScaleLive(100)}
                  >
                    Reset
                  </button>
                </div>
              </div>
            </div>
          </div>

          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>HUD scale</strong>
                <span>
                  Makes the whole in-game HUD bigger or smaller ({hudScalePct}%). Default 100%.
                </span>
              </div>
              <div className="settings-scale-controls">
                <input
                  type="range"
                  min={HUD_SCALE_MIN}
                  max={HUD_SCALE_MAX}
                  step={5}
                  value={hudScalePct}
                  aria-label="HUD scale"
                  onChange={(e) => updateHudScaleLive(Number(e.target.value))}
                />
                <div className="settings-scale-actions">
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() => updateHudScaleLive(Math.max(HUD_SCALE_MIN, hudScalePct - 5))}
                  >
                    −
                  </button>
                  <span className="settings-scale-value">{hudScalePct}%</span>
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() => updateHudScaleLive(Math.min(HUD_SCALE_MAX, hudScalePct + 5))}
                  >
                    +
                  </button>
                  <button type="button" className="btn btn-ghost" onClick={() => updateHudScaleLive(100)}>
                    Reset
                  </button>
                </div>
              </div>
            </div>
          </div>

          <div className="settings-block">
            <div className="settings-row">
              <div className="settings-row-copy">
                <strong>24-hour clock</strong>
                <span>
                  HUD and launcher clock use 14:05 instead of 2:05 PM.
                </span>
              </div>
              <button
                type="button"
                className={`btn ${appearance.militaryTime ? 'btn-primary' : 'btn-ghost'}`}
                onClick={() => updateAppearance({ militaryTime: !appearance.militaryTime })}
              >
                {appearance.militaryTime ? 'On' : 'Off'}
              </button>
            </div>
          </div>

          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>Accent color</strong>
                <span>Presets, custom color, or animated rainbow. Text stays black.</span>
              </div>
              <div className="settings-accent-row">
                <div className="settings-accent-presets" role="list">
                  {ACCENT_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      className={`settings-accent-swatch${
                        appearance.accentMode === 'solid' &&
                        appearance.accentColor === preset.color
                          ? ' active'
                          : ''
                      }`}
                      style={{ '--swatch': preset.color } as CSSProperties}
                      title={preset.label}
                      aria-label={preset.label}
                      onClick={() =>
                        updateAppearance({ accentColor: preset.color, accentMode: 'solid' })
                      }
                    />
                  ))}
                  <label className="settings-accent-custom" title="Custom color">
                    <input
                      type="color"
                      value={appearance.accentColor}
                      aria-label="Custom accent color"
                      onChange={(e) =>
                        updateAppearance({ accentColor: e.target.value, accentMode: 'solid' })
                      }
                    />
                    <span>Custom</span>
                  </label>
                </div>
                <button
                  type="button"
                  className={`btn ${appearance.accentMode === 'rainbow' ? 'btn-primary' : 'btn-ghost'}`}
                  onClick={() => {
                    const next: AccentMode =
                      appearance.accentMode === 'rainbow' ? 'solid' : 'rainbow';
                    updateAppearance({ accentMode: next });
                  }}
                >
                  {appearance.accentMode === 'rainbow' ? 'Rainbow on' : 'Rainbow mode'}
                </button>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="settings-section" aria-labelledby="xh-title">
        <div className="settings-section-head">
          <h3 id="xh-title">Crosshair</h3>
          <p>
            Replaces the vanilla crosshair in game. Changes show up live, and the preview is drawn
            exactly the way the game draws it. You can also edit it in game from Right Shift.
          </p>
        </div>
        <div className="settings-crosshair-layout">
          <div className="settings-card settings-card-stack">
            <div className="settings-block">
              <div className="settings-row">
                <div className="settings-row-copy">
                  <strong id="xh-enable-label">Custom crosshair</strong>
                  <span>{crosshairEnabled ? 'On: the game uses the crosshair below.' : 'Off: the game uses the vanilla crosshair.'}</span>
                </div>
                <XhSwitch
                  checked={crosshairEnabled}
                  labelledBy="xh-enable-label"
                  onChange={(next) => void saveCrosshair({ enabled: next })}
                />
              </div>
            </div>

            <div className="settings-block">
              <div className="settings-row settings-row-stack">
                <div className="settings-row-copy">
                  <strong id="xh-shape-label">Shape</strong>
                </div>
                <div className="settings-xh-styles" role="group" aria-labelledby="xh-shape-label">
                  {CROSSHAIR_STYLES.map((opt) => {
                    const active = crosshair.style === opt.value;
                    return (
                      <button
                        key={opt.value}
                        type="button"
                        aria-pressed={active}
                        className={`settings-xh-style${active ? ' is-active' : ''}`}
                        onClick={() => applyCrosshairLive({ style: opt.value }, 0)}
                      >
                        <div className="settings-xh-style-stage">
                          <CrosshairMark
                            prefs={{ ...crosshair, style: opt.value, size: 13, gap: opt.value === 'circle' ? 8 : 4, thickness: 1, dot: false }}
                            color={resolveCrosshairPaintColor(crosshair.color, appearance.accentColor)}
                            scale={2}
                          />
                        </div>
                        <em>{opt.label}</em>
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            <div className="settings-block">
              <div className="settings-row settings-row-stack">
                <div className="settings-row-copy">
                  <strong id="xh-color-label">Color</strong>
                  <span>Bright colors with the outline on stay easiest to see.</span>
                </div>
                <div className="settings-xh-swatches" role="group" aria-labelledby="xh-color-label">
                  {XH_COLORS.map((c) => {
                    const active = crosshair.color.toLowerCase() === c.value;
                    return (
                      <button
                        key={c.value}
                        type="button"
                        className={`settings-xh-swatch${active ? ' is-active' : ''}`}
                        aria-pressed={active}
                        aria-label={c.name}
                        title={c.name}
                        style={{ background: c.value === 'accent' ? 'var(--accent)' : c.value }}
                        onClick={() => applyCrosshairLive({ color: c.value }, 0)}
                      />
                    );
                  })}
                  <label className="settings-xh-swatch settings-xh-swatch-custom" title="Pick any color">
                    <input
                      type="color"
                      value={crosshair.color === 'accent' ? appearance.accentColor : crosshair.color}
                      aria-label="Custom crosshair color"
                      onChange={(e) => applyCrosshairLive({ color: e.target.value.toLowerCase() })}
                    />
                    <span aria-hidden="true">+</span>
                  </label>
                </div>
              </div>
            </div>

            <div className="settings-block settings-xh-metrics">
              {(
                [
                  { key: 'size' as const, label: 'Size', hint: 'How big it is, end to end', min: 0, max: 48 },
                  { key: 'gap' as const, label: 'Gap', hint: xhUsesGap ? 'Space in the middle' : 'Not used by this shape', min: 0, max: 24 },
                  { key: 'thickness' as const, label: 'Thickness', hint: 'Line, ring or dot width', min: 0, max: 8 },
                ] as const
              ).map((metric) => (
                <div key={metric.key} className={`settings-xh-metric${metric.key === 'gap' && !xhUsesGap ? ' is-unused' : ''}`}>
                  <div className="settings-xh-metric-copy">
                    <strong>
                      {metric.label}
                      <em>{crosshair[metric.key]}</em>
                    </strong>
                    <span>{metric.hint}</span>
                  </div>
                  <div className="settings-xh-metric-controls">
                    <input
                      type="range"
                      min={metric.min}
                      max={metric.max}
                      step={1}
                      value={crosshair[metric.key]}
                      aria-label={metric.label}
                      aria-valuetext={`${crosshair[metric.key]} pixels`}
                      onChange={(e) => setXhMetric(metric.key, Number(e.target.value))}
                    />
                    <div className="settings-xh-stepper">
                      <button
                        type="button"
                        aria-label={`Decrease ${metric.label}`}
                        onClick={() => setXhMetric(metric.key, crosshair[metric.key] - 1)}
                      >
                        −
                      </button>
                      <input
                        type="number"
                        min={metric.min}
                        max={metric.max}
                        step={1}
                        value={crosshair[metric.key]}
                        aria-label={`${metric.label} pixels`}
                        onChange={(e) => setXhMetric(metric.key, Number(e.target.value))}
                      />
                      <button
                        type="button"
                        aria-label={`Increase ${metric.label}`}
                        onClick={() => setXhMetric(metric.key, crosshair[metric.key] + 1)}
                      >
                        +
                      </button>
                    </div>
                  </div>
                </div>
              ))}
            </div>

            <div className="settings-block settings-xh-toggles">
              {(
                [
                  { key: 'outline' as const, label: 'Outline', hint: 'Dark edge so it shows on bright blocks', on: crosshair.outline, enabled: true },
                  { key: 'dot' as const, label: 'Center dot', hint: xhUsesDot ? 'Small dot in the middle' : 'Only for Classic and Box', on: Boolean(crosshair.dot), enabled: xhUsesDot },
                  { key: 'dynamic' as const, label: 'Red/green on targets', hint: 'Red on players and hostile mobs, green on others', on: crosshair.dynamic !== false, enabled: true },
                  { key: 'showInF5' as const, label: 'Show in third person', hint: 'Keep it on screen in F5', on: crosshair.showInF5 !== false, enabled: true },
                ] as const
              ).map((t) => (
                <div key={t.key} className={`settings-row${t.enabled ? '' : ' is-unused'}`}>
                  <div className="settings-row-copy">
                    <strong id={`xh-${t.key}-label`}>{t.label}</strong>
                    <span>{t.hint}</span>
                  </div>
                  <XhSwitch
                    checked={t.on}
                    disabled={!t.enabled}
                    labelledBy={`xh-${t.key}-label`}
                    onChange={(next) => applyCrosshairLive({ [t.key]: next }, 0)}
                  />
                </div>
              ))}
            </div>

            <div className="settings-block settings-xh-presets-block">
              <div className="settings-xh-presets-head">
                <div className="settings-row-copy">
                  <strong>Presets</strong>
                  <span>
                    {xhPresetSource === 'web'
                      ? 'Loaded from the web'
                      : xhPresetSource === 'local'
                        ? 'Loaded from local pack'
                        : 'Built-in pack'}{' '}
                    · click one to use it
                  </span>
                </div>
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={xhPresetsBusy}
                  onClick={() => void refreshXhPresets()}
                >
                  {xhPresetsBusy ? 'Refreshing…' : 'Refresh'}
                </button>
              </div>
              <div className="settings-xh-presets-grid" role="group" aria-label="Crosshair presets">
                {!xhGridReady
                  ? Array.from({ length: 6 }, (_, i) => (
                      <div
                        key={`xh-skel-${i}`}
                        className="settings-xh-preset settings-xh-preset-skeleton"
                        aria-hidden="true"
                      >
                        <div className="settings-xh-preset-stage" />
                        <strong>&nbsp;</strong>
                        <span>&nbsp;</span>
                      </div>
                    ))
                  : xhPresets.map((preset) => {
                      const active = presetMatchesPrefs(preset, crosshair);
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          aria-pressed={active}
                          className={`settings-xh-preset${active ? ' is-active' : ''}`}
                          onClick={() => applyCrosshairPreset(preset)}
                          title={preset.description}
                        >
                          <div className="settings-xh-preset-stage">
                            <CrosshairMark
                              prefs={prefsFromPreset(preset)}
                              color={resolveCrosshairPaintColor(preset.color, appearance.accentColor)}
                              scale={2}
                            />
                          </div>
                          <strong>{preset.name}</strong>
                          <span>{preset.description}</span>
                        </button>
                      );
                    })}
              </div>
            </div>
          </div>

          <aside className="settings-crosshair-preview" aria-label="Crosshair preview">
            <span className="settings-crosshair-preview-label">Preview · in-game size</span>
            <div
              className="settings-crosshair-preview-stage"
              style={{ background: XH_BACKDROPS[xhBackdrop].css }}
              role="img"
              aria-label={`${CROSSHAIR_STYLES.find((o) => o.value === crosshair.style)?.label || 'Crosshair'} crosshair on ${XH_BACKDROPS[xhBackdrop].name.toLowerCase()}`}
            >
              <CrosshairMark
                prefs={crosshair}
                color={resolveCrosshairPaintColor(crosshair.color, appearance.accentColor)}
                className="settings-crosshair-preview-mark"
                scale={4}
              />
            </div>
            <div className="settings-xh-backdrops" role="radiogroup" aria-label="Preview background">
              {XH_BACKDROPS.map((b, i) => (
                <button
                  key={b.name}
                  type="button"
                  role="radio"
                  aria-checked={i === xhBackdrop}
                  className={`settings-xh-backdrop${i === xhBackdrop ? ' is-active' : ''}`}
                  style={{ background: b.css }}
                  title={b.name}
                  aria-label={`${b.name} background`}
                  onClick={() => setXhBackdrop(i)}
                />
              ))}
            </div>
            <span className="settings-xh-backdrop-name">{XH_BACKDROPS[xhBackdrop].name}</span>
            <button type="button" className="btn btn-ghost" onClick={() => applyCrosshairLive({ ...XH_DEFAULTS }, 0)}>
              Reset to default
            </button>
          </aside>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Microsoft accounts</h3>
          <p>Save multiple Minecraft accounts and switch who you play as.</p>
        </div>
        <div className="settings-card">
          {accounts.length === 0 ? (
            <div className="settings-row">
              <div className="settings-row-copy">
                <strong>No accounts signed in</strong>
                <span>Add a Microsoft account that owns Minecraft: Java Edition.</span>
              </div>
              <button
                type="button"
                className="btn btn-primary"
                onClick={onLogin}
                disabled={accountLoading}
              >
                {accountLoading ? 'Opening…' : 'Sign in'}
              </button>
            </div>
          ) : (
            <div className="settings-account-list">
              {accounts.map((a) => {
                const active =
                  a.uuid.replace(/-/g, '').toLowerCase() ===
                  account?.uuid?.replace(/-/g, '').toLowerCase();
                const img = avatar(a);
                return (
                  <div className={`settings-account-row${active ? ' active' : ''}`} key={a.uuid}>
                    {img ? (
                      <img className="account-skin" src={img} alt="" width={40} height={40} />
                    ) : (
                      <div className="account-skin placeholder">{a.name.charAt(0)}</div>
                    )}
                    <div className="settings-row-copy">
                      <strong>
                        {a.name}
                        {active ? ' · Active' : ''}
                      </strong>
                      <span>Microsoft · Java Edition</span>
                    </div>
                    <div className="settings-account-actions">
                      {!active && (
                        <button
                          type="button"
                          className="btn btn-primary"
                          onClick={() => onSwitchAccount(a.uuid)}
                        >
                          Switch
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn btn-danger"
                        onClick={() => onRemoveAccount(a.uuid)}
                      >
                        Remove
                      </button>
                    </div>
                  </div>
                );
              })}
              <div className="settings-actions-inline settings-account-add">
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={onLogin}
                  disabled={accountLoading}
                >
                  {accountLoading ? 'Opening Microsoft…' : 'Add account'}
                </button>
              </div>
            </div>
          )}
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Profiles</h3>
          <p>
            Each profile has its own enabled mods and resource packs. New profiles start blank;
            your other profiles keep what you already enabled.
          </p>
        </div>
        <div className="settings-card settings-card-stack">
          <div className="settings-block">
            <div className="settings-row">
              <div className="settings-row-copy">
                <strong>Active profile</strong>
                <span>
                  {profile.ownedIds?.length ?? 0} mod/pack
                  {(profile.ownedIds?.length ?? 0) === 1 ? '' : 's'} on this profile ·{' '}
                  {profile.enabledIds.length} enabled
                </span>
              </div>
              <SelectMenu
                id="settings-profile"
                label="Profile"
                value={profile.id}
                options={profiles.map((p) => ({ value: p.id, label: p.name }))}
                onChange={(id) => {
                  onSelectProfile(id);
                  onStatus?.(`Switched to ${profiles.find((p) => p.id === id)?.name ?? 'profile'}`);
                }}
              />
            </div>
          </div>

          <div className="settings-block">
            <div className="settings-row">
              <div className="settings-row-copy">
                <strong>Rename</strong>
                <span>Display name for the active profile.</span>
              </div>
              <div className="settings-inline-form">
                <input
                  className="settings-input"
                  value={renameValue}
                  onChange={(e) => setRenameValue(e.target.value)}
                  aria-label="Profile name"
                />
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={() => {
                    onRenameProfile(profile.id, renameValue);
                    onStatus?.(`Renamed profile to ${renameValue.trim()}`);
                  }}
                >
                  Save
                </button>
              </div>
            </div>
          </div>

          <div className="settings-block settings-block-actions">
            <div className="settings-actions-inline">
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  onCreateProfile();
                  onStatus?.('Created a blank profile. Turn on the mods you want for it');
                }}
              >
                New profile
              </button>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => {
                  onDuplicateProfile();
                  onStatus?.(`Duplicated ${profile.name} (kept enabled mods)`);
                }}
              >
                Duplicate
              </button>
              <button
                type="button"
                className="btn btn-danger"
                disabled={profiles.length <= 1}
                onClick={() => {
                  if (profiles.length <= 1) return;
                  const name = profile.name;
                  onDeleteProfile(profile.id);
                  onStatus?.(`Deleted profile ${name}`);
                }}
              >
                Delete
              </button>
            </div>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Share profile code</h3>
          <p>
            Export the active profile as a short code (about 10 to 15 characters) you can send to friends. They paste it here to import your version, loader, RAM, and mods list.
          </p>
        </div>
        <div className="settings-card settings-card-stack">
          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>Export “{profile.name}”</strong>
                <span>
                  Includes {(profile.ownedIds ?? profile.enabledIds).length} item
                  {(profile.ownedIds ?? profile.enabledIds).length === 1 ? '' : 's'} from this
                  profile. Local files need to be re-added on their PC.
                </span>
              </div>
              <div className="settings-actions-inline">
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={shareBusy}
                  onClick={() => {
                    void (async () => {
                      setShareBusy(true);
                      try {
                        const result = await onExportCode();
                        if (!result.short || !isShortShareCode(result.code)) {
                          setExportCode('');
                          onStatus?.('Could not create a short share code. Check your internet and try again.');
                          return;
                        }
                        setExportCode(result.code);
                        void navigator.clipboard?.writeText(result.code);
                        onStatus?.(`Copied ${result.code} for ${profile.name}`);
                      } catch (err) {
                        onStatus?.(err instanceof Error ? err.message : 'Could not export profile');
                      } finally {
                        setShareBusy(false);
                      }
                    })();
                  }}
                >
                  {shareBusy ? 'Creating…' : 'Copy share code'}
                </button>
                <button
                  type="button"
                  className="btn btn-ghost"
                  disabled={shareBusy && !exportCode}
                  onClick={() => {
                    if (exportCode) {
                      setExportCode('');
                      onStatus?.('Share code hidden');
                      return;
                    }
                    void (async () => {
                      setShareBusy(true);
                      try {
                        const result = await onExportCode();
                        if (!result.short || !isShortShareCode(result.code)) {
                          setExportCode('');
                          onStatus?.('Could not create a short share code. Check your internet and try again.');
                          return;
                        }
                        setExportCode(result.code);
                        onStatus?.(`Code ${result.code} for ${profile.name}`);
                      } catch (err) {
                        onStatus?.(err instanceof Error ? err.message : 'Could not export profile');
                      } finally {
                        setShareBusy(false);
                      }
                    })();
                  }}
                >
                  {exportCode ? 'Hide code' : shareBusy ? 'Creating…' : 'Show code'}
                </button>
              </div>
            </div>

            {exportCode && (
              <textarea
                className="settings-code-box settings-code-box-short"
                readOnly
                value={exportCode}
                rows={1}
                aria-label="Exported profile code"
                onFocus={(e) => e.currentTarget.select()}
              />
            )}
          </div>

          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>Import a code</strong>
                <span>Creates a new profile and enables the shared mods on it.</span>
              </div>
              <textarea
                className="settings-code-box"
                value={importCode}
                rows={2}
                placeholder="Paste a short code (e.g. XSH3USDLZ02)"
                aria-label="Import profile code"
                onChange={(e) => setImportCode(e.target.value)}
              />
              <div className="settings-actions-inline">
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={!importCode.trim() || shareBusy}
                  onClick={() => {
                    void (async () => {
                      setShareBusy(true);
                      try {
                        const result = await onImportCode(importCode);
                        setImportCode('');
                        setExportCode('');
                        onStatus?.(
                          `Imported “${result.profileName}” · ${result.itemCount} item(s)` +
                            (result.localOnly
                              ? ` · ${result.localOnly} local file(s) may need re-adding`
                              : ''),
                        );
                      } catch (err) {
                        onStatus?.(err instanceof Error ? err.message : 'Could not import code');
                      } finally {
                        setShareBusy(false);
                      }
                    })();
                  }}
                >
                  {shareBusy ? 'Importing…' : 'Import profile'}
                </button>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>FPS Boost</h3>
          <p>
            Optional launch tweaks: Sodium performance pack, low-pause Java tuning, smoother camera settings,
            tuned Java GC, and process priority. Turning Performance mods off removes those jars
            from the mods folder immediately.
          </p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>FPS Boost</strong>
              <span>
                {fpsBoost.enabled
                  ? 'On for every launch. Turn it off if you want vanilla video and Java settings'
                  : 'Off. Play uses only your profile Java args and in-game video settings'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${fpsBoost.enabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={fpsBoostBusy}
              aria-pressed={fpsBoost.enabled}
              onClick={() => void saveFpsBoost({ enabled: !fpsBoost.enabled })}
            >
              {fpsBoost.enabled ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Performance mods</strong>
              <span>Auto-install Sodium, Lithium, FerriteCore, Entity Culling, ImmediatelyFast, BadOptimizations, and Dynamic FPS. Turning this off removes them right away.</span>
            </div>
            <button
              type="button"
              className={`btn ${fpsBoost.installPerfMods && fpsBoost.enabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={fpsBoostBusy || !fpsBoost.enabled}
              onClick={() => void saveFpsBoost({ installPerfMods: !fpsBoost.installPerfMods })}
            >
              {fpsBoost.installPerfMods ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Competitive video settings</strong>
              <span>VSync off, Fabulous graphics off, fast clouds, fewer particles, lower simulation distance. Your FPS cap and render distance are kept.</span>
            </div>
            <button
              type="button"
              className={`btn ${fpsBoost.applyVideoSettings && fpsBoost.enabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={fpsBoostBusy || !fpsBoost.enabled}
              onClick={() => void saveFpsBoost({ applyVideoSettings: !fpsBoost.applyVideoSettings })}
            >
              {fpsBoost.applyVideoSettings ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>High priority instead of Above Normal</strong>
              <span>FPS Boost already runs Minecraft at Above Normal and lowers the launcher. High gives it even more, but can cause stutter on some GPUs.</span>
            </div>
            <button
              type="button"
              className={`btn ${fpsBoost.highPriority && fpsBoost.enabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={fpsBoostBusy || !fpsBoost.enabled}
              onClick={() => void saveFpsBoost({ highPriority: !fpsBoost.highPriority })}
            >
              {fpsBoost.highPriority ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Minimize launcher while playing</strong>
              <span>Frees GPU/CPU from the X Client window until Minecraft closes.</span>
            </div>
            <button
              type="button"
              className={`btn ${fpsBoost.minimizeLauncher && fpsBoost.enabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={fpsBoostBusy || !fpsBoost.enabled}
              onClick={() => void saveFpsBoost({ minimizeLauncher: !fpsBoost.minimizeLauncher })}
            >
              {fpsBoost.minimizeLauncher ? 'On' : 'Off'}
            </button>
          </div>
          <div className="settings-hint">
            Shader packs (Iris) will still cost FPS. FPS Boost limits Java to 40% of your PC's RAM (at
            least 4 GB) because using too much makes Windows stutter. Turn FPS Boost off to use more.
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Java memory</h3>
          <p>How much RAM Minecraft can use when you hit Play (saved per profile).</p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Maximum allocation</strong>
              <span>Recommended 4 to 8 GB for most mod packs. Don&apos;t set more than your PC has free.</span>
            </div>
            <SelectMenu
              id="settings-memory"
              label="RAM"
              value={memoryValue}
              options={[
                ...MEMORY_OPTIONS,
                ...(!MEMORY_OPTIONS.some((o) => o.value === memoryValue)
                  ? [{ value: memoryValue, label: `${memoryValue} GB` }]
                  : []),
              ]}
              onChange={(next) => {
                const gb = Number(next);
                onProfileChange({ memoryMaxGb: gb });
                onStatus?.(`Memory set to ${gb} GB`);
              }}
            />
          </div>
          <div className="settings-hint">
            Current: <strong>{profile.memoryMaxGb ?? 4} GB</strong> max
            {fpsBoost.enabled ? ' · FPS Boost matches min heap on 8 GB or less for smoother GC' : ' · min auto-set on launch'}
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Custom launch arguments</h3>
          <p>
            Advanced JVM and process options for this profile, like the launch settings in MultiMC.
            Saved per profile.
          </p>
        </div>
        <div className="settings-card settings-launch-args">
          <label className="settings-launch-field" htmlFor="settings-java-args">
            <strong>Java arguments</strong>
            <input
              id="settings-java-args"
              className="settings-code-box settings-code-box-single"
              value={profile.javaArgs || ''}
              placeholder="Enter Java arguments…"
              onChange={(e) => onProfileChange({ javaArgs: e.target.value })}
            />
            <span>Arguments passed to Java when launching Minecraft.</span>
          </label>

          <label className="settings-launch-field" htmlFor="settings-env-vars">
            <strong>Environment variables</strong>
            <textarea
              id="settings-env-vars"
              className="settings-code-box"
              rows={3}
              value={profile.envVars || ''}
              placeholder="Enter environment variables…"
              onChange={(e) => onProfileChange({ envVars: e.target.value })}
            />
            <span>One KEY=VALUE per line (or separated with semicolons).</span>
          </label>

          <label className="settings-launch-field" htmlFor="settings-pre-launch">
            <strong>Pre-launch hook</strong>
            <input
              id="settings-pre-launch"
              className="settings-code-box settings-code-box-single"
              value={profile.preLaunchHook || ''}
              placeholder="Enter pre-launch command…"
              onChange={(e) => onProfileChange({ preLaunchHook: e.target.value })}
            />
            <span>Runs before the instance starts.</span>
          </label>

          <label className="settings-launch-field" htmlFor="settings-wrapper">
            <strong>Wrapper command</strong>
            <input
              id="settings-wrapper"
              className="settings-code-box settings-code-box-single"
              value={profile.wrapperCommand || ''}
              placeholder="Enter wrapper command…"
              onChange={(e) => onProfileChange({ wrapperCommand: e.target.value })}
            />
            <span>Command used to wrap the Minecraft launch process.</span>
          </label>

          <label className="settings-launch-field" htmlFor="settings-post-exit">
            <strong>Post-exit hook</strong>
            <input
              id="settings-post-exit"
              className="settings-code-box settings-code-box-single"
              value={profile.postExitHook || ''}
              placeholder="Enter post-exit command…"
              onChange={(e) => onProfileChange({ postExitHook: e.target.value })}
            />
            <span>Runs after Minecraft closes.</span>
          </label>

          <div className="settings-hint settings-hint-flush">
            Press <strong>Right Shift</strong> anytime to open the X Client mod menu (Live HUDs +
            quick-add mods). Also works with <strong>Ctrl+Shift+M</strong> or{' '}
            <strong>Shift+F8</strong>.
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Java runtimes</h3>
          <p>
            X Client downloads Java into <code>%AppData%\.xclient\runtime</code> when a version is
            missing. You&apos;ll always be asked before a download starts.
          </p>
        </div>
        <div className="settings-card settings-card-stack">
          <div className="settings-block">
            <div className="settings-row settings-row-stack">
              <div className="settings-row-copy">
                <strong>Needed for this profile</strong>
                <span>
                  {javaNeeded
                    ? `${javaNeeded.label} for Minecraft ${profile.mcVersion}`
                    : `Checking Java for Minecraft ${profile.mcVersion}…`}
                  {javaNeeded?.ready
                    ? javaNeeded.localJava
                      ? ' · installed locally'
                      : ' · found on this PC'
                    : javaNeeded
                      ? ' · not installed yet'
                      : ''}
                </span>
              </div>
              {javaNeeded && !javaNeeded.ready && (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={javaBusy}
                  onClick={() => void downloadJava(javaNeeded.major, javaNeeded.label)}
                >
                  {javaBusy ? 'Downloading…' : `Download ${javaNeeded.label}`}
                </button>
              )}
            </div>

            {javaProgress && javaBusy && (
              <div className="java-modal-progress settings-java-progress">
                <div className="java-modal-bar">
                  <div
                    className="java-modal-bar-fill"
                    style={{ width: `${Math.max(0, Math.min(100, javaProgress.percent ?? 0))}%` }}
                  />
                </div>
                <div className="java-modal-progress-meta">
                  <span>{javaProgress.message || 'Downloading…'}</span>
                  <span>{Math.max(0, Math.min(100, javaProgress.percent ?? 0))}%</span>
                </div>
              </div>
            )}
          </div>

          <div className="settings-block">
            <div className="settings-subhead">Installed locally</div>
            {javaInstalled.length === 0 ? (
              <p className="settings-empty-note">None yet. Play will ask to download one when needed.</p>
            ) : (
              <div className="settings-stat-list">
                {javaInstalled.map((rt) => (
                  <div className="stat-row" key={rt.component}>
                    <span>{rt.label}</span>
                    <span title={rt.javaPath}>Ready</span>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div className="settings-block">
            <div className="settings-subhead">Download other versions</div>
            <div className="java-runtime-actions">
              {[
                { major: 8, label: 'Java 8' },
                { major: 17, label: 'Java 17' },
                { major: 21, label: 'Java 21' },
                { major: 25, label: 'Java 25' },
              ].map((opt) => {
                const have = javaInstalled.some(
                  (r) => r.major === opt.major || r.label === opt.label,
                );
                return (
                  <button
                    key={opt.major}
                    type="button"
                    className="btn btn-ghost"
                    disabled={javaBusy || have}
                    onClick={() => void downloadJava(opt.major, opt.label)}
                  >
                    {have ? `${opt.label} installed` : `Get ${opt.label}`}
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Recording</h3>
          <p>
            Device options for capture. Start/Stop lives in the title bar (and in-game Mod Menu).
          </p>
        </div>
        <div className="settings-card">
          <RecordingPanel devicesOnly onStatus={onStatus} />
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Discord activity</h3>
          <p>
            {localOnly
              ? 'Discord activity is off while Local only is on, so your profile is not advertised.'
              : 'Show Playing X Client on Discord while the launcher or game is open.'}
          </p>
        </div>
        <div className="settings-card">
          <div className="settings-row">
            <div className="settings-row-copy">
              <strong>Show on Discord</strong>
              <span>
                {discordConnected
                  ? 'Connected. Shows as Playing X Client on your profile'
                  : discordEnabled
                    ? 'Waiting for Discord desktop app'
                    : 'Turn on to share activity'}
              </span>
            </div>
            <button
              type="button"
              className={`btn ${discordEnabled ? 'btn-primary' : 'btn-ghost'}`}
              disabled={discordBusy || localOnly || !window.xclient?.setDiscordSettings}
              onClick={() => void saveDiscord({ enabled: !discordEnabled })}
            >
              {discordEnabled ? 'On' : 'Off'}
            </button>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Game folder</h3>
          <p>X Client stores mods, resource packs, and saves here.</p>
        </div>
        <div className="settings-card">
          <div className="settings-row settings-row-stack">
            <div className="settings-row-copy">
              <strong>Instance directory</strong>
              <span className="settings-path">{gameDir ?? 'Loading…'}</span>
            </div>
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-head">
          <h3>Active profile details</h3>
          <p>Version and loader can also be changed from the top bar.</p>
        </div>
        <div className="settings-card">
          <div className="stat-row">
            <span>Name</span>
            <span>{profile.name}</span>
          </div>
          <div className="stat-row">
            <span>Minecraft</span>
            <span>{profile.mcVersion}</span>
          </div>
          <div className="stat-row">
            <span>Loader</span>
            <span>{profile.loader}</span>
          </div>
          <div className="stat-row">
            <span>Memory</span>
            <span>{profile.memoryMaxGb ?? 4} GB</span>
          </div>
          <div className="stat-row">
            <span>Content on profile</span>
            <span>{profile.ownedIds?.length ?? profile.enabledIds.length}</span>
          </div>
        </div>
      </section>
    </div>
  );
}
