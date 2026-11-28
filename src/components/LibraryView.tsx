import { useMemo, useState } from 'react';
import type { CatalogMod } from '../data/curatedMods';
import type { InstalledItem } from '../hooks/useLibrary';
import type { ModVersionRow } from '../types/xclient';
import { ModDetail } from './ModDetail';

type Props = {
  items: InstalledItem[];
  query?: string;
  onRemove: (id: string) => void;
  onToggleEnabled: (id: string) => void;
  /** Newest Modrinth build of each mod for this profile's version, by item id */
  updates?: Record<string, ModVersionRow>;
  /** checking: still looking · failed: could not reach Modrinth */
  updateCheck?: 'idle' | 'checking' | 'failed';
  updating?: ReadonlySet<string>;
  onUpdate?: (id: string) => void;
};

function matches(item: InstalledItem, query: string) {
  if (!query) return true;
  const hay = [item.title, item.description, item.fileName, item.source, item.loader, item.version]
    .filter(Boolean)
    .join(' ')
    .toLowerCase();
  return hay.includes(query);
}

function asCatalog(item: InstalledItem): CatalogMod {
  return {
    id: item.id,
    slug: item.id.replace(/^(mrrp-|mr-|cf-|fb-)/, ''),
    title: item.title,
    description: item.description || '',
    source: item.source,
    categories: [],
    iconUrl: item.iconUrl,
    downloads: 0,
    versions: item.version ? [item.version] : [],
    loaders: item.loader ? [item.loader] : [],
    clientSide: 'optional',
    kind: item.kind === 'resourcepack' ? 'resourcepack' : 'mod',
  };
}

export function LibraryView({
  items,
  query = '',
  onRemove,
  onToggleEnabled,
  updates,
  updateCheck = 'idle',
  updating,
  onUpdate,
}: Props) {
  const [open, setOpen] = useState<InstalledItem | null>(null);
  const q = query.trim().toLowerCase();
  const mods = useMemo(
    () => items.filter((i) => i.kind === 'mod' && matches(i, q)),
    [items, q],
  );

  if (items.filter((i) => i.kind === 'mod').length === 0) {
    return (
      <div className="empty">
        No mods on this profile yet. Browse or import a .jar. Mods only appear on the profile
        you add them to.
      </div>
    );
  }

  if (mods.length === 0) {
    return <div className="empty">No mods match “{query.trim()}”.</div>;
  }

  return (
    <div className="library-list">
      {mods.map((item) => {
        const enabled = item.enabled !== false;
        return (
          <div
            className={`lib-row clickable${enabled ? '' : ' disabled'}`}
            key={item.id}
            onClick={() => setOpen(item)}
          >
            {item.iconUrl ? (
              <img className="mod-icon" src={item.iconUrl} alt="" width={40} height={40} />
            ) : (
              <div className="mod-icon placeholder" aria-hidden>
                {item.title.charAt(0).toUpperCase()}
              </div>
            )}
            <div className="lib-info">
              <strong>{item.title}</strong>
              <span>
                {enabled ? 'Enabled' : 'Disabled'} · {item.source} · {item.loader} · {item.version}
                {item.description ? ` · ${item.description.slice(0, 80)}` : ''}
              </span>
            </div>
            <span
              className={`tag ${item.source === 'modrinth' ? 'mr' : item.source === 'curseforge' ? 'cf' : item.source === 'fabric' ? 'fb' : 'local'}`}
            >
              {item.source}
            </span>
            <UpdateControl
              row={updates?.[item.id]}
              busy={updating?.has(item.id) ?? false}
              check={updateCheck}
              onUpdate={() => onUpdate?.(item.id)}
            />
            <button
              type="button"
              className={`btn ${enabled ? 'btn-ghost' : 'btn-primary'}`}
              onClick={(e) => {
                e.stopPropagation();
                onToggleEnabled(item.id);
              }}
              aria-pressed={enabled}
            >
              {enabled ? 'Disable' : 'Enable'}
            </button>
            <button
              type="button"
              className="btn btn-danger"
              onClick={(e) => {
                e.stopPropagation();
                onRemove(item.id);
              }}
            >
              Remove
            </button>
          </div>
        );
      })}
      {open && (
        <ModDetail
          mod={asCatalog(open)}
          installed
          onClose={() => setOpen(null)}
          onInstall={() => undefined}
          onUninstall={() => {
            onRemove(open.id);
            setOpen(null);
          }}
        />
      )}
    </div>
  );
}

/** Update button when a newer build exists, otherwise a note saying whether one was found. */
function UpdateControl({
  row,
  busy,
  check,
  onUpdate,
}: {
  row?: ModVersionRow;
  busy: boolean;
  check: 'idle' | 'checking' | 'failed';
  onUpdate: () => void;
}) {
  if (busy) {
    return (
      <button type="button" className="btn btn-primary" disabled onClick={(e) => e.stopPropagation()}>
        Updating…
      </button>
    );
  }
  // the same version number re-uploaded as a different file is not out of date
  const outdated = row?.status === 'update' && !(row.fromVersion && row.fromVersion === row.toVersion);
  if (row && outdated) {
    return (
      <button
        type="button"
        className="btn btn-primary"
        title={`${row.fromVersion || row.fromFile || 'Installed'} → ${row.toVersion || row.toFile}`}
        onClick={(e) => {
          e.stopPropagation();
          onUpdate();
        }}
      >
        Update
      </button>
    );
  }
  if (row) {
    const upToDate = row.status === 'current' || row.status === 'update';
    return <span className="lib-update-note">{upToDate ? 'Up to date' : 'No update found'}</span>;
  }
  if (check === 'checking') return <span className="lib-update-note">Checking…</span>;
  if (check === 'failed') return <span className="lib-update-note">Can't check updates</span>;
  return null;
}
