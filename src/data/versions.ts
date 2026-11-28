export type McVersion = {
  id: string;
  type: 'release' | 'snapshot' | 'old_beta' | 'old_alpha';
  loaders: Array<'fabric' | 'forge' | 'neoforge' | 'quilt' | 'vanilla'>;
  releaseTime?: string;
};

const ALL_LOADERS = ['fabric', 'forge', 'neoforge', 'quilt', 'vanilla'] as const;
const CLASSIC_LOADERS = ['vanilla'] as const;

const MANIFEST_URL = 'https://piston-meta.mojang.com/mc/game/version_manifest_v2.json';
const CACHE_KEY = 'xclient.mcVersions.v1';

type ManifestVersion = {
  id: string;
  type: string;
  releaseTime?: string;
};

type Manifest = {
  latest?: { release?: string; snapshot?: string };
  versions: ManifestVersion[];
};

/** Offline / first-paint fallback until Mojang manifest loads */
export const MINECRAFT_VERSIONS: McVersion[] = [
  { id: '26.3', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '26.2', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '26.1', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.8', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.7', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.6', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.5', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.4', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.3', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21.1', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.21', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.20.6', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.20.4', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.20.1', type: 'release', loaders: [...ALL_LOADERS] },
  { id: '1.19.4', type: 'release', loaders: ['fabric', 'forge', 'quilt', 'vanilla'] },
  { id: '1.19.2', type: 'release', loaders: ['fabric', 'forge', 'quilt', 'vanilla'] },
  { id: '1.18.2', type: 'release', loaders: ['fabric', 'forge', 'quilt', 'vanilla'] },
  { id: '1.16.5', type: 'release', loaders: ['fabric', 'forge', 'vanilla'] },
  { id: '26.3-snapshot-6', type: 'snapshot', loaders: [...ALL_LOADERS] },
];

export const DEFAULT_VERSION = '26.3';
export const DEFAULT_LOADER = 'fabric' as const;

export function loadersForVersion(id: string, type: McVersion['type']): McVersion['loaders'] {
  if (type === 'old_alpha' || type === 'old_beta') {
    return [...CLASSIC_LOADERS];
  }

  // Year-based (26.x) and modern 1.x, offer all common loaders
  if (/^\d{2}\.\d/.test(id) || /^1\.(1[4-9]|2\d)/.test(id)) {
    return [...ALL_LOADERS];
  }

  // 1.13 and older Forge era
  if (/^1\.(8|9|10|11|12|13)/.test(id)) {
    return ['forge', 'vanilla'];
  }

  return ['vanilla'];
}

function normalizeType(type: string): McVersion['type'] {
  if (type === 'snapshot' || type === 'old_beta' || type === 'old_alpha' || type === 'release') {
    return type;
  }
  return 'snapshot';
}

export function mapManifestVersions(manifest: Manifest): McVersion[] {
  return (manifest.versions || []).map((v) => {
    const type = normalizeType(v.type);
    return {
      id: v.id,
      type,
      releaseTime: v.releaseTime,
      loaders: loadersForVersion(v.id, type),
    };
  });
}

function readCache(): McVersion[] | null {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as { versions?: McVersion[]; savedAt?: number };
    if (!Array.isArray(parsed.versions) || parsed.versions.length < 50) return null;
    // Refresh at most daily in the background; still use cache immediately
    return parsed.versions;
  } catch {
    return null;
  }
}

function writeCache(versions: McVersion[]) {
  try {
    localStorage.setItem(
      CACHE_KEY,
      JSON.stringify({ savedAt: Date.now(), versions }),
    );
  } catch {
    /* ignore quota */
  }
}

/** Fetch every Minecraft Java version from Mojang (releases, snapshots, legacy). */
export async function fetchAllMinecraftVersions(): Promise<McVersion[]> {
  const res = await fetch(MANIFEST_URL, {
    headers: { Accept: 'application/json' },
  });
  if (!res.ok) throw new Error(`Version manifest failed (${res.status})`);
  const data = (await res.json()) as Manifest;
  const versions = mapManifestVersions(data);
  if (versions.length === 0) throw new Error('Version manifest was empty');
  writeCache(versions);
  return versions;
}

/** Cached list if present, otherwise the static fallback. */
export function getCachedOrFallbackVersions(): McVersion[] {
  return readCache() ?? MINECRAFT_VERSIONS;
}
