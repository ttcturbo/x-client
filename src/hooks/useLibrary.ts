import { useCallback, useEffect, useMemo, useState } from 'react';
import type { CatalogMod } from '../data/curatedMods';
import type { ModSource } from '../data/categories';
import { resolveProfileShareCode, exportProfileShortCode } from '../data/profileShare';
import { DEFAULT_LOADER, DEFAULT_VERSION } from '../data/versions';
import type { LaunchPayload } from '../types/xclient';

/** What installMod reports back. missingDeps are dependencies it could not download. */
export type InstallResult = {
  ok: boolean;
  message: string;
  missingDeps?: Array<{ projectId?: string; title?: string }>;
  partial?: boolean;
};

export type InstalledItem = {
  id: string;
  title: string;
  source: ModSource;
  kind: 'mod' | 'resourcepack' | 'modpack';
  version?: string;
  loader?: string;
  fileName?: string;
  filePath?: string;
  /** Resolved for the active profile in UI/launch lists */
  enabled?: boolean;
  addedAt: number;
  iconUrl?: string;
  description?: string;
};

/** A launchLibrary row as it has to be after launchLibrary adds owned. */
type LaunchItem = InstalledItem & { owned?: boolean };

/**
 * The library as the backend reads it, for both syncGameLibrary and launchMinecraft. One builder so a
 * field the backend needs (like owned, which lets you turn a dependency off) reaches both calls.
 */
export function toLibraryPayload(items: LaunchItem[]): LaunchPayload['library'] {
  return items.map((i) => ({
    id: i.id,
    kind: i.kind,
    filePath: i.filePath,
    fileName: i.fileName,
    enabled: i.enabled !== false,
    owned: i.owned,
    source: i.source,
    title: i.title,
    loader: i.loader,
    version: i.version,
  }));
}

export type Profile = {
  id: string;
  name: string;
  mcVersion: string;
  loader: string;
  /** Max JVM heap in GB (e.g. 4 = 4G) */
  memoryMaxGb: number;
  /** Extra JVM / Java arguments (space-separated, quotes allowed) */
  javaArgs?: string;
  /** KEY=VALUE pairs, one per line or semicolon-separated */
  envVars?: string;
  /** Shell command run before Minecraft starts */
  preLaunchHook?: string;
  /** Wrapper command (e.g. gamemode): receives java + args */
  wrapperCommand?: string;
  /** Shell command run after Minecraft exits */
  postExitHook?: string;
  /** Items that belong to this profile (shown in My Mods / packs / resources) */
  ownedIds: string[];
  /** Subset of ownedIds enabled for launch */
  enabledIds: string[];
};

export type LocalFileInput = {
  name: string;
  size: number;
  path?: string;
};

const LIB_KEY = 'xclient.library';
const PROFILE_KEY = 'xclient.profile'; // legacy single profile
const PROFILES_KEY = 'xclient.profiles';
const ACTIVE_PROFILE_KEY = 'xclient.activeProfileId';

function readJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return fallback;
    return JSON.parse(raw) as T;
  } catch {
    return fallback;
  }
}

function uid(prefix: string) {
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

function normalizeMemory(value: unknown, fallback = 4) {
  const mem = Number(value);
  return Number.isFinite(mem) && mem >= 1 ? Math.min(32, Math.round(mem)) : fallback;
}

function uniqueIds(ids: string[]) {
  return [...new Set(ids.filter(Boolean))];
}

function itemFileKey(item: InstalledItem): string | null {
  if (!item.fileName) return null;
  return `${item.kind || 'mod'}:${item.fileName.toLowerCase()}`;
}

/** Prefer Modrinth rows over disk-scan duplicates that share the same fileName. */
function dedupeLibraryItems(items: InstalledItem[]): {
  library: InstalledItem[];
  idRemap: Map<string, string>;
} {
  const idRemap = new Map<string, string>();
  const byKey = new Map<string, InstalledItem[]>();
  // Two rows with the same id (an old disk scan) made Disable / Remove act on the wrong file: keep the first.
  const seenIds = new Set<string>();
  items = items.filter((item) => (seenIds.has(item.id) ? false : (seenIds.add(item.id), true)));

  for (const item of items) {
    const key = itemFileKey(item);
    if (!key) continue;
    const group = byKey.get(key) || [];
    group.push(item);
    byKey.set(key, group);
  }

  const keepIds = new Set<string>();
  for (const item of items) {
    if (!itemFileKey(item)) keepIds.add(item.id);
  }

  for (const group of byKey.values()) {
    if (group.length === 1) {
      keepIds.add(group[0].id);
      continue;
    }
    const canonical =
      group.find((i) => i.source === 'modrinth' && i.id.startsWith('mr')) ||
      group.find((i) => !i.id.startsWith('disk-')) ||
      group[0];
    keepIds.add(canonical.id);
    for (const item of group) {
      if (item.id !== canonical.id) idRemap.set(item.id, canonical.id);
    }
  }

  return {
    library: items.filter((item) => keepIds.has(item.id)),
    idRemap,
  };
}

function idsForSameFile(items: InstalledItem[], item: InstalledItem): string[] {
  const key = itemFileKey(item);
  if (!key) return [item.id];
  return items.filter((i) => itemFileKey(i) === key).map((i) => i.id);
}

function fileBaseName(filePath?: string, fileName?: string) {
  if (fileName) return fileName.toLowerCase();
  if (!filePath) return '';
  return filePath.replace(/^.*[/\\]/, '').toLowerCase();
}

function jarFamilyKey(fileName?: string) {
  const n = String(fileName || '')
    .replace(/\.jar$/i, '')
    .toLowerCase();
  if (!n) return '';
  if (n.startsWith('fabric-api')) return 'fabric-api';
  if (n.startsWith('fabric-language-kotlin')) return 'fabric-language-kotlin';
  if (n.startsWith('creativecore')) return 'creativecore';
  if (n.startsWith('mru-') || n === 'mru') return 'mru';
  if (n.startsWith('cloth-config')) return 'cloth-config';
  if (n.startsWith('architectury')) return 'architectury';
  return '';
}

function existingItemForDownload(
  items: InstalledItem[],
  file: { projectId?: string; fileName?: string; filePath?: string },
): InstalledItem | undefined {
  if (file.projectId) {
    const mrId = `mr-${file.projectId}`;
    const byId = items.find((i) => i.id === mrId);
    if (byId) return byId;
  }
  const name = fileBaseName(file.filePath, file.fileName);
  if (name) {
    const byName = items.find((i) => fileBaseName(i.filePath, i.fileName) === name);
    if (byName) return byName;
  }
  const family = jarFamilyKey(file.fileName || name);
  if (family) {
    return items.find((i) => jarFamilyKey(i.fileName || fileBaseName(i.filePath)) === family);
  }
  return undefined;
}

function remapProfileIds(ids: string[], idRemap: Map<string, string>): string[] {
  return uniqueIds(ids.map((id) => idRemap.get(id) || id));
}

function applyLibraryDedupe(
  library: InstalledItem[],
  profiles: Profile[],
): { library: InstalledItem[]; profiles: Profile[] } {
  const { library: deduped, idRemap } = dedupeLibraryItems(library);
  if (!idRemap.size) return { library, profiles };
  return {
    library: deduped,
    profiles: profiles.map((p) => ({
      ...p,
      ownedIds: remapProfileIds(p.ownedIds, idRemap),
      enabledIds: remapProfileIds(p.enabledIds, idRemap),
    })),
  };
}

function profileHasEnabledMods(profile: Partial<Profile>, library: InstalledItem[]) {
  const enabledIds = Array.isArray(profile.enabledIds) ? profile.enabledIds : [];
  return enabledIds.some((id) => {
    const item = library.find((i) => i.id === id);
    return item?.kind === 'mod';
  });
}

function normalizeProfileLoader(
  profile: Partial<Profile> & { enabledIds?: string[] },
  library: InstalledItem[],
): string {
  const loader = profile.loader || DEFAULT_LOADER;
  if (loader === 'vanilla' && profileHasEnabledMods(profile, library)) {
    return DEFAULT_LOADER;
  }
  return loader;
}

function makeProfile(partial?: Partial<Profile> & { enabledIds?: string[]; ownedIds?: string[] }): Profile {
  const enabledIds = uniqueIds(Array.isArray(partial?.enabledIds) ? partial.enabledIds : []);
  // owned defaults to enabled (legacy) so blank profiles stay blank
  const ownedIds = uniqueIds(
    Array.isArray(partial?.ownedIds) ? partial.ownedIds : enabledIds,
  );
  return {
    id: partial?.id || uid('profile'),
    name: partial?.name || 'Default',
    mcVersion: partial?.mcVersion || DEFAULT_VERSION,
    loader: partial?.loader || DEFAULT_LOADER,
    memoryMaxGb: normalizeMemory(partial?.memoryMaxGb, 4),
    javaArgs: typeof partial?.javaArgs === 'string' ? partial.javaArgs : '',
    envVars: typeof partial?.envVars === 'string' ? partial.envVars : '',
    preLaunchHook: typeof partial?.preLaunchHook === 'string' ? partial.preLaunchHook : '',
    wrapperCommand: typeof partial?.wrapperCommand === 'string' ? partial.wrapperCommand : '',
    postExitHook: typeof partial?.postExitHook === 'string' ? partial.postExitHook : '',
    ownedIds,
    // enabled must be a subset of owned
    enabledIds: enabledIds.filter((id) => ownedIds.includes(id)),
  };
}

function migrateProfiles(library: InstalledItem[]): {
  profiles: Profile[];
  activeId: string;
} {
  const existing = readJson<Array<Partial<Profile>> | null>(PROFILES_KEY, null);
  if (Array.isArray(existing) && existing.length > 0) {
    const profiles = existing.map((p) => {
      const enabledIds = Array.isArray(p.enabledIds)
        ? p.enabledIds
        : library.filter((i) => i.enabled !== false).map((i) => i.id);
      // If ownedIds missing: use enabledIds only, blank profiles stay empty and
      // won't show another profile's mods as "Disabled"
      const ownedIds = Array.isArray((p as Profile).ownedIds)
        ? (p as Profile).ownedIds
        : enabledIds;
      return makeProfile({
        ...p,
        loader: normalizeProfileLoader(p, library),
        ownedIds,
        enabledIds,
      });
    });
    const savedActive = localStorage.getItem(ACTIVE_PROFILE_KEY);
    const activeId =
      profiles.find((p) => p.id === savedActive)?.id ?? profiles[0].id;
    return { profiles, activeId };
  }

  const legacy = readJson<{
    name?: string;
    mcVersion?: string;
    loader?: string;
    memoryMaxGb?: number;
  } | null>(PROFILE_KEY, null);

  const enabledIds = library.filter((i) => i.enabled !== false).map((i) => i.id);
  const profile = makeProfile({
    name: legacy?.name || 'Default',
    mcVersion: legacy?.mcVersion,
    loader: legacy?.loader,
    memoryMaxGb: legacy?.memoryMaxGb,
    ownedIds: library.map((i) => i.id),
    enabledIds: enabledIds.length ? enabledIds : library.map((i) => i.id),
  });

  return { profiles: [profile], activeId: profile.id };
}

export function useLibrary() {
  const [library, setLibrary] = useState<InstalledItem[]>(() =>
    readJson<InstalledItem[]>(LIB_KEY, []),
  );

  const migrated = useMemo(() => migrateProfiles(library), []); // eslint-disable-line react-hooks/exhaustive-deps
  const [profiles, setProfiles] = useState<Profile[]>(() => migrated.profiles);
  const [activeProfileId, setActiveProfileId] = useState(() => migrated.activeId);
  const [storeHydrated, setStoreHydrated] = useState(false);

  // Restore profiles/library from durable disk store (shared by portable + installed).
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      if (!window.xclient?.getLauncherState) {
        if (!cancelled) setStoreHydrated(true);
        return;
      }
      try {
        const diskResult = await window.xclient.getLauncherState();
        const disk = diskResult?.state;
        const localLibrary = readJson<InstalledItem[]>(LIB_KEY, []);
        const localProfiles = readJson<Array<Partial<Profile>> | null>(PROFILES_KEY, null);
        const localActive = localStorage.getItem(ACTIVE_PROFILE_KEY) || '';

        const diskHasData =
          Boolean(disk?.profiles?.length) || Boolean(disk?.library?.length);

        if (diskHasData && disk) {
          if (Array.isArray(disk.library) && disk.library.length) {
            const rawLib = disk.library as InstalledItem[];
            const rawProfiles = Array.isArray(disk.profiles)
              ? disk.profiles.map((raw: unknown) => {
                  const partial = raw as Partial<Profile>;
                  const enabledIds = Array.isArray(partial.enabledIds) ? partial.enabledIds : [];
                  const ownedIds = Array.isArray(partial.ownedIds) ? partial.ownedIds : enabledIds;
                  return makeProfile({
                    ...partial,
                    loader: normalizeProfileLoader(partial, rawLib),
                    ownedIds,
                    enabledIds,
                  });
                })
              : [];
            const deduped = applyLibraryDedupe(rawLib, rawProfiles.length ? rawProfiles : migrated.profiles);
            if (!cancelled) setLibrary(deduped.library);
            if (Array.isArray(disk.profiles) && disk.profiles.length) {
              if (!cancelled) setProfiles(deduped.profiles);
              const active =
                disk.activeProfileId &&
                deduped.profiles.some((p) => p.id === disk.activeProfileId)
                  ? disk.activeProfileId
                  : deduped.profiles[0]?.id;
              if (active && !cancelled) setActiveProfileId(active);
            }
          } else if (Array.isArray(disk.profiles) && disk.profiles.length) {
            const libForNorm = localLibrary;
            const restored = disk.profiles.map((raw: unknown) => {
              const partial = raw as Partial<Profile>;
              const enabledIds = Array.isArray(partial.enabledIds) ? partial.enabledIds : [];
              const ownedIds = Array.isArray(partial.ownedIds) ? partial.ownedIds : enabledIds;
              return makeProfile({
                ...partial,
                loader: normalizeProfileLoader(partial, libForNorm),
                ownedIds,
                enabledIds,
              });
            });
            if (!cancelled) setProfiles(restored);
            const active =
              disk.activeProfileId &&
              restored.some((p) => p.id === disk.activeProfileId)
                ? disk.activeProfileId
                : restored[0]?.id;
            if (active && !cancelled) setActiveProfileId(active);
          }
        } else if (localLibrary.length || (localProfiles && localProfiles.length)) {
          const restoredProfiles = (localProfiles || []).map((raw: Partial<Profile>) => {
            const enabledIds = Array.isArray(raw.enabledIds) ? raw.enabledIds : [];
            const ownedIds = Array.isArray(raw.ownedIds) ? raw.ownedIds : enabledIds;
            return makeProfile({
              ...raw,
              loader: normalizeProfileLoader(raw, localLibrary),
              ownedIds,
              enabledIds,
            });
          });
          await window.xclient?.saveLauncherState?.({
            library: localLibrary,
            profiles: restoredProfiles.length ? restoredProfiles : migrated.profiles,
            activeProfileId: localActive || migrated.activeId,
          });
        }
      } catch {
        /* keep localStorage state */
      } finally {
        if (!cancelled) setStoreHydrated(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const profile = useMemo(() => {
    return profiles.find((p) => p.id === activeProfileId) ?? profiles[0] ?? makeProfile();
  }, [profiles, activeProfileId]);

  /** Only items owned by the active profile (what My Mods / packs / resources show) */
  const activeLibrary = useMemo(() => {
    const owned = new Set(profile.ownedIds);
    const enabled = new Set(profile.enabledIds);
    return library
      .filter((item) => owned.has(item.id))
      .map((item) => ({
        ...item,
        enabled: enabled.has(item.id),
      }));
  }, [library, profile.ownedIds, profile.enabledIds]);

  /** Full library with enable flags for launch sync (unowned = disabled on disk) */
  const launchLibrary = useMemo(() => {
    const owned = new Set(profile.ownedIds);
    const enabled = new Set(profile.enabledIds);
    return library.map((item) => ({
      ...item,
      // owned + !enabled = the player turned it off on this profile; launch won't re-add it as a dependency.
      owned: owned.has(item.id),
      enabled: owned.has(item.id) && enabled.has(item.id),
    }));
  }, [library, profile.ownedIds, profile.enabledIds]);

  useEffect(() => {
    if (!storeHydrated) return;
    localStorage.setItem(LIB_KEY, JSON.stringify(library));
    localStorage.setItem(PROFILES_KEY, JSON.stringify(profiles));
    localStorage.setItem(ACTIVE_PROFILE_KEY, activeProfileId);
    const timer = window.setTimeout(() => {
      void window.xclient?.saveLauncherState?.({
        library,
        profiles,
        activeProfileId,
      });
    }, 300);
    return () => window.clearTimeout(timer);
  }, [library, profiles, activeProfileId, storeHydrated]);

  useEffect(() => {
    setLibrary((prev) => {
      let changed = false;
      const next = prev.map((item) => {
        if (!item.description) return item;
        const cleaned = item.description.replace(/\s*·\s*[\d.]+\s*KB\b/i, '').trim();
        if (cleaned === item.description) return item;
        changed = true;
        return { ...item, description: cleaned };
      });
      return changed ? next : prev;
    });
  }, []);

  // Rescan %APPDATA%\.xclient\mods + resourcepacks after durable state is loaded.
  useEffect(() => {
    if (!storeHydrated || !window.xclient?.scanGameLibrary) return;
    let cancelled = false;
    void (async () => {
      try {
        const result = await window.xclient!.scanGameLibrary!();
        if (cancelled || !result?.ok || !Array.isArray(result.items)) return;
        const diskItems = result.items;
        if (!diskItems.length) return;

        const claimIds: string[] = [];
        let scanRemap = new Map<string, string>();

        setLibrary((prev) => {
          const byFile = new Map<string, InstalledItem>();
          for (const item of prev) {
            if (item.fileName) {
              byFile.set(`${item.kind}:${item.fileName.toLowerCase()}`, item);
            }
          }
          const next = [...prev];
          for (const disk of diskItems) {
            const key = `${disk.kind}:${disk.fileName.toLowerCase()}`;
            const existing = byFile.get(key);
            if (existing) {
              if (!existing.filePath && disk.filePath) {
                const idx = next.findIndex((i) => i.id === existing.id);
                if (idx >= 0) {
                  next[idx] = { ...next[idx], filePath: disk.filePath, fileName: disk.fileName };
                }
              }
              continue;
            }
            const id = `disk-${disk.kind}-${disk.fileName}-${disk.size}`;
            claimIds.push(id);
            const entry: InstalledItem = {
              id,
              title: disk.fileName.replace(/\.(jar|zip)$/i, ''),
              source: 'local',
              kind: disk.kind,
              fileName: disk.fileName,
              filePath: disk.filePath,
              description: 'Found in .xclient folder',
              addedAt: Date.now(),
            };
            byFile.set(key, entry);
            next.unshift(entry);
          }
          const deduped = dedupeLibraryItems(next);
          scanRemap = deduped.idRemap;
          return deduped.library;
        });

        // Merge ownership onto the active profile (additive, never wipe).
        queueMicrotask(() => {
          if (cancelled || !claimIds.length) return;
          setProfiles((prev) =>
            prev.map((p) => {
              const owned = new Set(remapProfileIds(p.ownedIds, scanRemap));
              const enabled = new Set(remapProfileIds(p.enabledIds, scanRemap));
              if (p.id !== activeProfileId) {
                return { ...p, ownedIds: [...owned], enabledIds: [...enabled] };
              }
              for (const id of claimIds) owned.add(scanRemap.get(id) || id);
              return {
                ...p,
                ownedIds: [...owned],
                enabledIds: [...enabled].filter((id) => owned.has(id)),
              };
            }),
          );
        });
      } catch {
        /* ignore scan errors: UI keeps localStorage index */
      }
    })();
    return () => {
      cancelled = true;
    };
    // Only on mount / profile switch so we re-claim disk files for the active profile
  }, [activeProfileId, storeHydrated]);

  const updateActiveProfile = useCallback((patch: Partial<Profile>) => {
    setProfiles((prev) =>
      prev.map((p) => {
        if (p.id !== activeProfileId) return p;
        const merged = { ...p, ...patch, id: p.id };
        return makeProfile({
          ...merged,
          loader: normalizeProfileLoader(merged, library),
        });
      }),
    );
  }, [activeProfileId, library]);

  const setProfile = updateActiveProfile;

  useEffect(() => {
    if (profile.loader !== 'vanilla') return;
    if (!profileHasEnabledMods(profile, library)) return;
    setProfiles((prev) =>
      prev.map((p) =>
        p.id === activeProfileId ? makeProfile({ ...p, loader: DEFAULT_LOADER }) : p,
      ),
    );
  }, [profile, library, activeProfileId]);

  const selectProfile = useCallback((id: string) => {
    setActiveProfileId((prev) => {
      if (profiles.some((p) => p.id === id)) return id;
      return prev;
    });
  }, [profiles]);

  const createProfile = useCallback(
    (opts?: { name?: string; copyContent?: boolean }) => {
      const base = profile;
      const copy = Boolean(opts?.copyContent);
      const next = makeProfile({
        name: opts?.name || `Profile ${profiles.length + 1}`,
        mcVersion: base.mcVersion,
        loader: base.loader,
        memoryMaxGb: base.memoryMaxGb,
        javaArgs: copy ? base.javaArgs : '',
        envVars: copy ? base.envVars : '',
        preLaunchHook: copy ? base.preLaunchHook : '',
        wrapperCommand: copy ? base.wrapperCommand : '',
        postExitHook: copy ? base.postExitHook : '',
        ownedIds: copy ? [...base.ownedIds] : [],
        enabledIds: copy ? [...base.enabledIds] : [],
      });
      setProfiles((prev) => [...prev, next]);
      setActiveProfileId(next.id);
      return next;
    },
    [profile, profiles.length],
  );

  const duplicateProfile = useCallback(() => {
    return createProfile({
      name: `${profile.name} Copy`,
      copyContent: true,
    });
  }, [createProfile, profile.name]);

  const deleteProfile = useCallback(
    (id: string) => {
      setProfiles((prev) => {
        if (prev.length <= 1) return prev;
        const next = prev.filter((p) => p.id !== id);
        if (id === activeProfileId) {
          setActiveProfileId(next[0].id);
        }
        return next;
      });
    },
    [activeProfileId],
  );

  const renameProfile = useCallback((id: string, name: string) => {
    const trimmed = name.trim();
    if (!trimmed) return;
    setProfiles((prev) => prev.map((p) => (p.id === id ? { ...p, name: trimmed } : p)));
  }, []);

  const isInstalled = useCallback(
    (id: string) => profile.ownedIds.includes(id),
    [profile.ownedIds],
  );

  const isEnabled = useCallback(
    (id: string) => profile.enabledIds.includes(id),
    [profile.enabledIds],
  );

  const addToActiveProfile = useCallback(
    (id: string | string[], enable = true) => {
      const ids = uniqueIds(Array.isArray(id) ? id : [id]);
      if (!ids.length) return;
      setProfiles((prev) =>
        prev.map((p) => {
          if (p.id !== activeProfileId) return p;
          let ownedIds = [...p.ownedIds];
          let enabledIds = [...p.enabledIds];
          for (const nextId of ids) {
            if (!ownedIds.includes(nextId)) ownedIds.push(nextId);
            if (enable && !enabledIds.includes(nextId)) enabledIds.push(nextId);
            if (!enable) enabledIds = enabledIds.filter((x) => x !== nextId);
          }
          return { ...p, ownedIds, enabledIds };
        }),
      );
    },
    [activeProfileId],
  );

  const setItemEnabled = useCallback(
    (id: string, enabled: boolean) => {
      const item = library.find((i) => i.id === id);
      const targetIds = item ? idsForSameFile(library, item) : [id];
      setProfiles((prev) =>
        prev.map((p) => {
          if (p.id !== activeProfileId) return p;
          let enabledIds = [...p.enabledIds];
          for (const targetId of targetIds) {
            if (!p.ownedIds.includes(targetId)) continue;
            const has = enabledIds.includes(targetId);
            if (enabled && !has) enabledIds.push(targetId);
            if (!enabled && has) enabledIds = enabledIds.filter((x) => x !== targetId);
          }
          return { ...p, enabledIds: uniqueIds(enabledIds) };
        }),
      );
    },
    [activeProfileId, library],
  );

  const toggleEnabled = useCallback(
    (id: string) => {
      setItemEnabled(id, !isEnabled(id));
    },
    [isEnabled, setItemEnabled],
  );

  const setEnabled = setItemEnabled;

  const installMod = useCallback(
    async (mod: CatalogMod, version: string, loader: string): Promise<InstallResult> => {
      const kind = mod.kind === 'resourcepack' ? 'resourcepack' : 'mod';
      const entry: InstalledItem = {
        id: mod.id,
        title: mod.title,
        source: mod.source,
        kind,
        version,
        loader: kind === 'resourcepack' ? undefined : loader,
        iconUrl: mod.iconUrl,
        description: mod.description,
        addedAt: Date.now(),
      };

      setLibrary((prev) => {
        if (prev.some((i) => i.id === mod.id)) return prev;
        return [entry, ...prev];
      });
      addToActiveProfile(mod.id, true);

      if (
        (mod.source === 'modrinth' || /^mr(rp)?-/.test(mod.id)) &&
        window.xclient?.downloadLibraryMod
      ) {
        try {
          const result = await window.xclient.downloadLibraryMod({
            id: mod.id,
            projectId: mod.slug || mod.id.replace(/^mr(rp)?-/, ''),
            mcVersion: version,
            loader,
            kind,
          });
          if (result?.ok && result.filePath) {
            const depFiles = (result.files || []).filter((f) => f.isDependency);
            const claimIds = uniqueIds([
              mod.id,
              ...depFiles.map((file) => {
                const existing = existingItemForDownload(library, file);
                if (existing) return existing.id;
                return file.projectId ? `mr-${file.projectId}` : '';
              }),
            ]);
            setLibrary((prev) => {
              let next: InstalledItem[] = prev.map((i) =>
                i.id === mod.id
                  ? {
                      ...i,
                      filePath: result.filePath,
                      fileName: result.fileName || i.fileName,
                    }
                  : i,
              );
              for (const file of depFiles) {
                const existing = existingItemForDownload(next, file);
                if (existing) {
                  next = next.map((i) =>
                    i.id === existing.id
                      ? {
                          ...i,
                          filePath: file.filePath || i.filePath,
                          fileName: file.fileName || i.fileName,
                        }
                      : i,
                  );
                  continue;
                }
                if (!file.projectId) continue;
                const id = `mr-${file.projectId}`;
                if (next.some((i) => i.id === id)) continue;
                next = [
                  {
                    id,
                    title: file.title || file.fileName || id,
                    source: 'modrinth',
                    kind: 'mod',
                    version,
                    loader,
                    filePath: file.filePath,
                    fileName: file.fileName,
                    description: `Required by ${mod.title}`,
                    addedAt: Date.now(),
                  },
                  ...next,
                ];
              }
              return next;
            });
            addToActiveProfile(claimIds, true);
            void window.xclient?.forgetRemovedMods?.({
              id: mod.id,
              title: mod.title,
              projectId: mod.slug || mod.id.replace(/^mr(rp)?-/, ''),
              fileName: result.fileName,
            });
            const missingDeps = result.missingDeps || [];
            return {
              ok: true as const,
              message: result.message || `Downloaded ${mod.title}`,
              missingDeps,
              partial: Boolean(result.partial || missingDeps.length),
            };
          }
          return {
            ok: false as const,
            message: result?.message || `Could not download ${mod.title}`,
            missingDeps: result?.missingDeps || [],
          };
        } catch (err) {
          return {
            ok: false as const,
            message: err instanceof Error ? err.message : `Could not download ${mod.title}`,
          };
        }
      }
      return { ok: true as const, message: `Added ${mod.title}` };
    },
    [addToActiveProfile, library],
  );

  /** Point library items at new jars (e.g. the builds for another Minecraft version). */
  const updateItemFiles = useCallback(
    (patches: Array<{ id: string; filePath: string; fileName: string; version?: string | null }>) => {
      if (!patches.length) return;
      const byId = new Map(patches.map((p) => [p.id, p]));
      setLibrary((prev) =>
        prev.map((i) => {
          const p = byId.get(i.id);
          if (!p) return i;
          return { ...i, filePath: p.filePath, fileName: p.fileName, ...(p.version ? { version: p.version } : {}) };
        }),
      );
    },
    [],
  );

  const uninstall = useCallback(
    async (id: string) => {
      const item = library.find((i) => i.id === id);
      if (!item) return { ok: false, message: 'Mod not found' };
      const relatedIds = idsForSameFile(library, item);
      const relatedSet = new Set(relatedIds);
      const relatedItems = library.filter((i) => relatedSet.has(i.id));
      const stillOwnedByOthers = profiles.some(
        (p) => p.id !== activeProfileId && relatedIds.some((rid) => p.ownedIds.includes(rid)),
      );

      setProfiles((prev) =>
        prev.map((p) => {
          if (p.id !== activeProfileId) return p;
          return {
            ...p,
            ownedIds: p.ownedIds.filter((x) => !relatedSet.has(x)),
            enabledIds: p.enabledIds.filter((x) => !relatedSet.has(x)),
          };
        }),
      );

      if (stillOwnedByOthers) {
        return { ok: true, message: 'Removed from this profile (kept for another profile)' };
      }

      setLibrary((lib) => lib.filter((i) => !relatedSet.has(i.id)));
      const files = relatedItems
        .filter((i) => i.kind !== 'modpack')
        .map((i) => ({
          fileName: i.fileName,
          filePath: i.filePath,
          kind: i.kind,
          id: i.id,
          title: i.title,
          projectId: i.id.replace(/^mr(rp)?-/, '').replace(/^cf-/, ''),
        }));
      if (!window.xclient?.removeGameLibraryFiles) {
        return { ok: true, message: 'Removed from library' };
      }
      try {
        const result = await window.xclient.removeGameLibraryFiles({ files });
        return {
          ok: Boolean(result?.ok !== false),
          message: result?.message || 'Removed from the game folder',
          pending: result?.pending,
        };
      } catch (err) {
        return {
          ok: false,
          message: err instanceof Error ? err.message : 'Could not remove game files',
        };
      }
    },
    [activeProfileId, library, profiles],
  );

  const addLocalFile = useCallback(
    (file: LocalFileInput, kind: 'mod' | 'resourcepack' | 'modpack') => {
      const id = `local-${kind}-${file.name}-${file.size}-${file.path ?? file.name}`;
      setLibrary((prev) => {
        const existing = prev.find(
          (i) =>
            i.kind === kind &&
            (file.path ? i.filePath === file.path : i.fileName === file.name),
        );
        if (existing) {
          queueMicrotask(() => addToActiveProfile(existing.id, true));
          return prev;
        }
        queueMicrotask(() => addToActiveProfile(id, true));
        return [
          {
            id,
            title: file.name.replace(/\.(jar|zip|mrpack)$/i, ''),
            source: 'local',
            kind,
            fileName: file.name,
            filePath: file.path,
            version: profile.mcVersion,
            loader: profile.loader,
            description: `Imported ${kind}`,
            addedAt: Date.now(),
          },
          ...prev,
        ];
      });

      // Copy resource packs into the game resourcepacks folder immediately
      if (kind === 'resourcepack' && file.path && window.xclient?.installResourcePack) {
        void window.xclient.installResourcePack({
          filePath: file.path,
          fileName: file.name,
          enabled: true,
        });
      }

      // Persist + install mod packs (Modrinth .mrpack, CurseForge zip, Prism/MMC, bundled)
      if (kind === 'modpack' && file.path && window.xclient?.installModpack) {
        void window.xclient.installModpack({ filePath: file.path, fileName: file.name }).then((result) => {
          if (!result?.ok) return;
          if (result.filePath) {
            setLibrary((prev) =>
              prev.map((i) =>
                i.id === id || (i.kind === 'modpack' && i.fileName === file.name)
                  ? {
                      ...i,
                      filePath: result.filePath,
                      fileName: result.fileName || i.fileName,
                      version: result.minecraft || i.version,
                      loader: result.loader || i.loader,
                      description: result.message || i.description,
                    }
                  : i,
              ),
            );
          }
          const patch: Partial<Profile> = {};
          if (result.minecraft) patch.mcVersion = result.minecraft;
          if (result.loader) patch.loader = result.loader;
          if (Object.keys(patch).length) updateActiveProfile(patch);
        });
      }
    },
    [addToActiveProfile, profile.loader, profile.mcVersion, updateActiveProfile],
  );

  const exportActiveProfileCode = useCallback(async () => {
    return exportProfileShortCode(profile, library);
  }, [profile, library]);

  const importProfileCode = useCallback(async (code: string) => {
    const pack = await resolveProfileShareCode(code);
    const ids = pack.items.map((i) => i.id);

    setLibrary((prev) => {
      const byId = new Map(prev.map((i) => [i.id, i]));
      const next = [...prev];
      for (const item of pack.items) {
        if (byId.has(item.id)) continue;
        const entry: InstalledItem = {
          id: item.id,
          title: item.title,
          source: item.source,
          kind: item.kind,
          version: item.version || pack.profile.mcVersion,
          loader: item.loader || pack.profile.loader,
          fileName: item.fileName,
          iconUrl: item.iconUrl,
          description:
            item.description ||
            (item.source === 'local'
              ? 'Imported from a share code. Re-add the file if needed'
              : 'Imported from share code'),
          addedAt: Date.now(),
        };
        byId.set(item.id, entry);
        next.unshift(entry);
      }
      return next;
    });

    let createdName = pack.profile.name;
    setProfiles((prev) => {
      const names = new Set(prev.map((p) => p.name.toLowerCase()));
      let name = pack.profile.name;
      if (names.has(name.toLowerCase())) {
        let n = 2;
        while (names.has(`${pack.profile.name} (${n})`.toLowerCase())) n += 1;
        name = `${pack.profile.name} (${n})`;
      }
      createdName = name;
      const created = makeProfile({
        name,
        mcVersion: pack.profile.mcVersion,
        loader: pack.profile.loader,
        memoryMaxGb: pack.profile.memoryMaxGb,
        ownedIds: ids,
        enabledIds: ids,
      });
      setActiveProfileId(created.id);
      return [...prev, created];
    });

    return {
      profileName: createdName,
      itemCount: pack.items.length,
      localOnly: pack.items.filter((i) => i.source === 'local').length,
    };
  }, []);

  return {
    library: activeLibrary,
    launchLibrary,
    rawLibrary: library,
    profile,
    profiles,
    activeProfileId,
    setProfile,
    selectProfile,
    createProfile,
    duplicateProfile,
    deleteProfile,
    renameProfile,
    isInstalled,
    isEnabled,
    installMod,
    uninstall,
    toggleEnabled,
    setEnabled,
    updateItemFiles,
    addLocalFile,
    exportActiveProfileCode,
    importProfileCode,
  };
}
