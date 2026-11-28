import type { CrosshairPrefs } from '../components/CrosshairMark';

export type CrosshairPreset = CrosshairPrefs & {
  id: string;
  name: string;
  description: string;
};

export type CrosshairPresetPack = {
  version: number;
  updatedAt: string;
  presets: CrosshairPreset[];
  source: 'web' | 'local' | 'bundled';
};

/** Bundled fallback: mirrors public/crosshair-presets.json */
export const BUNDLED_CROSSHAIR_PRESETS: CrosshairPreset[] = [
  {
    id: 'classic',
    name: 'Classic',
    description: 'Balanced arms, close to a tuned vanilla feel',
    style: 'cross',
    color: 'accent',
    size: 16,
    gap: 4,
    thickness: 2,
    outline: true,
  },
  {
    id: 'dot',
    name: 'Dot',
    description: 'Just a center dot. Popular for crystal and bed fights',
    style: 'dot',
    color: '#ffffff',
    size: 10,
    gap: 0,
    thickness: 3,
    outline: true,
  },
  {
    id: 'circle',
    name: 'Circle',
    description: 'Open ring around the aim point',
    style: 'circle',
    color: '#22d3ee',
    size: 12,
    gap: 8,
    thickness: 2,
    outline: true,
  },
  {
    id: 'crosshair-plus',
    name: 'Crosshair+',
    description: 'Cross with a center pin for tracking',
    style: 'crossdot',
    color: 'accent',
    size: 14,
    gap: 6,
    thickness: 2,
    outline: true,
  },
    {
    id: 'gap-cross',
    name: 'Gap Cross',
    description: 'Wide center gap for target tracking',
    style: 'cross',
    color: '#a3e635',
    size: 20,
    gap: 12,
    thickness: 2,
    outline: true,
  },
  {
    id: 'precision',
    name: 'Precision',
    description: 'Small thin cross for close-range aim',
    style: 'cross',
    color: '#ffffff',
    size: 8,
    gap: 2,
    thickness: 1,
    outline: true,
  },
  {
    id: 'bow-sight',
    name: 'Bow Sight',
    description: 'Long thin arms and a tight gap for projectile aim',
    style: 'cross',
    color: '#f8fafc',
    size: 28,
    gap: 2,
    thickness: 1,
    outline: true,
  },
  {
    id: 'heavy',
    name: 'Heavy',
    description: 'Thick high-visibility cross + pin',
    style: 'crossdot',
    color: '#fbbf24',
    size: 18,
    gap: 6,
    thickness: 4,
    outline: true,
  },
  {
    id: 'vanilla',
    name: 'Vanilla',
    description: 'Tiny cross, almost like default Minecraft',
    style: 'cross',
    color: '#ffffff',
    size: 6,
    gap: 0,
    thickness: 1,
    outline: false,
  },
  {
    id: 'night-ring',
    name: 'Night Ring',
    description: 'Bright circle for caves and dark biomes',
    style: 'circle',
    color: '#c084fc',
    size: 10,
    gap: 4,
    thickness: 2,
    outline: true,
  },
];

const REMOTE_PRESET_URL =
  'https://raw.githubusercontent.com/ttcturbo/x-client/master/public/crosshair-presets.json';

function normalizePreset(raw: unknown): CrosshairPreset | null {
  if (!raw || typeof raw !== 'object') return null;
  const p = raw as Record<string, unknown>;
  const id = String(p.id || '').trim();
  const name = String(p.name || '').trim();
  if (!id || !name) return null;
  const style = String(p.style || 'cross');
  const color = typeof p.color === 'string' ? p.color : 'accent';
  return {
    id,
    name,
    description: String(p.description || ''),
    style,
    color,
    size: Number.isFinite(Number(p.size)) && p.size !== null && p.size !== '' ? Number(p.size) : 16,
    gap: Number(p.gap) || 0,
    thickness: Number.isFinite(Number(p.thickness)) && p.thickness !== null && p.thickness !== '' ? Number(p.thickness) : 2,
    outline: p.outline !== false,
  };
}

function parsePack(data: unknown, source: CrosshairPresetPack['source']): CrosshairPresetPack | null {
  if (!data || typeof data !== 'object') return null;
  const pack = data as Record<string, unknown>;
  const list = Array.isArray(pack.presets) ? pack.presets : null;
  if (!list?.length) return null;
  const presets = list.map(normalizePreset).filter(Boolean) as CrosshairPreset[];
  if (!presets.length) return null;
  return {
    version: Number(pack.version) || 1,
    updatedAt: String(pack.updatedAt || ''),
    presets,
    source,
  };
}

async function tryFetch(url: string, source: CrosshairPresetPack['source']): Promise<CrosshairPresetPack | null> {
  try {
    const res = await fetch(url, { cache: 'no-store' });
    if (!res.ok) return null;
    return parsePack(await res.json(), source);
  } catch {
    return null;
  }
}

function pickNewestPack(...packs: Array<CrosshairPresetPack | null>): CrosshairPresetPack | null {
  let best: CrosshairPresetPack | null = null;
  for (const pack of packs) {
    if (!pack) continue;
    if (!best || pack.version > best.version) best = pack;
  }
  return best;
}

/** Load presets: newest of local / web packs, then bundled fallback. */
export async function loadCrosshairPresets(): Promise<CrosshairPresetPack> {
  const [remote, local] = await Promise.all([
    tryFetch(REMOTE_PRESET_URL, 'web'),
    tryFetch(`${import.meta.env.BASE_URL}crosshair-presets.json`, 'local'),
  ]);

  const picked = pickNewestPack(local, remote);
  if (picked) return picked;

  return {
    version: 3,
    updatedAt: 'bundled',
    presets: BUNDLED_CROSSHAIR_PRESETS,
    source: 'bundled',
  };
}

export function prefsFromPreset(preset: CrosshairPreset): CrosshairPrefs {
  return {
    style: preset.style,
    color: preset.color,
    size: preset.size,
    gap: preset.gap,
    thickness: preset.thickness,
    outline: preset.outline,
  };
}

export function presetMatchesPrefs(preset: CrosshairPreset, prefs: CrosshairPrefs): boolean {
  return (
    preset.style === prefs.style &&
    preset.color === prefs.color &&
    preset.size === prefs.size &&
    preset.gap === prefs.gap &&
    preset.thickness === prefs.thickness &&
    preset.outline === prefs.outline
  );
}
