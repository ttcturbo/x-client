import type { InstalledItem } from '../hooks/useLibrary';

/** Lowercase letters and digits only, so "Cloth Config", "cloth-config" and "cloth_config" compare equal. */
export const normName = (s: string | undefined | null) => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');

/** "Sodium-Extra-0.6.1+mc1.21.jar" -> "sodium-extra". Same rule as fileStem in electron/launchGame.cjs. */
export function fileStem(name: string | undefined | null) {
  return String(name || '')
    .replace(/\.(jar|zip|mrpack)$/i, '')
    .replace(/[-_+]?v?(\d+\.)+\d+.*$/i, '')
    .replace(/[-_+](fabric|forge|neoforge|quilt)\b.*$/i, '')
    .trim()
    .toLowerCase();
}

/**
 * Whether a library item is the mod a crash report or dependency check named.
 * Exact comparisons only: substring checks used to hit unrelated mods (and an empty
 * title matched everything).
 */
export function isSameMod(item: Pick<InstalledItem, 'id' | 'title' | 'fileName'>, ref: { title?: string; slug?: string }) {
  const title = normName(ref.title);
  const slug = normName(ref.slug);
  if (!title && !slug) return false;
  const keys = [normName(item.title), normName(fileStem(item.fileName)), normName(item.id.replace(/^mr(rp)?-/, ''))].filter(Boolean);
  return keys.some((k) => k === slug || k === title);
}
