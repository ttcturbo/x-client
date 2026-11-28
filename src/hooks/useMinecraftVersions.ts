import { useEffect, useState } from 'react';
import {
  fetchAllMinecraftVersions,
  getCachedOrFallbackVersions,
  type McVersion,
} from '../data/versions';

/**
 * Loads the full Mojang version list (900+). Uses cache/fallback first so the UI
 * is never empty, then replaces with the live manifest.
 */
export function useMinecraftVersions() {
  const [versions, setVersions] = useState<McVersion[]>(() => getCachedOrFallbackVersions());
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const all = await fetchAllMinecraftVersions();
        if (!cancelled) {
          setVersions(all);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : 'Could not load versions');
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  return { versions, loading, error };
}
