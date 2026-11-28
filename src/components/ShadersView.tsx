import { useCallback, useEffect, useRef, useState, type DragEvent } from 'react';
import type { ShaderList } from '../types/xclient';

type Props = {
  mcVersion: string;
  loader: string;
  onStatus?: (message: string) => void;
};

type ShaderHit = {
  project_id: string;
  title: string;
  description: string;
  author?: string;
  downloads: number;
  icon_url: string | null;
  featured_gallery?: string | null;
  gallery?: string[];
};

const EMPTY: ShaderList = { ok: true, dir: '', packs: [], active: null, loader: { iris: null, sodium: null } };

function formatSize(bytes: number) {
  if (!bytes) return 'Folder';
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDownloads(n: number) {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)}M`;
  if (n >= 1e3) return `${(n / 1e3).toFixed(1)}K`;
  return String(n);
}

/** Pack names carry versions and underscores; show something friendlier on the card. */
function prettyName(name: string) {
  return name
    .replace(/\.zip$/i, '')
    .replace(/[_+]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

async function searchShaders(query: string): Promise<ShaderHit[]> {
  const params = new URLSearchParams({
    query: query.trim(),
    limit: '24',
    index: query.trim() ? 'relevance' : 'downloads',
    facets: JSON.stringify([['project_type:shader'], ['categories:iris']]),
  });
  const res = await fetch(`https://api.modrinth.com/v2/search?${params}`, {
    headers: { Accept: 'application/json' },
  });
  if (!res.ok) throw new Error(`Modrinth search failed (${res.status})`);
  return ((await res.json()) as { hits: ShaderHit[] }).hits;
}

export function ShadersView({ mcVersion, loader, onStatus }: Props) {
  const [data, setData] = useState<ShaderList>(EMPTY);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [query, setQuery] = useState('');
  const [hits, setHits] = useState<ShaderHit[]>([]);
  const [searchError, setSearchError] = useState('');
  const [searching, setSearching] = useState(false);
  const dragDepth = useRef(0);

  const refresh = useCallback(async () => {
    const res = await window.xclient?.listShaders?.();
    setLoading(false);
    if (res) setData(res);
  }, []);

  useEffect(() => {
    void refresh();
    window.addEventListener('focus', refresh);
    return () => window.removeEventListener('focus', refresh);
  }, [refresh]);

  useEffect(() => {
    let cancelled = false;
    setSearching(true);
    const t = setTimeout(() => {
      searchShaders(query)
        .then((h) => {
          if (cancelled) return;
          setHits(h);
          setSearchError('');
        })
        .catch((err: unknown) => {
          if (!cancelled) setSearchError(err instanceof Error ? err.message : 'Search failed');
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 300);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [query]);

  const select = async (name: string | null) => {
    const res = await window.xclient?.setActiveShader?.(name);
    if (res) onStatus?.(res.message);
    await refresh();
  };

  const addFiles = async (paths: string[]) => {
    const res = await window.xclient?.addShaderFiles?.(paths);
    if (res) onStatus?.(res.message);
    await refresh();
  };

  const installIris = async () => {
    setBusy('iris');
    try {
      const res = await window.xclient?.installIris?.({ mcVersion, loader });
      if (res) onStatus?.(res.message);
    } finally {
      setBusy(null);
      await refresh();
    }
  };

  const importPacks = async () => {
    const res = await window.xclient?.importShaders?.();
    if (res?.message) onStatus?.(res.message);
    await refresh();
  };

  const remove = async (name: string) => {
    setBusy(name);
    const res = await window.xclient?.removeShader?.(name);
    setBusy(null);
    if (res) onStatus?.(res.message);
    await refresh();
  };

  const download = async (hit: ShaderHit, use: boolean) => {
    setBusy(hit.project_id);
    onStatus?.(`Downloading ${hit.title}…`);
    const res = await window.xclient?.downloadShader?.(hit.project_id);
    setBusy(null);
    if (!res) return;
    onStatus?.(res.message);
    if (res.ok && res.name && use) await select(res.name);
    else await refresh();
  };

  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    dragDepth.current = 0;
    setDragging(false);
    const paths = [...e.dataTransfer.files]
      .map((f) => window.xclient?.pathForFile?.(f) || '')
      .filter(Boolean);
    if (paths.length) void addFiles(paths);
  };

  const fabric = /^(fabric|quilt)$/i.test(loader);
  const activeLabel = data.active ? prettyName(data.active) : 'Off';

  return (
    <div
      className={`shots-page shaders-page${dragging ? ' is-dragging' : ''}`}
      onDragEnter={(e) => {
        if (!e.dataTransfer.types.includes('Files')) return;
        dragDepth.current += 1;
        setDragging(true);
      }}
      onDragLeave={() => {
        dragDepth.current = Math.max(0, dragDepth.current - 1);
        if (!dragDepth.current) setDragging(false);
      }}
      onDragOver={(e) => e.preventDefault()}
      onDrop={onDrop}
    >
      <header className="shots-head">
        <div>
          <p>
            Pick a shader pack and it loads the next time you launch. Shaders run on Iris: press
            Install Iris once and every pack works. Drop .zip packs anywhere on this page.
          </p>
          {data.dir && (
            <code className="shots-dir" title={data.dir}>
              {data.dir}
            </code>
          )}
        </div>
        <div className="shots-head-actions">
          <span className="shots-count">Active: {activeLabel}</span>
          {fabric &&
            (data.loader.iris ? (
              <span className="shots-count" title={data.loader.iris}>
                Iris installed
              </span>
            ) : (
              <button type="button" className="btn btn-primary" disabled={busy === 'iris'} onClick={() => void installIris()}>
                {busy === 'iris' ? 'Installing Iris...' : 'Install Iris'}
              </button>
            ))}
          <button type="button" className="btn btn-ghost" onClick={() => void window.xclient?.openShadersFolder?.()}>
            Open folder
          </button>
          <button type="button" className="btn btn-primary" onClick={() => void importPacks()}>
            Add packs
          </button>
        </div>
      </header>

      {!fabric && (
        <div className="shaders-note">
          Shaders run through Iris, which needs a Fabric profile. This profile uses {loader || 'no loader'} on{' '}
          {mcVersion}, so packs won't load until you switch it to Fabric.
        </div>
      )}
      {fabric && data.active && data.loaderProblem?.mcVersion === mcVersion && (
        <div className="shaders-note">Last launch: {data.loaderProblem.message}</div>
      )}
      {fabric && data.active && !data.loader.iris && data.loaderProblem?.mcVersion !== mcVersion && (
        <div className="shaders-note">
          Iris for {mcVersion} gets downloaded the next time you press Play.
        </div>
      )}

      <section>
        <h3 className="shots-day-label">
          Installed
          <span>{data.packs.length}</span>
        </h3>
        <div className="shaders-grid">
          <button
            type="button"
            className={`shaders-card shaders-off${data.active ? '' : ' is-active'}`}
            onClick={() => void select(null)}
          >
            <div className="shaders-thumb" aria-hidden>
              <span>Off</span>
            </div>
            <div className="shaders-meta">
              <strong>No shaders</strong>
              <span>Vanilla lighting</span>
            </div>
          </button>
          {data.packs.map((pack) => {
            const active = data.active === pack.name;
            return (
              <div
                key={pack.name}
                role="button"
                tabIndex={0}
                className={`shaders-card${active ? ' is-active' : ''}`}
                onClick={() => void select(pack.name)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') void select(pack.name);
                }}
                title={pack.name}
              >
                <div className="shaders-thumb" aria-hidden>
                  <span>{prettyName(pack.name).slice(0, 1).toUpperCase()}</span>
                  {active && <em className="shaders-badge">Active</em>}
                </div>
                <div className="shaders-meta">
                  <strong>{prettyName(pack.name)}</strong>
                  <span>{formatSize(pack.size)}</span>
                </div>
                <button
                  type="button"
                  className="shaders-remove"
                  aria-label={`Remove ${pack.name}`}
                  title="Move to Recycle Bin"
                  disabled={busy === pack.name}
                  onClick={(e) => {
                    e.stopPropagation();
                    void remove(pack.name);
                  }}
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
                    <path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />
                  </svg>
                </button>
              </div>
            );
          })}
        </div>
        {!loading && data.packs.length === 0 && (
          <div className="shots-empty">
            <strong>No shader packs yet</strong>
            <span>Download one below, or drop a .zip here.</span>
          </div>
        )}
      </section>

      <section>
        <div className="shaders-browse-head">
          <h3 className="shots-day-label">Get shaders</h3>
          <input
            className="shaders-search"
            type="search"
            placeholder="Search Modrinth shaders…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
        {searchError && <div className="shots-error">{searchError}</div>}
        <div className="shaders-grid">
          {hits.map((hit) => {
            const thumb = hit.featured_gallery || hit.gallery?.[0] || hit.icon_url;
            const working = busy === hit.project_id;
            return (
              <div key={hit.project_id} className="shaders-card shaders-hit">
                <div className="shaders-thumb">
                  {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span>{hit.title.slice(0, 1)}</span>}
                </div>
                <div className="shaders-meta">
                  <strong>{hit.title}</strong>
                  <span>
                    {hit.author ? `${hit.author} · ` : ''}
                    {formatDownloads(hit.downloads)} downloads
                  </span>
                </div>
                <p className="shaders-desc">{hit.description}</p>
                <div className="shaders-actions">
                  <button type="button" className="btn btn-ghost" disabled={working} onClick={() => void download(hit, false)}>
                    Download
                  </button>
                  <button type="button" className="btn btn-primary" disabled={working} onClick={() => void download(hit, true)}>
                    {working ? 'Getting…' : 'Use'}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
        {searching && !hits.length && !searchError && <div className="shaders-note">Loading shaders…</div>}
      </section>

      {dragging && (
        <div className="shaders-drop" aria-hidden>
          Drop shader packs to add them
        </div>
      )}
    </div>
  );
}
