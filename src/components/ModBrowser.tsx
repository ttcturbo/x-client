import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { CATEGORIES, SOURCES, type ModSource } from '../data/categories';
import { CURATED_MODS, type CatalogMod } from '../data/curatedMods';
import { searchModrinth } from '../data/modrinth';
import { ModCard } from './ModCard';
import { ModDetail } from './ModDetail';

const PAGE_SIZE = 50;

/** X Client's built-in optimizers, suggested when someone searches for one. */
const BUILT_IN_OPTIMIZERS = [
  {
    id: 'crystal_optimizer',
    title: 'X Client Crystal Optimizer',
    match: /crystal\s*opt|marlow|fast\s*crystal|crystal\s*speed/i,
    description: 'Built into X Client. Crystals vanish the instant you break them, so your next crystal places sooner. No download.',
  },
  {
    id: 'anchor_optimizer',
    title: 'X Client Anchor Optimizer',
    match: /anchor\s*opt|anker|fast\s*anchor|anchor\s*speed/i,
    description: 'Built into X Client. Charged anchors clear the instant you blow them up, so you can place again sooner. No download.',
  },
];

function OptimizerSuggestions({ query }: { query: string }) {
  const [turnedOn, setTurnedOn] = useState<Record<string, boolean>>({});
  const matches = BUILT_IN_OPTIMIZERS.filter((o) => o.match.test(query));
  if (!matches.length) return null;
  return (
    <div className="xc-suggest-list">
      {matches.map((o) => (
        <div key={o.id} className="xc-suggest">
          <div className="xc-suggest-badge">Suggested</div>
          <div className="xc-suggest-body">
            <div className="xc-suggest-title">{o.title}</div>
            <div className="xc-suggest-desc">{o.description}</div>
            <div className="xc-suggest-hint">In game: Right Shift → PvP. Only use it on servers that allow optimizer mods.</div>
          </div>
          <button
            type="button"
            className="btn btn-primary xc-suggest-btn"
            disabled={turnedOn[o.id] || !window.xclient?.toggleLiveFeature}
            onClick={async () => {
              const r = await window.xclient?.toggleLiveFeature?.(o.id, true);
              if (r?.ok) setTurnedOn((s) => ({ ...s, [o.id]: true }));
            }}
          >
            {turnedOn[o.id] ? 'On' : 'Turn on'}
          </button>
        </div>
      ))}
    </div>
  );
}

type Props = {
  query: string;
  mcVersion: string;
  loader: string;
  isInstalled: (id: string) => boolean;
  onInstall: (mod: CatalogMod) => void;
  onUninstall: (id: string) => void;
};

export function ModBrowser({
  query,
  mcVersion,
  loader,
  isInstalled,
  onInstall,
  onUninstall,
}: Props) {
  const [source, setSource] = useState<ModSource | 'all'>('all');
  const [categoryId, setCategoryId] = useState<string | null>(null);
  const [modrinthMods, setModrinthMods] = useState<CatalogMod[]>([]);
  const [total, setTotal] = useState(0);
  const [offset, setOffset] = useState(0);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [openMod, setOpenMod] = useState<CatalogMod | null>(null);

  const visibleCategories = useMemo(() => {
    // Resource Packs category is Modrinth-only, hide it on CurseForge / Fabric tabs
    const list =
      source === 'all' ? CATEGORIES : CATEGORIES.filter((c) => c.source === source);
    if (source === 'curseforge' || source === 'fabric') {
      return list.filter((c) => c.projectType !== 'resourcepack');
    }
    return list;
  }, [source]);

  const activeCategory = CATEGORIES.find((c) => c.id === categoryId);
  const browsingResourcePacks = activeCategory?.projectType === 'resourcepack';
  const needsModrinth =
    browsingResourcePacks ||
    source === 'all' ||
    source === 'modrinth' ||
    source === 'fabric' ||
    source === 'curseforge';

  useEffect(() => {
    setCategoryId(null);
  }, [source]);

  // Clear resource-pack category if the source can't show it
  useEffect(() => {
    if (
      browsingResourcePacks &&
      (source === 'curseforge' || source === 'fabric')
    ) {
      setCategoryId(null);
    }
  }, [browsingResourcePacks, source]);

  // Bumped whenever the search changes, so a Load more still in flight for the old search is dropped.
  const searchGenRef = useRef(0);

  // Reset lists when search filters change
  useEffect(() => {
    searchGenRef.current += 1;
    setOffset(0);
    setModrinthMods([]);
    setTotal(0);
  }, [query, mcVersion, loader, source, categoryId]);

  useEffect(() => {
    if (!needsModrinth) {
      setError(null);
      return;
    }

    let cancelled = false;
    const timer = window.setTimeout(async () => {
      setLoading(true);
      setError(null);
      try {
        const projectType = browsingResourcePacks ? 'resourcepack' : 'mod';
        const slug =
          !browsingResourcePacks && activeCategory?.source === 'modrinth'
            ? activeCategory.modrinthSlug
            : undefined;
        const searchLoader = source === 'fabric' ? 'fabric' : loader;
        const { mods, total: t } = await searchModrinth({
          query,
          version: mcVersion,
          loader: searchLoader,
          categorySlug: slug,
          projectType,
          limit: PAGE_SIZE,
          offset: 0,
        });
        if (!cancelled) {
          setModrinthMods(mods);
          setTotal(t);
          setOffset(mods.length);
        }
      } catch (e) {
        if (!cancelled) {
          setError(e instanceof Error ? e.message : 'Failed to reach Modrinth');
          setModrinthMods([]);
          setOffset(0);
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    }, 280);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, mcVersion, loader, source, activeCategory, needsModrinth, browsingResourcePacks]);

  const loadMore = useCallback(async () => {
    if (!needsModrinth || loadingMore || loading) return;
    if (offset >= total) return;

    const gen = searchGenRef.current;
    setLoadingMore(true);
    setError(null);
    try {
      const projectType = browsingResourcePacks ? 'resourcepack' : 'mod';
      const slug =
        !browsingResourcePacks && activeCategory?.source === 'modrinth'
          ? activeCategory.modrinthSlug
          : undefined;
      const searchLoader = source === 'fabric' ? 'fabric' : loader;
      const { mods, total: t } = await searchModrinth({
        query,
        version: mcVersion,
        loader: searchLoader,
        categorySlug: slug,
        projectType,
        limit: PAGE_SIZE,
        offset,
      });
      if (gen !== searchGenRef.current) return;
      setTotal(t);
      setModrinthMods((prev) => {
        const seen = new Set(prev.map((m) => m.id));
        const next = mods.filter((m) => !seen.has(m.id));
        return [...prev, ...next];
      });
      setOffset((o) => o + mods.length);
    } catch (e) {
      if (gen === searchGenRef.current) setError(e instanceof Error ? e.message : 'Failed to load more');
    } finally {
      setLoadingMore(false);
    }
  }, [
    source,
    needsModrinth,
    loadingMore,
    loading,
    offset,
    total,
    activeCategory,
    query,
    mcVersion,
    loader,
    browsingResourcePacks,
  ]);

  const curated = useMemo(() => {
    // Never mix curated mods into the Resource Packs category
    if (browsingResourcePacks) return [];

    let list = CURATED_MODS.filter((m) => {
      if (source !== 'all' && source !== 'local' && m.source !== source) return false;
      if (source === 'local') return false;
      if (source === 'modrinth') return false;
      // Only mods with a build for exactly this Minecraft version and loader.
      if (!m.versions.includes(mcVersion)) return false;
      if (loader !== 'vanilla' && !m.loaders.includes(loader)) return false;
      if (categoryId && !m.categories.includes(categoryId)) return false;
      if (query.trim()) {
        const q = query.toLowerCase();
        return (
          m.title.toLowerCase().includes(q) ||
          m.description.toLowerCase().includes(q) ||
          m.slug.includes(q)
        );
      }
      return true;
    });

    list = [...list].sort((a, b) => b.downloads - a.downloads);

    return list;
  }, [source, categoryId, query, mcVersion, loader, browsingResourcePacks]);

  const mods: CatalogMod[] = useMemo(() => {
    if (browsingResourcePacks) return modrinthMods;
    if (source === 'modrinth' || source === 'fabric' || source === 'curseforge') return modrinthMods;
    if (source === 'all') {
      const ids = new Set(curated.map((m) => m.slug));
      return [...curated, ...modrinthMods.filter((m) => !ids.has(m.slug))];
    }
    return [];
  }, [source, curated, modrinthMods, browsingResourcePacks]);

  const canLoadMore = needsModrinth && !loading && offset < total;

  const itemLabel = browsingResourcePacks ? 'resource packs' : 'client-sided mods';

  return (
    <div>
      <div className="filter-row">
        {SOURCES.filter((s) => s.id !== 'local').map((s) => (
          <button
            key={s.id}
            type="button"
            className={`chip source-${s.id}${source === s.id ? ' active' : ''}`}
            onClick={() => setSource(s.id)}
            title={s.hint}
          >
            {s.label}
          </button>
        ))}
      </div>

      <div className="category-scroll" role="list" aria-label="Browse categories">
        <button
          type="button"
          className={`chip${!categoryId ? ' active' : ''}`}
          onClick={() => setCategoryId(null)}
        >
          All categories
        </button>
        {visibleCategories.map((c) => (
          <button
            key={c.id}
            type="button"
            className={`chip source-${c.source}${categoryId === c.id ? ' active' : ''}${
              c.projectType === 'resourcepack' ? ' chip-resourcepack' : ''
            }`}
            onClick={() => setCategoryId(c.id)}
          >
            {c.label}
          </button>
        ))}
      </div>

      {!browsingResourcePacks && <OptimizerSuggestions query={query} />}

      {loading && (
        <div className="loading">
          {browsingResourcePacks
            ? 'Fetching resource packs from Modrinth…'
            : 'Fetching client-sided mods from Modrinth…'}
        </div>
      )}
      {error && (
        <div className="error-banner">
          {error}
        </div>
      )}

      {!loading && mods.length === 0 ? (
        <div className="empty">
          {browsingResourcePacks
            ? 'No resource packs match this version. Try another MC version or search.'
            : 'No client mods match this version / loader / category. Try another MC version or source. Resource packs are under the Resource Packs category.'}
        </div>
      ) : (
        <>
          <p style={{ color: 'var(--text-mute)', fontSize: '0.8rem', margin: '0 0 12px' }}>
            Showing {mods.length}
            {needsModrinth
              ? ` of ${total || mods.length}`
              : curated.length > mods.length
                ? ` of ${curated.length}`
                : ''}{' '}
            {itemLabel} · {mcVersion}
            {browsingResourcePacks ? '' : ` · ${loader}`}
            {browsingResourcePacks ? ' · Resource Packs category only' : ''}
          </p>
          <div className="mod-grid">
            {mods.map((mod, i) => (
              <ModCard
                key={mod.id}
                mod={mod}
                installed={isInstalled(mod.id)}
                onInstall={() => onInstall(mod)}
                onUninstall={() => onUninstall(mod.id)}
                onOpen={() => setOpenMod(mod)}
                style={{ animationDelay: `${Math.min(i % PAGE_SIZE, 12) * 0.04}s` }}
              />
            ))}
          </div>

          {canLoadMore && (
            <div className="load-more-wrap">
              <button
                type="button"
                className="btn btn-primary load-more-btn"
                disabled={loadingMore}
                onClick={() => void loadMore()}
              >
                {loadingMore
                  ? 'Loading…'
                  : browsingResourcePacks
                    ? 'Load packs'
                    : 'Load mods'}
              </button>
              <span className="load-more-hint">
                Loads 50 more {browsingResourcePacks ? 'packs' : 'mods'}
              </span>
            </div>
          )}
        </>
      )}
      {openMod && (
        <ModDetail
          mod={openMod}
          installed={isInstalled(openMod.id)}
          onClose={() => setOpenMod(null)}
          onInstall={() => onInstall(openMod)}
          onUninstall={() => onUninstall(openMod.id)}
        />
      )}
    </div>
  );
}
